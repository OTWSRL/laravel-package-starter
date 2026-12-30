//! A list that other packages may add to, and a package that does.

mod common;

use common::*;
use laravel::db;
use laravel::testing::prelude::*;
use otwdesign_admin::capability::EDITOR;

const LIST: &str = "/admin/books";
/// The fields of the box, by the names they have in the whole form.
const DAMAGE: &str = "box-repairs-damage";
const IN_WORKSHOP: &str = "box-repairs-in_workshop";

fn create() -> Application {
    with_samples().create()
}

/// Adds a book whose spine is broken, and says where its form is. `in_workshop` is `1` for a book that is there.
async fn add(browser: &mut Browser<'_>, in_workshop: &str) -> laravel::Result<(i64, String)> {
    let book = [
        ("title", "Emma"),
        ("author", "Jane Austen"),
        (DAMAGE, "The spine"),
        (IN_WORKSHOP, in_workshop),
    ];
    let saved = browser.saves(&format!("{LIST}/new"), &book).await;
    assert!(saved.problems().is_empty());
    let id = the_only("books").await?;

    Ok((id, format!("{LIST}/{id}/edit")))
}

async fn damage() -> laravel::Result<Option<String>> {
    db::table("book_repairs").value("damage").await
}

#[laravel::test(app = create)]
async fn what_stands_in_the_box_is_kept_with_the_book(app: Application) -> laravel::Result<()> {
    let eve = user_in("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    let (_, form) = add(&mut browser, "").await?;
    assert_eq!(damage().await?.as_deref(), Some("The spine"));
    let list = browser.page(LIST).await["props"]["rows"].to_string();
    assert!(list.contains("The spine"), "{list}");

    // Another field of the form is wrong: neither is saved.
    let saved = browser.saves(&form, &[("year", "last"), (DAMAGE, "The cover")]).await;
    assert_eq!(
        saved.problem("year"),
        "Enter a whole number for Year, in the digits 0 to 9."
    );
    assert_eq!(damage().await?.as_deref(), Some("The spine"));

    Ok(())
}

#[laravel::test(app = create)]
async fn a_book_in_the_workshop_stays_and_another_takes_its_repair_along(app: Application) -> laravel::Result<()> {
    let eve = user_in("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    let (id, form) = add(&mut browser, "1").await?;

    let said = browser.bulk(LIST, "delete", &[id]).await;
    assert_eq!(said.notice(), "A book that is in the workshop can't be deleted.");
    assert_eq!(db::table("books").count().await?, 1);

    browser.saves(&form, &[(DAMAGE, ""), (IN_WORKSHOP, "")]).await;
    let said = browser.bulk(LIST, "delete", &[id]).await;
    assert_eq!(said.notice(), "Books deleted: 1.");
    assert_eq!(db::table("book_repairs").count().await?, 0);

    Ok(())
}

/// Two people have the form open and type into the box. The second one is told, and overwrites nothing.
#[laravel::test]
async fn the_second_of_two_saves_finds_what_the_first_one_wrote() -> laravel::Result<()> {
    let own = own("handbook_samples_repairs").await?;
    own.app
        .scope(async || {
            let eve = user_in("Eve", EDITOR).await?;
            let mut browser = Browser::of(&own.app, &eve).await;
            let (id, at) = add(&mut browser, "").await?;
            let form = browser.form(&at).await;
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
                    let told = browser.sends(&form, &[(DAMAGE, "The cover")]).await.notice();
                    assert!(told.contains("Somebody else saved this book"), "{told}");
                },
            )
            .await?;
            assert_eq!(damage().await?.as_deref(), Some("The spine, and page 7"));

            Ok::<_, laravel::Error>(())
        })
        .await?;

    own.drop().await
}
