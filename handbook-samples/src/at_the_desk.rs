//! A box on the Dashboard: how many books are lent, a warning where some are late, and what was lent last.

use laravel::container::Registrar;
use laravel::db::{self, Builder};
use laravel::prelude::*;
use laravel::time::Timestamp;
use otwdesign_admin::{Access, Card, CardItem, DashboardBox, RegistersAdmin};

use crate::books::EDIT;
use crate::late_books::{LEND, four_weeks_ago};

/// How many loans the box names.
const NAMED: u64 = 5;

pub(crate) fn register(app: &mut Registrar) {
    app.admin().dashboard(Lending);
}

struct Lending;

impl DashboardBox for Lending {
    fn id(&self) -> &str {
        "lending"
    }

    fn title(&self) -> &str {
        "Lending"
    }

    fn capability(&self) -> &str {
        LEND
    }

    async fn show(&self, request: &Request) -> laravel::Result<Option<Card>> {
        let Some(access) = Access::of(request) else {
            laravel::abort!(403);
        };
        let lent = out().count().await?;
        if lent == 0 {
            return Ok(Some(Card::new().text("Every book is here.")));
        }
        let mut items = vec![CardItem::new(format!("{lent} lent")).icon("book")];
        let late = out().filter(db::col("l.lent_at").lt(four_weeks_ago())).count().await?;
        if late > 0 {
            // A path of the admin's, wherever the owner of the site put the admin.
            items.push(CardItem::new(format!("{late} late")).warns().to("late-books"));
        }

        // The box is for whoever lends books. Not all of them may open the form of one.
        let may_open = access.can(EDIT).await?;
        let card = Card::new().items(items).heading("Lent last");
        let card = last().await?.into_iter().fold(card, |card, loan| {
            let book = CardItem::new(loan.title);
            let book = if may_open {
                book.to(format!("books/{}/edit", loan.book_id))
            } else {
                book
            };

            card.row_item(loan.lent_at.format("%B %-d").to_string(), book)
        });

        Ok(Some(card))
    }
}

/// The loans of books that aren't back.
fn out() -> Builder {
    db::table("loans as l").filter(db::col("l.back_at").is_null())
}

#[derive(Debug, db::FromRow)]
struct Lent {
    book_id: i64,
    title: String,
    lent_at: Timestamp,
}

async fn last() -> laravel::Result<Vec<Lent>> {
    out()
        .join("books as b", db::col("b.id").eq(db::col("l.book_id")))
        .select(("l.book_id", "b.title", "l.lent_at"))
        .order_by(db::col("l.lent_at").desc())
        .order_by(db::col("l.id").desc())
        .limit(NAMED)
        .get()
        .await
}
