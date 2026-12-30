//! A list with all its controls, and a form with most kinds of field.

mod common;

use common::*;
use laravel::db;
use laravel::testing::TestResponse;
use laravel::testing::prelude::*;
use otwdesign_admin::capability::{EDITOR, SUBSCRIBER};
use serde_json::json;

const LIST: &str = "/admin/books";

fn create() -> Application {
    with_samples().create()
}

/// The titles of the list at `path`.
async fn titles(browser: &mut Browser<'_>, path: &str) -> Vec<String> {
    let rows = browser.page(path).await["props"]["rows"].clone();

    rows.as_array()
        .into_iter()
        .flatten()
        .map(|row| row["cells"]["title"].as_str().unwrap_or_default().to_owned())
        .collect()
}

/// Adds a shelf with the form beside the list.
async fn put_up<'a>(app: &Application, browser: &'a mut Browser<'_>, name: &str) -> &'a TestResponse {
    let form = vec![("values[name]", name), ("values[parent]", "")];

    browser.send(app.post("/admin/shelves").form(form)).await
}

#[laravel::test(app = create)]
async fn a_list_is_searched_sorted_and_narrowed(app: Application) -> laravel::Result<()> {
    let eve = account("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    put_up(&app, &mut browser, "Kitchen").await.assert_redirect();
    let shelf = the_only("shelves").await?;
    let its_number = shelf.to_string();
    let on_it = [
        ("title", "Bread"),
        ("author", "Ada"),
        ("year", "1984"),
        ("shelves", its_number.as_str()),
    ];
    browser.saves(&format!("{LIST}/new"), &on_it).await.assert_redirect();
    let a_file = [
        ("title", "Atlas"),
        ("author", "Bob"),
        ("format", "file"),
        ("address", "/files/atlas.pdf"),
    ];
    browser.saves(&format!("{LIST}/new"), &a_file).await.assert_redirect();

    assert_eq!(titles(&mut browser, LIST).await, ["Atlas", "Bread"]);
    let on_the_shelf = format!("?filter%5Bshelf%5D={shelf}");
    for (question, found) in [
        ("?s=brea", vec!["Bread"]),
        ("?s=bob", vec!["Atlas"]),
        ("?orderby=year&order=desc", vec!["Bread", "Atlas"]),
        ("?view=file", vec!["Atlas"]),
        ("?view=paper", vec!["Bread"]),
        (on_the_shelf.as_str(), vec!["Bread"]),
    ] {
        assert_eq!(
            titles(&mut browser, &format!("{LIST}{question}")).await,
            found,
            "{question}"
        );
    }

    Ok(())
}

#[laravel::test(app = create)]
async fn a_form_judges_what_only_the_package_knows(app: Application) -> laravel::Result<()> {
    let eve = account("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    let new = format!("{LIST}/new");
    let book = |more: &[(&'static str, &'static str)]| [&[("title", "Bread"), ("author", "Ada")], more].concat();

    for (sent, says) in [
        (book(&[("year", "last")]), "A year is a number, such as 1984."),
        // It shows when the format is a file, and is asked for then.
        (
            book(&[("format", "file"), ("address", "")]),
            "Address of the file is required.",
        ),
        (book(&[("owner", "99")]), "Choose one of the options for Belongs to."),
        (book(&[("shelves", "99")]), "Shelves"),
    ] {
        let answer = browser.saves(&new, &sent).await;
        let said = refused(answer);
        assert!(said.contains(says), "{sent:?}: {said}");
    }
    let owner = eve.id.to_string();
    let good = [
        ("title", "Bread"),
        ("author", "Ada"),
        ("owner", owner.as_str()),
        ("tags", "rye, oven"),
    ];
    browser.saves(&new, &good).await.assert_redirect();
    let form = format!("{LIST}/{}/edit", the_only("books").await?);
    let form = browser.page(&form).await["props"]["values"].clone();
    assert_eq!(form["tags"], "rye, oven");
    assert_eq!(form["owner"], owner);
    let names = browser.get("/admin/book-tags?lookup=tags&s=ry").await;
    assert_eq!(names.json(), json!([["rye", 1]]));
    let sue = account("Sue", SUBSCRIBER).await?;
    let mut hers = Browser::of(&app, &sue).await;
    hers.get("/admin/book-tags?lookup=tags&s=ry").await.assert_forbidden();

    Ok(())
}

#[laravel::test(app = create)]
async fn a_lookup_asks_the_database_for_what_was_typed(app: Application) -> laravel::Result<()> {
    let eve = account("Eve", EDITOR).await?;
    account("Bob", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;

    let found = browser.page(&format!("{LIST}/new?lookup=owner&s=bo")).await["props"]["fields"].to_string();
    assert!(found.contains("Bob") && !found.contains("\"Eve\""), "{found}");

    Ok(())
}

#[laravel::test(app = create)]
async fn a_shelf_is_added_beside_its_list_and_has_a_name_of_its_own(app: Application) -> laravel::Result<()> {
    let eve = account("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    browser
        .get("/admin/shelves/new")
        .await
        .assert_redirect_to("/admin/shelves");
    put_up(&app, &mut browser, "Kitchen").await.assert_redirect();
    let again = put_up(&app, &mut browser, "Kitchen").await;
    assert!(refused(again).contains("There is a shelf with this name already."));

    browser
        .bulk("/admin/shelves", "delete", &[the_only("shelves").await?])
        .await;
    assert_eq!(browser.told("/admin/shelves").await, "Shelves deleted: 1.");
    assert_eq!(db::table("shelves").count().await?, 0);

    // A command takes a shelf down, and the book that stood on it stays.
    put_up(&app, &mut browser, "Hall").await.assert_redirect();
    let shelf = the_only("shelves").await?;
    let on_it = [("title", "Bread"), ("author", "Ada"), ("shelves", &shelf.to_string())];
    browser.saves(&format!("{LIST}/new"), &on_it).await.assert_redirect();
    assert_eq!(db::table("book_shelf").count().await?, 1);
    assert_eq!(handbook_samples::shelves::take_down(vec![shelf]).await?, 1);
    assert_eq!(db::table("book_shelf").count().await?, 0);
    assert_eq!(titles(&mut browser, LIST).await, ["Bread"]);

    Ok(())
}
