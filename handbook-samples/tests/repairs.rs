//! A list that other packages may add to, and a package that does.

mod common;

use common::*;
use laravel::db;
use laravel::testing::prelude::*;
use otwdesign_admin::capability::EDITOR;
use serde_json::json;

const LIST: &str = "/admin/books";
const BOX: &str = "box-repairs";

fn create() -> Application {
    with_samples().create()
}

fn broken(what: &str, in_workshop: bool) -> String {
    json!({ "damage": what, "in_workshop": if in_workshop { "1" } else { "" } }).to_string()
}

/// Adds a book with something typed into the box, and says where its form is.
async fn add(browser: &mut Browser<'_>, repair: &str) -> laravel::Result<(i64, String)> {
    let book = [("title", "Emma"), ("author", "Jane Austen"), (BOX, repair)];
    assert_eq!(refused(browser.saves(&format!("{LIST}/new"), &book).await), "");
    let id = the_only("books").await?;

    Ok((id, format!("{LIST}/{id}/edit")))
}

async fn damage() -> laravel::Result<Option<String>> {
    db::table("book_repairs").value("damage").await
}

#[laravel::test(app = create)]
async fn what_stands_in_the_box_is_kept_with_the_book(app: Application) -> laravel::Result<()> {
    let eve = account("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    let (_, form) = add(&mut browser, &broken("The spine", false)).await?;
    assert_eq!(damage().await?.as_deref(), Some("The spine"));
    let list = browser.page(LIST).await["props"]["rows"].to_string();
    assert!(list.contains("The spine"), "{list}");

    // Another field of the form is wrong: neither is saved.
    let wrong = broken("The cover", false);
    let saved = browser.saves(&form, &[("year", "last"), (BOX, &wrong)]).await;
    assert!(refused(saved).contains("Enter a whole number for Year"));
    assert_eq!(damage().await?.as_deref(), Some("The spine"));

    Ok(())
}

#[laravel::test(app = create)]
async fn a_book_in_the_workshop_stays_and_another_takes_its_repair_along(app: Application) -> laravel::Result<()> {
    let eve = account("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    let (id, form) = add(&mut browser, &broken("The spine", true)).await?;

    browser.bulk(LIST, "delete", &[id]).await;
    let told = browser.told(LIST).await;
    assert_eq!(told, "A book that is in the workshop can't be deleted.");
    assert_eq!(db::table("books").count().await?, 1);

    browser.saves(&form, &[(BOX, &broken("", false))]).await;
    browser.bulk(LIST, "delete", &[id]).await;
    assert_eq!(browser.told(LIST).await, "Books deleted: 1.");
    assert_eq!(db::table("book_repairs").count().await?, 0);

    Ok(())
}

/// Two people have the form open and type into the box. The second one is told, and overwrites nothing.
#[laravel::test]
async fn the_second_of_two_saves_finds_what_the_first_one_wrote() -> laravel::Result<()> {
    let own = own("handbook_samples_repairs").await?;
    own.app
        .scope(async || {
            let eve = account("Eve", EDITOR).await?;
            let mut browser = Browser::of(&own.app, &eve).await;
            let (id, at) = add(&mut browser, &broken("The spine", false)).await?;
            let form = browser.form(&at).await;
            let hers = broken("The cover", false);
            while_it_waits(
                "books",
                id,
                async || {
                    db::table("book_repairs")
                        .filter(db::col("book_id").eq(id))
                        .update(db::values! { damage: "The spine, and page 7" })
                        .await
                        .map(drop)
                },
                async {
                    browser.sends(&at, &form, &[(BOX, &hers)]).await.assert_redirect();
                },
            )
            .await?;
            let told = browser.told(&at).await;
            assert!(told.contains("changed"), "{told}");
            assert_eq!(damage().await?.as_deref(), Some("The spine, and page 7"));

            Ok::<_, laravel::Error>(())
        })
        .await?;

    own.drop().await
}
