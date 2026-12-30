//! Pages of a package's own.

mod common;

use common::*;
use laravel::db;
use laravel::http::client::Attachment;
use laravel::testing::prelude::*;
use otwdesign_admin::capability::{ADMINISTRATOR, EDITOR, SUBSCRIBER};
use serde_json::json;

fn create() -> Application {
    with_samples().create()
}

#[laravel::test(app = create)]
async fn a_page_is_in_the_menu_of_whoever_may_open_it(app: Application) -> laravel::Result<()> {
    for (name, role, sees) in [("Eve", EDITOR, true), ("Sue", SUBSCRIBER, false)] {
        let person = account(name, role).await?;
        let mut browser = Browser::of(&app, &person).await;
        let menu = browser.page("/admin").await["props"]["admin"]["menu"].to_string();
        assert_eq!(menu.contains("reports/paper"), sees, "{menu}");
        for page in ["reports", "reports/paper", "reports/years", "reports/secret"] {
            let answer = browser.get(&format!("/admin/{page}")).await;
            if sees {
                answer.assert_ok();
            } else {
                answer.assert_forbidden();
            }
        }
    }
    app.get("/admin/reports").await.assert_redirect();

    Ok(())
}

#[laravel::test(app = create)]
async fn the_reports_stand_in_the_admins_frame_and_on_paper_without_it(app: Application) -> laravel::Result<()> {
    let eve = account("Eve", EDITOR).await?;
    for (title, year) in [("Emma", 1815), ("Persuasion", 1817), ("Sanditon", 1817), ("Unknown", 0)] {
        db::table("books")
            .insert(db::values! { title: title, author: "Jane Austen", year: year, format: "paper", tags: "" })
            .await?;
    }
    let mut browser = Browser::of(&app, &eve).await;

    let page = browser.page("/admin/reports").await["props"].clone();
    assert_eq!(page["title"], "Reports");
    let html = page["options"]["html"].as_str().unwrap_or_default().to_owned();
    for part in [
        "3 books have a year.",
        "data-from=\"/admin/reports/years\"",
        "<span data-year=\"1817\">2</span>",
    ] {
        assert!(html.contains(part), "{part}: {html}");
    }
    // Both files are the package's own, and this site serves them.
    for files in ["styles", "scripts"] {
        let file = page["options"][files][0].as_str().unwrap_or_default().to_owned();
        assert!(file.starts_with("/vendor/reports/reports."), "{page}");
        app.get(file.as_str()).await.assert_ok();
    }

    assert_eq!(
        browser.get("/admin/reports/years").await.json(),
        json!([[1817, 2], [1815, 1]])
    );
    let paper = browser.get("/admin/reports/paper").await.text();
    assert!(
        paper.contains("<li>1817: 2</li>") && paper.starts_with("<!doctype html>"),
        "{paper}"
    );

    Ok(())
}

#[laravel::test(app = create)]
async fn a_page_asks_for_the_password_once_it_is_too_long_ago(app: Application) -> laravel::Result<()> {
    let eve = account("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    browser.get("/admin/reports/secret").await.assert_ok();

    app.travel(16.minutes());
    browser
        .get("/admin/reports/secret")
        .await
        .assert_redirect_to("/admin/confirm");

    Ok(())
}

#[laravel::test(app = create)]
async fn a_file_is_taken_from_whoever_may_send_one(app: Application) -> laravel::Result<()> {
    for (name, role, may) in [("Ada", ADMINISTRATOR, true), ("Eve", EDITOR, false)] {
        let person = account(name, role).await?;
        let mut browser = Browser::of(&app, &person).await;
        let file = Attachment::from_data("one\ntwo\n", "books.csv");
        let request = app
            .post("/admin/reports/import")
            .header("sec-fetch-site", "same-origin")
            .attach("books", file);
        let answer = browser.send(request).await;
        if may {
            answer.assert_redirect_to("/admin/reports");
        } else {
            answer.assert_forbidden();
        }
        // The form is there for whoever may send it, and what it did stands over the next page.
        let page = browser.page("/admin/reports").await["props"].clone();
        let html = page["options"]["html"].as_str().unwrap_or_default();
        assert_eq!(html.contains("action=\"/admin/reports/import\""), may, "{html}");
        let told = page["admin"]["notice"]["message"].as_str();
        assert_eq!(told, may.then_some("2 lines read."));
    }

    Ok(())
}
