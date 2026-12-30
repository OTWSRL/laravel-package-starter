//! A box on the Dashboard.

mod common;

use common::*;
use handbook_samples::lending::{lend, take_back};
use laravel::db;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use otwdesign_admin::capability::{EDITOR, SUBSCRIBER};
use spatie_permission::HasRoles;

fn create() -> Application {
    with_samples().create()
}

async fn lent(title: &str) -> laravel::Result<i64> {
    let book = db::table("books")
        .insert_get_id(
            db::values! { title: title, author: "Jane Austen", year: 1815, format: "paper", tags: "" },
            "id",
        )
        .await?;
    assert!(lend(book, "ben@example.test".to_owned()).await?);

    Ok(book)
}

/// What the box says to `person`, or `None` where they have no such box. The page names the boxes and the address that
/// answers for all of them, one line of JSON for each.
async fn lending(app: &Application, person: &Account) -> Option<String> {
    // Signed in anew: a session doesn't last as many weeks as a book is lent for.
    let mut browser = Browser::of(app, person).await;
    let boxes = browser.page("/admin").await["props"]["boxes"].clone();
    let is_named = boxes["boxes"].to_string().contains("\"lending\"");
    let answer = match boxes["at"].as_str() {
        Some(at) => browser.get(at).await.text(),
        None => String::new(),
    };
    let line = answer.lines().find(|line| line.contains("\"id\":\"lending\""));
    assert_eq!(line.is_some(), is_named, "{answer}");

    line.map(str::to_owned)
}

#[laravel::test(app = create)]
async fn the_box_says_what_is_lent_and_what_is_late(app: Application) -> laravel::Result<()> {
    let eve = account("Eve", EDITOR).await?;
    let none = lending(&app, &eve).await.expect("the box");
    assert!(none.contains("Every book is here."), "{none}");

    let emma = lent("Emma").await?;
    app.travel((24 * 27).hours());
    let persuasion = lent("Persuasion").await?;
    let in_time = lending(&app, &eve).await.expect("the box");
    assert!(in_time.contains("2 lent") && !in_time.contains(" late\""), "{in_time}");

    app.travel((24 * 2).hours());
    let late = lending(&app, &eve).await.expect("the box");
    assert!(late.contains("2 lent") && late.contains("1 late"), "{late}");
    assert!(late.contains("/admin/late-books"), "{late}");
    // The newest comes first.
    let of = |book: i64| {
        late.find(&format!("/admin/books/{book}/edit"))
            .expect("a link to the book")
    };
    assert!(of(persuasion) < of(emma), "{late}");

    take_back(emma).await?;
    let after = lending(&app, &eve).await.expect("the box");
    assert!(after.contains("1 lent") && !after.contains("Emma"), "{after}");

    Ok(())
}

#[laravel::test(app = create)]
async fn whoever_lends_and_edits_no_books_gets_no_link_to_one(app: Application) -> laravel::Result<()> {
    lent("Emma").await?;
    let ben = account("Ben", SUBSCRIBER).await?;
    assert_eq!(lending(&app, &ben).await, None);

    ben.give_permission_to("lend_books").await?;
    let shown = lending(&app, &ben).await.expect("the box");
    assert!(shown.contains("Emma") && !shown.contains("/admin/books/"), "{shown}");

    Ok(())
}

/// However many books there are, the box asks for as much.
#[laravel::test(app = create)]
async fn the_box_asks_the_database_three_times(app: Application) -> laravel::Result<()> {
    for number in 0..7 {
        lent(&format!("Book {number}")).await?;
    }
    let eve = account("Eve", EDITOR).await?;
    let queries = Queries::listen();
    let shown = lending(&app, &eve).await.expect("the box");
    let asked = queries.take();
    let ours: Vec<_> = asked.iter().filter(|sql| sql.contains("loans")).collect();
    assert_eq!(ours.len(), 3, "{ours:#?}");
    assert!(
        shown.contains("7 lent") && shown.contains("Book 2") && !shown.contains("Book 1\""),
        "{shown}"
    );

    Ok(())
}
