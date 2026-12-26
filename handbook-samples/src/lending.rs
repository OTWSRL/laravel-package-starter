//! An event, a listener, a job, a command and mails: what follows a change.

use laravel::console::{Console, command};
use laravel::container::Registrar;
use laravel::db;
use laravel::event::{Event, listener};
use laravel::mail::{self, Message};
use laravel::queue::Queueable;
use laravel::time::{Timestamp, ToSpan};
use otwdesign_admin::mail::{Awaited, Line, Private, Reach, managers, reaches_people};
use otwdesign_admin::{AdminUser, RegistersAdmin, change_within, made_within, silent_connections};

/// The line our letters stand in, so that many of them hold up no other mail.
const LETTERS: &str = "lending.letters";

pub(crate) fn register(app: &mut Registrar) {
    app.admin().mail_line(LETTERS);
    app.discover(env!("CARGO_CRATE_NAME"));
    app.schedule().command("lending:remind").daily_at("07:00");
    app.routing().web(|route| {
        route.get("/healthy", healthy);
    });
}

/// A book was lent. Other packages may listen, so what it holds stays as it is.
#[derive(Debug, Event)]
pub struct BookLent {
    pub loan_id: i64,
    pub book: String,
}

/// Lends a book, for as long as nobody else has it.
pub async fn lend(book: String, reader: String) -> laravel::Result<bool> {
    change_within(5, async move {
        let loans = db::table("loans").filter(db::col("book").eq(&book) & db::col("back_at").is_null());
        if loans.exists().await? {
            return Ok(false);
        }
        let loan = db::table("loans")
            .insert_get_id(
                db::values! { book: &book, reader: reader, lent_at: laravel::now().timestamp() },
                "id",
            )
            .await?;
        // It is heard once the change is kept, and never when it isn't.
        BookLent { loan_id: loan, book }.dispatch().await?;

        Ok(true)
    })
    .await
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
    book: String,
    reader: String,
}

#[laravel::queue::job(name = "lending.letter", tries = 3, backoff = 1.minutes(), timeout = 30.seconds())]
impl Letter {
    async fn handle(self) -> laravel::Result<()> {
        // Read now, and not when the job was made: the book may be back.
        let loan: Option<Loan> = db::table("loans")
            .filter(db::col("id").eq(self.loan) & db::col("back_at").is_null())
            .select(("book", "reader"))
            .first()
            .await?;
        let Some(loan) = loan else {
            return Ok(());
        };
        mail::to(loan.reader)
            .send(
                Message::new()
                    .subject("Enjoy your book")
                    .text(format!("You have borrowed {}.", loan.book))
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

/// Takes a book back, and leaves a line in the log that says whether the database kept it.
pub async fn take_back(book: String, at: Timestamp) -> laravel::Result<u64> {
    made_within(5, async |_| {
        db::table("loans")
            .filter(db::col("book").eq(&book) & db::col("back_at").is_null())
            .update(db::values! { back_at: at })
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
    for manager in managers::<U>().await? {
        let letter = Message::new().subject("A setting was changed").text(what);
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
