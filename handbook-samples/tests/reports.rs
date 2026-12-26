//! Pages of a package's own.

mod common;

use common::*;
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
        assert_eq!(menu.contains("reports/years"), sees, "{menu}");
        let page = browser.get("/admin/reports").await;
        if sees {
            page.assert_ok().assert_see("0 books are kept.");
            assert_eq!(browser.get("/admin/reports/years").await.json(), json!([]));
        } else {
            page.assert_forbidden();
            for page in ["/admin/reports/years", "/admin/reports/secret"] {
                browser.get(page).await.assert_forbidden();
            }
        }
    }
    app.get("/admin/reports").await.assert_redirect();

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
            answer.assert_ok().assert_see("2 lines read.");
        } else {
            answer.assert_forbidden();
        }
    }

    Ok(())
}
