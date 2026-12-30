//! A box on the form of a book, and a column in the list of books, for a workshop that mends them. A book that is there
//! can't be deleted.

use std::collections::BTreeMap;

use laravel::container::Registrar;
use laravel::db;
use laravel::prelude::*;
use otwdesign_admin::{Cells, Column, Extension, Field, IntegerKey, Invalid, Person, RegistersAdmin, Values};

pub(crate) fn register(app: &mut Registrar) {
    app.admin().extend("books", Repairs);
}

#[derive(Debug, db::FromRow)]
struct Repair {
    book_id: i64,
    damage: String,
    in_workshop: bool,
}

async fn repairs(books: &[String]) -> laravel::Result<Vec<Repair>> {
    db::table("book_repairs")
        .filter(db::col("book_id").is_in(numbers(books)))
        .get()
        .await
}

fn numbers(ids: &[String]) -> Vec<i64> {
    ids.iter().filter_map(|id| i64::spelled(id)).collect()
}

struct Repairs;

impl Extension for Repairs {
    fn id(&self) -> &str {
        "repairs"
    }

    fn title(&self) -> Option<&str> {
        Some("Repairs")
    }

    async fn fields(&self, _: &Request, _: Option<&str>) -> laravel::Result<Vec<Field>> {
        Ok(vec![
            Field::textarea("damage", "What is broken").max(500),
            Field::checkbox("in_workshop", "It is in the workshop"),
        ])
    }

    async fn load(&self, id: &str) -> laravel::Result<Values> {
        let Some(repair) = repairs(&[id.to_owned()]).await?.pop() else {
            return Ok(Values::new());
        };
        let in_workshop = if repair.in_workshop { "1" } else { "" };

        Ok(Values::from([
            ("damage".to_owned(), repair.damage),
            ("in_workshop".to_owned(), in_workshop.to_owned()),
        ]))
    }

    async fn save(&self, id: &str, values: &Values, _: &Person) -> laravel::Result<Result<(), Invalid>> {
        let (book, in_workshop): (i64, _) = (id.parse()?, values["in_workshop"] == "1");
        db::table("book_repairs")
            .upsert(
                db::values! { book_id: book, damage: values["damage"].clone(), in_workshop: in_workshop },
                ["book_id"],
                ["damage", "in_workshop"],
            )
            .await?;

        Ok(Ok(()))
    }

    fn columns(&self) -> Vec<Column> {
        vec![Column::new("damage", "Broken")]
    }

    async fn cells(&self, _: &Request, ids: &[String]) -> laravel::Result<Cells> {
        let repairs = repairs(ids).await?.into_iter();

        Ok(repairs
            .map(|repair| {
                let cell = BTreeMap::from([("damage".to_owned(), repair.damage)]);

                (repair.book_id.to_string(), cell)
            })
            .collect())
    }

    async fn gone(&self, ids: &[String]) -> laravel::Result<()> {
        if repairs(ids).await?.iter().any(|repair| repair.in_workshop) {
            return Err(Invalid::form("A book that is in the workshop can't be deleted.").into());
        }
        db::table("book_repairs")
            .filter(db::col("book_id").is_in(numbers(ids)))
            .delete()
            .await
            .map(drop)
    }
}
