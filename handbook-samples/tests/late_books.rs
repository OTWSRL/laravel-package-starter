//! A page of a package's own that a card draws.

mod common;

use common::*;
use handbook_samples::lending::lend;
use laravel::db;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use otwdesign_admin::capability::{EDITOR, SUBSCRIBER};
use serde_json::json;
use spatie_permission::HasRoles;

const PAGE: &str = "/admin/late-books";

fn create() -> Application {
    with_samples().create()
}

/// A book that Ben has, and the number of its loan.
async fn lent(title: &str) -> laravel::Result<i64> {
    let book = db::table("books")
        .insert_get_id(
            db::values! { title: title, author: "Jane Austen", year: 1815, format: "paper", tags: "" },
            "id",
        )
        .await?;
    assert!(lend(book, "ben@example.test".to_owned()).await?);
    let loan: Option<i64> = db::table("loans")
        .filter(db::col("book_id").eq(book))
        .value("id")
        .await?;

    Ok(loan.expect("the loan"))
}

/// When the loan came back, if it has.
async fn back_at(loan: i64) -> laravel::Result<Option<Timestamp>> {
    let at: Option<Option<Timestamp>> = db::table("loans")
        .filter(db::col("id").eq(loan))
        .value("back_at")
        .await?;

    Ok(at.flatten())
}

async fn is_back(loan: i64) -> laravel::Result<bool> {
    Ok(back_at(loan).await?.is_some())
}

#[laravel::test(app = create)]
async fn a_late_book_is_taken_back_once(app: Application) -> laravel::Result<()> {
    let eve = account("Eve", EDITOR).await?;
    let late = lent("Emma").await?;
    app.travel((24 * 29).hours());
    let in_time = lent("Persuasion").await?;

    let mut browser = Browser::of(&app, &eve).await;
    let page = browser.page(PAGE).await["props"].to_string();
    assert!(
        page.contains("Emma") && page.contains("ben@example.test has had it since"),
        "{page}"
    );
    assert!(!page.contains("Persuasion"), "{page}");

    let press = json!({ "action": "back", "values": { "loan": late.to_string() } });
    let first = browser.presses(PAGE, press.clone()).await.text();
    assert!(
        first.contains("The book is back.") && first.contains("Every book is back in time."),
        "{first}"
    );
    let since = back_at(late).await?;
    // At another time: MySQL and MariaDB don't count a row that is written as it was.
    app.travel(1.minutes());
    let second = browser.presses(PAGE, press).await.text();
    assert!(second.contains("Somebody else took this book back."), "{second}");
    assert_eq!(back_at(late).await?, since);
    assert!(since.is_some() && !is_back(in_time).await?);

    for made_up in [
        json!({ "action": "back" }),
        json!({ "action": "burn", "values": { "loan": "1" } }),
    ] {
        browser.presses(PAGE, made_up).await.assert_not_found();
    }

    Ok(())
}

#[laravel::test(app = create)]
async fn only_whoever_lends_books_sees_the_page(app: Application) -> laravel::Result<()> {
    let sue = account("Sue", SUBSCRIBER).await?;
    let loan = lent("Emma").await?;
    let mut browser = Browser::of(&app, &sue).await;
    let menu = browser.page("/admin").await["props"]["admin"]["menu"].to_string();
    assert!(!menu.contains("late-books"), "{menu}");
    browser.get(PAGE).await.assert_forbidden();
    let press = json!({ "action": "back", "values": { "loan": loan.to_string() } });
    browser.presses(PAGE, press).await.assert_forbidden();
    assert!(!is_back(loan).await?);

    Ok(())
}

/// The role goes while the press waits for the loan.
#[laravel::test]
async fn whoever_lost_the_role_meanwhile_takes_nothing_back() -> laravel::Result<()> {
    let own = own("handbook_samples_late").await?;
    own.app
        .scope(async || {
            let eve = account("Eve", EDITOR).await?;
            let loan = lent("Emma").await?;
            let mut browser = Browser::of(&own.app, &eve).await;
            let press = json!({ "action": "back", "values": { "loan": loan.to_string() } });
            while_it_waits("loans", loan, async || eve.remove_role(EDITOR).await.map(drop), async {
                browser.presses(PAGE, press).await.assert_forbidden();
            })
            .await?;
            assert!(!is_back(loan).await?);

            Ok::<_, laravel::Error>(())
        })
        .await?;

    own.drop().await
}
