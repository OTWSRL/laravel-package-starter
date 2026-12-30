//! A box on the form of a post, and a column in the list of posts: what a search engine shows of each. The posts are
//! another package's, which knows nothing of this one.

use std::collections::BTreeMap;

use laravel::container::Registrar;
use laravel::db;
use laravel::prelude::*;
use laravel::view::View;
use otwdesign_admin::capability::{AUTHOR, EDITOR};
use otwdesign_admin::{Cells, Column, Extension, Field, IntegerKey, Invalid, Person, RegistersAdmin, Values};
use otwdesign_content::{Kind, find_published};
use serde::Serialize;

const EDIT: &str = "edit_search_listings";

pub(crate) fn register(app: &mut Registrar) {
    let admin = app.admin();
    admin.capability(EDIT, "Edit search listings").roles([AUTHOR, EDITOR]);
    admin.extend("posts", SearchListing);

    app.views().namespace("listings", laravel::embed!("resources/listings"));
    app.routing().web(|route| {
        route.get("/read/{slug}", read);
    });
}

/// What was typed into the box of one post.
#[derive(Debug, Clone, Default, Serialize, db::FromRow)]
pub struct Listing {
    post_id: i64,
    pub title: String,
    pub description: String,
}

/// For the head of a post's page. Empty, for a post nobody wrote anything for.
pub async fn listing(post: i64) -> laravel::Result<Listing> {
    Ok(listings(vec![post]).await?.pop().unwrap_or_default())
}

async fn listings(posts: Vec<i64>) -> laravel::Result<Vec<Listing>> {
    db::table("search_listings")
        .filter(db::col("post_id").is_in(posts))
        .get()
        .await
}

/// The admin hands an id over as text. A post's is a number.
fn numbers(ids: &[String]) -> Vec<i64> {
    ids.iter().filter_map(|id| i64::spelled(id)).collect()
}

struct SearchListing;

impl Extension for SearchListing {
    fn id(&self) -> &str {
        "listings"
    }

    fn title(&self) -> Option<&str> {
        Some("Search engine listing")
    }

    fn capability(&self) -> Option<&str> {
        Some(EDIT)
    }

    async fn fields(&self, _: &Request, _: Option<&str>) -> laravel::Result<Vec<Field>> {
        Ok(vec![
            Field::text("title", "Title")
                .max(60)
                .help("Left empty, it is the post's own."),
            Field::textarea("description", "Description").max(160),
        ])
    }

    /// What the box shows. A post from before this package, or from a script, has nothing here.
    async fn load(&self, id: &str) -> laravel::Result<Values> {
        let Some(listing) = listings(numbers(&[id.to_owned()])).await?.pop() else {
            return Ok(Values::new());
        };

        Ok(Values::from([
            ("title".to_owned(), listing.title),
            ("description".to_owned(), listing.description),
        ]))
    }

    /// Inside the transaction that saves the post.
    async fn save(&self, id: &str, values: &Values, _: &Person) -> laravel::Result<Result<(), Invalid>> {
        let (title, description) = (&values["title"], &values["description"]);
        if title.is_empty() && description.is_empty() {
            return self.gone(&[id.to_owned()]).await.map(Ok);
        }
        if (1..50).contains(&description.chars().count()) {
            let why = "Write 50 characters or more, or leave it empty.";
            return Ok(Err(Invalid::field("description", why)));
        }
        let post: i64 = id.parse()?;
        db::table("search_listings")
            .upsert(
                db::values! { post_id: post, title: title.clone(), description: description.clone() },
                ["post_id"],
                ["title", "description"],
            )
            .await?;

        Ok(Ok(()))
    }

    fn columns(&self) -> Vec<Column> {
        vec![Column::new("title", "In search")]
    }

    /// One statement for a whole page of the list.
    async fn cells(&self, _: &Request, ids: &[String]) -> laravel::Result<Cells> {
        let listings = listings(numbers(ids)).await?.into_iter();

        Ok(listings
            .map(|listing| {
                let cell = BTreeMap::from([("title".to_owned(), listing.title)]);

                (listing.post_id.to_string(), cell)
            })
            .collect())
    }

    /// Inside the transaction that deletes these posts for good.
    async fn gone(&self, ids: &[String]) -> laravel::Result<()> {
        db::table("search_listings")
            .filter(db::col("post_id").is_in(numbers(ids)))
            .delete()
            .await
            .map(drop)
    }
}

/// `GET /read/{slug}`: a post, with its listing in the head of the page.
async fn read(Params(slug): Params<String>) -> laravel::Result<View> {
    let Some(post) = find_published(Kind::Post, &slug).await? else {
        laravel::abort!(404);
    };
    let listing = listing(post.id).await?;

    Ok(view(
        "listings::read",
        data! { listing, title => post.title, body => post.body },
    ))
}
