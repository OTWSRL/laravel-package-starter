//! A page of a package's own that a card draws.

mod common;

use common::*;
use handbook_samples::lending::lend;
use laravel::db;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use otwdesign_admin::capability::{AUTHOR, EDITOR, SUBSCRIBER};
use spatie_permission::HasRoles;

const PAGE: &str = "late-books";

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
    let eve = user_in("Eve", EDITOR).await?;
    let late = lent("Emma").await?;
    app.travel((24 * 29).hours());
    let in_time = lent("Persuasion").await?;

    let mut browser = Browser::of(&app, &eve).await;
    let page = browser.card(PAGE).await;
    let shown = page.text();
    assert!(
        shown.contains("Emma") && shown.contains("ben@example.test has had it since"),
        "{shown}"
    );
    assert!(!shown.contains("Persuasion"), "{shown}");

    let loan = [("loan", &*late.to_string())];
    assert!(page.has("back", &loan));
    let first = browser.presses(&page, "back", &loan).await;
    assert_eq!(first.notice(), "The book is back.");
    let left = first.card().expect("the page as it is now").text();
    assert!(left.contains("Every book is back in time."), "{left}");
    let since = back_at(late).await?;
    // At another time: MySQL and MariaDB don't count a row that is written as it was.
    app.travel(1.minutes());
    let second = browser.presses(&page, "back", &loan).await.notice();
    assert!(second.contains("Somebody else took this book back."), "{second}");
    assert_eq!(back_at(late).await?, since);
    assert!(since.is_some() && !is_back(in_time).await?);

    for (action, loan) in [("back", ""), ("burn", "1")] {
        let made_up = browser.presses(&page, action, &[("loan", loan)]).await;
        made_up.assert_not_found();
    }

    Ok(())
}

#[laravel::test(app = create)]
async fn only_whoever_lends_books_sees_the_page(app: Application) -> laravel::Result<()> {
    let sue = user_in("Sue", SUBSCRIBER).await?;
    let loan = lent("Emma").await?;
    let mut browser = Browser::of(&app, &sue).await;
    let menu = browser.page("").await["props"]["admin"]["menu"].to_string();
    assert!(!menu.contains("late-books"), "{menu}");
    browser.get(PAGE).await.assert_forbidden();
    // With the page of somebody who is shown it.
    let eve = user_in("Eve", EDITOR).await?;
    let page = Browser::of(&app, &eve).await.card(PAGE).await;
    let pressed = browser.presses(&page, "back", &[("loan", &loan.to_string())]).await;
    pressed.assert_forbidden();
    assert!(!is_back(loan).await?);

    Ok(())
}

/// The role goes while the press waits for the loan. An author still enters the admin, and may lend no book.
#[laravel::test]
async fn whoever_lost_the_role_meanwhile_takes_nothing_back() -> laravel::Result<()> {
    let own = own("handbook_samples_late").await?;
    own.app
        .scope(async || {
            let eve = user_in("Eve", EDITOR).await?;
            let loan = lent("Emma").await?;
            let mut browser = Browser::of(&own.app, &eve).await;
            let page = browser.card(PAGE).await;
            while_it_waits(
                "loans",
                loan,
                async || {
                    eve.remove_role(EDITOR).await?;

                    eve.assign_role(AUTHOR).await.map(drop)
                },
                async {
                    let pressed = browser.presses(&page, "back", &[("loan", &loan.to_string())]).await;
                    pressed.assert_forbidden();
                },
            )
            .await?;
            assert!(!is_back(loan).await?);

            Ok::<_, laravel::Error>(())
        })
        .await?;

    own.drop().await
}
