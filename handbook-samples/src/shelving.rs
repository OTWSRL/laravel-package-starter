//! A bulk action with more to ask than a question: "Put on a shelf" in the list of books leads to a page that asks which.

use std::marker::PhantomData;

use laravel::container::Registrar;
use laravel::db;
use laravel::prelude::*;
use otwdesign_admin::{
    AdminPage, AdminUser, Answer, Asks, Button, Card, CardItem, Field, IntegerKey, Invalid, MAX_PER_PAGE, Press,
    RegistersAdmin,
};

use crate::books::{Book, EDIT};
use crate::shelves::Shelf;
use crate::{TAKES, access};

/// The most books at once: no list has more of them on one page.
const MOST: usize = MAX_PER_PAGE as usize;

pub(crate) fn register<U: AdminUser>(app: &mut Registrar) {
    app.admin().page(Shelving::<U>(PhantomData)).under("books").order(3);
}

/// What the list puts behind the address: `?ids=3,7`.
#[laravel::query]
struct Ticked {
    ids: Option<String>,
}

/// The books behind the address that are there. Anybody can type one, with any numbers in it.
async fn ticked(request: &Request) -> laravel::Result<Vec<Book>> {
    let ids = request.query::<Ticked>().await?.ids.unwrap_or_default();
    let ids: Vec<i64> = ids.split(',').filter_map(i64::spelled).take(MOST).collect();

    Book::query()
        .filter(Book::id.is_in(ids))
        .order_by(Book::id.asc())
        .get()
        .await
}

struct Shelving<U>(PhantomData<fn() -> U>);

impl<U: AdminUser> AdminPage for Shelving<U> {
    fn slug(&self) -> &str {
        "shelve-books"
    }

    fn label(&self) -> &str {
        "Put on a shelf"
    }

    fn capability(&self) -> &str {
        EDIT
    }

    async fn show(&self, request: &Request) -> laravel::Result<Card> {
        let books = ticked(request).await?;
        let to_the_list = CardItem::new("Books").icon("book").to("books");
        if books.is_empty() {
            return Ok(Card::new()
                .text("Tick the books in their list, and choose Put on a shelf there.")
                .items([to_the_list]));
        }
        let shelves = Shelf::query().order_by(Shelf::name.asc()).limit(200).get().await?;
        let shelves = shelves.into_iter().map(|shelf| (shelf.id.to_string(), shelf.name));
        let card = books
            .into_iter()
            .fold(Card::new(), |card, book| card.row(book.title, book.author, None));

        Ok(card
            .field(Field::select("shelf", "Shelf", shelves).required())
            .buttons([Button::new("shelve", "Put on this shelf").primary()])
            .items([to_the_list]))
    }

    fn asks(&self, _: &str) -> Asks {
        Asks::Never
    }

    async fn press(&self, request: &Request, press: &Press) -> laravel::Result<Answer> {
        if press.action() != "shelve" {
            laravel::abort!(404);
        }
        let Some(shelf) = i64::spelled(press.value("shelf")) else {
            return Ok(Answer::refused(Invalid::field("shelf", "Choose a shelf.")));
        };
        let access = access(request)?;
        let ids: Vec<i64> = ticked(request).await?.iter().map(|book| book.id).collect();
        let made = access.made_within(TAKES, async |_| {
            // Hold the books first and in one order, as every other change of them does, and then the shelf.
            let held = Book::query().filter(Book::id.is_in(ids)).lock_for_update();
            let books = held.order_by(Book::id.asc()).get().await?;
            let shelf = Shelf::query().filter(Shelf::id.eq(shelf)).lock_for_update();
            let shelf = shelf.first().await?;
            // Then ask who this is now. Meanwhile somebody may have taken the role away.
            if !access.now::<U>().await?.can(EDIT).await? {
                laravel::abort!(403);
            }
            let Some(shelf) = shelf else {
                return Err(Invalid::field("shelf", "This shelf is gone. Choose another one.").into());
            };
            // One that is on it already stays.
            let on_it = books
                .iter()
                .map(|book| db::values! { book_id: book.id, shelf_id: shelf.id });
            let on_it: Vec<_> = on_it.collect();
            if !on_it.is_empty() {
                db::table("book_shelf").insert_or_ignore(on_it).await?;
            }

            Ok((books.len(), shelf.name))
        });
        let (many, name) = made.await?.said(|_, _| ())?;

        Ok(Answer::done(match many {
            1 => format!("1 book is on “{name}”."),
            _ => format!("{many} books are on “{name}”."),
        }))
    }
}
