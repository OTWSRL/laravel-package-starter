//! A page of a package's own in the admin's frame, drawn from a card: the books that are late, and a button for each.

use std::marker::PhantomData;

use laravel::container::Registrar;
use laravel::db;
use laravel::prelude::*;
use laravel::time::{Dates, Timestamp, ToSpan};
use otwdesign_admin::capability::EDITOR;
use otwdesign_admin::{
    Access, AdminPage, AdminUser, Answer, Asks, Button, Card, IntegerKey, Notice, Press, RegistersAdmin,
};

pub(crate) const LEND: &str = "lend_books";
/// How many books the page shows at once.
const SHOWN: usize = 50;

pub(crate) fn register<U: AdminUser>(app: &mut Registrar) {
    let admin = app.admin();
    admin.capability(LEND, "Lend books").roles([EDITOR]);
    admin.page(LateBooks::<U>(PhantomData)).icon("calendar").order(61);
}

struct LateBooks<U>(PhantomData<fn() -> U>);

impl<U: AdminUser> AdminPage for LateBooks<U> {
    fn slug(&self) -> &str {
        "late-books"
    }

    fn label(&self) -> &str {
        "Late books"
    }

    fn capability(&self) -> &str {
        LEND
    }

    async fn show(&self, _: &Request) -> laravel::Result<Card> {
        let mut loans = late().await?;
        if loans.is_empty() {
            return Ok(Card::new().text("Every book is back in time."));
        }
        let more = loans.len() > SHOWN;
        loans.truncate(SHOWN);
        let card = loans.into_iter().fold(Card::new(), |card, loan| {
            let since = loan.lent_at.format("%B %-d");
            let back = Button::new("back", "It is back").with("loan", loan.id.to_string());

            card.row(
                loan.title,
                format!("{} has had it since {since}.", loan.reader),
                Some(back),
            )
        });

        Ok(if more {
            card.text("More are late. They follow once some of these are back.")
        } else {
            card
        })
    }

    /// Whoever takes a book back isn't asked for a password.
    fn asks(&self, _: &str) -> Asks {
        Asks::Never
    }

    async fn press(&self, request: &Request, press: &Press) -> laravel::Result<Answer> {
        // The button and what it sends along are whatever a browser says.
        let ("back", Some(loan)) = (press.action(), i64::spelled(press.value("loan"))) else {
            laravel::abort!(404);
        };
        let Some(access) = Access::of(request) else {
            laravel::abort!(403);
        };
        let made = access.made_within(5, async |_| {
            // This holds the loan, and does nothing to one that is back already.
            let back = db::table("loans")
                .filter(db::col("id").eq(loan) & db::col("back_at").is_null())
                .update(db::values! { back_at: laravel::now().timestamp() })
                .await?;
            // It may have waited for the loan. A person who lost the role meanwhile gets an error, and that undoes it.
            if !access.now::<U>().await?.can(LEND).await? {
                laravel::abort!(403);
            }

            Ok(back)
        });

        Ok(match made.await?.said(|_, _| ())? {
            0 => Answer::done("").say(Notice::error("Somebody else took this book back.")),
            _ => Answer::done("The book is back."),
        })
    }
}

/// A book that was lent four weeks ago and isn't back.
#[derive(Debug, db::FromRow)]
struct Late {
    id: i64,
    title: String,
    reader: String,
    lent_at: Timestamp,
}

/// A book that was lent before this moment is late.
pub(crate) fn four_weeks_ago() -> Timestamp {
    laravel::now().timestamp() - (24 * 28).hours()
}

/// Those that are out longest, and one more than the page shows.
async fn late() -> laravel::Result<Vec<Late>> {
    db::table("loans as l")
        .join("books as b", db::col("b.id").eq(db::col("l.book_id")))
        .filter(db::col("l.back_at").is_null() & db::col("l.lent_at").lt(four_weeks_ago()))
        .select(("l.id", "b.title", "l.reader", "l.lent_at"))
        .order_by("l.lent_at")
        .order_by("l.id")
        .limit(SHOWN as u64 + 1)
        .get()
        .await
}
