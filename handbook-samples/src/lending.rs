//! An event, a listener, a job, a command and mails: what follows a change.

use laravel::console::{Console, command};
use laravel::container::Registrar;
use laravel::db::{self, Builder};
use laravel::event::{Event, listener};
use laravel::mail::{self, Message};
use laravel::queue::Queueable;
use laravel::time::ToSpan;
use otwdesign_admin::mail::{Awaited, Line, Private, Reach, managers, reaches_people, whole_address};
use otwdesign_admin::{AdminConfig, AdminUser, RegistersAdmin, change_within, made_within, silent_connections};

use crate::books::Book;

/// The line our letters stand in, so that many of them hold up no other mail.
const LETTERS: &str = "lending.letters";

pub(crate) fn register(app: &mut Registrar) {
    app.admin().mail_line(LETTERS);
    app.discover(env!("CARGO_CRATE_NAME"));
    // The scheduler knows UTC alone. So it asks each hour, and this says yes when it is seven in the library.
    app.schedule()
        .command("lending:remind")
        .hourly()
        .when(async || -> laravel::Result<bool> { Ok(laravel::now().in_tz("Europe/Rome")?.hour() == 7) });
    app.routing().web(|route| {
        route.get("/healthy", healthy);
    });
}

/// A book was lent. Other packages may listen, so what it holds stays as it is.
#[derive(Debug, Event)]
pub struct BookLent {
    pub loan_id: i64,
    pub book_id: i64,
}

/// Lends a book, unless somebody has it.
pub async fn lend(book: i64, reader: String) -> laravel::Result<bool> {
    change_within(5, async move {
        // Hold the book first. Somebody else who lends it at this moment waits here, and then finds our loan.
        let held = Book::query().filter(Book::id.eq(book)).lock_for_update();
        if held.first().await?.is_none() || out(book).exists().await? {
            return Ok(false);
        }
        let loan = db::table("loans")
            .insert_get_id(
                db::values! { book_id: book, reader: reader, lent_at: laravel::now().timestamp() },
                "id",
            )
            .await?;
        // It is heard once the change is kept, and never when it isn't.
        BookLent {
            loan_id: loan,
            book_id: book,
        }
        .dispatch()
        .await?;

        Ok(true)
    })
    .await
}

/// The loan of a book that isn't back.
fn out(book: i64) -> Builder {
    db::table("loans").filter(db::col("book_id").eq(book) & db::col("back_at").is_null())
}

/// Has a letter sent. A job does it: whoever pressed the button doesn't wait for a mail server.
#[listener]
async fn write_a_letter(event: Event<BookLent>) -> laravel::Result<()> {
    Letter { loan: event.loan_id }.dispatch().await?;

    Ok(())
}

#[derive(Debug, Queueable)]
pub struct Letter {
    pub loan: i64,
}

#[derive(Debug, db::FromRow)]
struct Loan {
    book_id: i64,
    reader: String,
}

#[laravel::queue::job(name = "lending.letter", tries = 3, backoff = 1.minutes(), timeout = 30.seconds())]
impl Letter {
    async fn handle(self) -> laravel::Result<()> {
        // Read now, and not when the job was made: the book may be back.
        let loan: Option<Loan> = db::table("loans")
            .filter(db::col("id").eq(self.loan) & db::col("back_at").is_null())
            .select(("book_id", "reader"))
            .first()
            .await?;
        let Some(loan) = loan else {
            return Ok(());
        };
        let Some(book) = Book::find(loan.book_id).await? else {
            return Ok(());
        };
        mail::to(loan.reader)
            .send(
                Message::new()
                    .subject("The book you borrowed")
                    .text(format!(
                        "You have borrowed {}. We would like to have it back after four weeks.",
                        book.title
                    ))
                    .with(Line::of(LETTERS)),
            )
            .await?;

        Ok(())
    }
}

/// Write to everybody whose book is late.
#[command("lending:remind")]
async fn remind(console: &mut Console) -> laravel::Result<()> {
    let late = laravel::now().timestamp() - (24 * 28).hours();
    let mut after = 0;
    let mut letters = 0;
    loop {
        // A few hundred at a time. The table may have more rows than fit into memory.
        let loans: Vec<i64> = db::table("loans")
            .filter(db::col("back_at").is_null() & db::col("lent_at").lt(late) & db::col("id").gt(after))
            .order_by("id")
            .limit(500)
            .pluck("id")
            .await?;
        let Some(last) = loans.last() else {
            break;
        };
        after = *last;
        for loan in loans {
            Letter { loan }.dispatch().await?;
            letters += 1;
        }
    }
    console.info(format!("Letters on their way: {letters}."));

    Ok(())
}

/// Deletes the loans of books that came back a year ago.
#[derive(Debug, Queueable)]
pub struct Tidy {
    /// Which database they are in. A worker doesn't know at which one the job was asked for.
    connection: String,
}

impl Tidy {
    /// For the database that this runs at.
    pub fn here() -> Self {
        Self {
            connection: db::manager().default_connection_name(),
        }
    }
}

#[laravel::queue::job(name = "lending.tidy", tries = 3, backoff = 1.minutes())]
impl Tidy {
    async fn handle(self) -> laravel::Result<()> {
        db::using_connection(self.connection, async {
            let old = laravel::now().timestamp() - (24 * 365).hours();

            db::table("loans")
                .filter(db::col("back_at").lt(old))
                .delete()
                .await
                .map(drop)
        })
        .await
    }
}

/// Takes a book back, and leaves a line in the log that says whether the database kept it.
pub async fn take_back(book: i64) -> laravel::Result<u64> {
    made_within(5, async |_| {
        out(book)
            .update(db::values! { back_at: laravel::now().timestamp() })
            .await
    })
    .await?
    .said(|loans, kept| tracing::info!(loans, kept, "Lending: a book was taken back"))
}

/// Sends somebody a code that opens something.
pub async fn send_code(address: &str, code: &str) -> laravel::Result<bool> {
    match reaches_people().await {
        Reach::People => {}
        // Nobody would get it. Say so on the page, and never let somebody in without the code.
        Reach::Nobody | Reach::CantTell => return Ok(false),
    }
    let letter = Message::new()
        .subject("Your code")
        .text(format!("Your code is {code}. It works for ten minutes."))
        .with(Private)
        .with(Awaited);
    mail::to(address).send(letter).await?;

    Ok(true)
}

/// Tells everybody who manages users about a change that concerns the whole site.
pub async fn tell_managers<U: AdminUser>(what: &str) -> laravel::Result<()> {
    // A mail needs the whole address, under the one that the site is set to have.
    let screen = whole_address(&laravel::config().section::<AdminConfig>().url("settings/weather"));
    let text = format!("{what}\n\n{screen}");
    for manager in managers::<U>().await? {
        let letter = Message::new().subject("A setting was changed").text(&text);
        mail::to(manager.email()).queue(letter).await?;
    }

    Ok(())
}

async fn healthy() -> laravel::Result<&'static str> {
    if silent_connections() > 0 {
        laravel::abort!(503);
    }

    Ok("Up")
}
