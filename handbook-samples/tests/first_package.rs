//! The package of the page "Your first package".

mod common;

use common::*;
use laravel::testing::prelude::*;
use otwdesign_admin::capability::{EDITOR, SUBSCRIBER};

const LIST: &str = "/admin/links";

fn create() -> Application {
    builder()
        .with_providers(|providers| {
            providers.add(laravel_links::LinksServiceProvider);
        })
        .create()
}

#[laravel::test(app = create)]
async fn an_editor_adds_changes_and_deletes_a_link(app: Application) -> laravel::Result<()> {
    let eve = account("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    let new = [("title", "Rust"), ("address", "https://www.rust-lang.org")];

    let refused_one = browser
        .saves(
            &format!("{LIST}/new"),
            &[("title", "Bad"), ("address", "javascript:alert(1)")],
        )
        .await;
    assert!(refused(refused_one).contains("An address begins with https:// or http://."));
    browser.saves(&format!("{LIST}/new"), &new).await.assert_redirect();
    let rows = browser.page(LIST).await["props"]["rows"].clone();
    assert_eq!(rows.as_array().map(Vec::len), Some(1));
    assert_eq!(rows[0]["cells"]["title"], "Rust");
    let id: i64 = rows[0]["id"].as_str().expect("an id").parse().expect("a number");

    let form = format!("{LIST}/{id}/edit");
    browser
        .saves(&form, &[("title", "Rust's own site")])
        .await
        .assert_redirect();
    let page = browser.page(&form).await;
    assert_eq!(page["props"]["values"]["title"], "Rust's own site");
    assert_eq!(page["props"]["values"]["address"], "https://www.rust-lang.org");

    browser.bulk(LIST, "delete", &[id]).await;
    assert_eq!(browser.told(LIST).await, "Links deleted: 1.");

    Ok(())
}

#[laravel::test(app = create)]
async fn a_subscriber_finds_no_links(app: Application) -> laravel::Result<()> {
    let sue = account("Sue", SUBSCRIBER).await?;
    let mut browser = Browser::of(&app, &sue).await;

    browser.get(LIST).await.assert_forbidden();

    Ok(())
}
