//! "Put on a shelf": a bulk action that a page of its own asks more about.

mod common;

use common::*;
use laravel::db;
use laravel::testing::prelude::*;
use otwdesign_admin::capability::{AUTHOR, EDITOR, SUBSCRIBER};
use spatie_permission::HasRoles;

fn create() -> Application {
    with_samples().create()
}

async fn book(title: &str) -> laravel::Result<i64> {
    let book = db::values! { title: title, author: "Jane Austen", year: 1815, format: "paper", tags: "" };

    db::table("books").insert_get_id(book, "id").await
}

async fn shelf(name: &str) -> laravel::Result<i64> {
    db::table("shelves")
        .insert_get_id(db::values! { name: name }, "id")
        .await
}

/// The books on a shelf.
async fn on(shelf: i64) -> laravel::Result<Vec<i64>> {
    db::table("book_shelf")
        .filter(db::col("shelf_id").eq(shelf))
        .order_by("book_id")
        .pluck("book_id")
        .await
}

#[laravel::test(app = create)]
async fn the_ticked_books_are_put_on_the_shelf_that_is_chosen(app: Application) -> laravel::Result<()> {
    let eve = user_in("Eve", EDITOR).await?;
    let (emma, persuasion, other) = (book("Emma").await?, book("Persuasion").await?, book("Sanditon").await?);
    let (novels, old) = (shelf("Novels").await?, shelf("Old").await?);
    let was_there = db::values! { book_id: emma, shelf_id: novels };
    db::table("book_shelf").insert(was_there).await?;

    let mut browser = Browser::of(&app, &eve).await;
    let list = browser.page("books").await["props"].to_string();
    assert!(list.contains("shelve-books"), "the list leads to the page: {list}");
    // Somebody else took one off meanwhile, and a hand wrote the rest.
    let page = browser
        .card(&format!("shelve-books?ids={emma},{persuasion},999,x"))
        .await;
    assert!(
        page.text().contains("Emma") && !page.text().contains("Sanditon"),
        "{}",
        page.text()
    );

    let nothing = browser.presses(&page, "shelve", &[]).await;
    assert_eq!(nothing.problem("shelf"), "Choose a shelf.");
    let said = browser
        .presses(&page, "shelve", &[("shelf", &novels.to_string())])
        .await;
    assert_eq!(said.notice(), "2 books are on “Novels”.");
    assert_eq!(on(novels).await?, [emma, persuasion], "{other} was not ticked");

    db::table("shelves").filter(db::col("id").eq(old)).delete().await?;
    let gone = browser.presses(&page, "shelve", &[("shelf", &old.to_string())]).await;
    assert_eq!(gone.problem("shelf"), "This shelf is gone. Choose another one.");
    assert!(on(old).await?.is_empty());

    Ok(())
}

#[laravel::test(app = create)]
async fn who_may_not_change_books_has_no_such_page_and_the_action_itself_does_nothing(
    app: Application,
) -> laravel::Result<()> {
    let (eve, sam) = (user_in("Eve", EDITOR).await?, user_in("Sam", SUBSCRIBER).await?);
    let (emma, novels) = (book("Emma").await?, shelf("Novels").await?);
    let at = format!("shelve-books?ids={emma}");

    let mut by_eve = Browser::of(&app, &eve).await;
    let said = by_eve.bulk("books", "shelve", &[emma]).await;
    assert!(
        said.notice().starts_with("No book was put on a shelf."),
        "{}",
        said.notice()
    );
    assert_eq!(db::table("books").count().await?, 1, "nor was it deleted");

    let page = by_eve.card(&at).await;
    let mut by_sam = Browser::of(&app, &sam).await;
    by_sam.get(&at).await.assert_forbidden();
    let sent = by_sam.presses(&page, "shelve", &[("shelf", &novels.to_string())]).await;
    sent.assert_forbidden();
    assert!(on(novels).await?.is_empty());

    Ok(())
}

/// The role goes while the press waits for the book. An author still enters the admin, and may change no book.
#[laravel::test]
async fn whoever_lost_the_role_meanwhile_puts_nothing_on_a_shelf() -> laravel::Result<()> {
    let own = own("handbook_samples_shelving").await?;
    own.app
        .scope(async || {
            let eve = user_in("Eve", EDITOR).await?;
            let (emma, novels) = (book("Emma").await?, shelf("Novels").await?);
            let mut browser = Browser::of(&own.app, &eve).await;
            let page = browser.card(&format!("shelve-books?ids={emma}")).await;
            while_it_waits(
                "books",
                emma,
                async || {
                    eve.remove_role(EDITOR).await?;

                    eve.assign_role(AUTHOR).await.map(drop)
                },
                async {
                    let pressed = browser
                        .presses(&page, "shelve", &[("shelf", &novels.to_string())])
                        .await;
                    pressed.assert_forbidden();
                },
            )
            .await?;
            assert!(on(novels).await?.is_empty());

            Ok::<_, laravel::Error>(())
        })
        .await?;

    own.drop().await
}
