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
    let eve = user_in("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    let new = [("title", "Rust"), ("address", "https://www.rust-lang.org")];

    let refused = browser
        .saves(
            &format!("{LIST}/new"),
            &[("title", "Bad"), ("address", "javascript:alert(1)")],
        )
        .await;
    assert_eq!(
        refused.problem("address"),
        "An address begins with https:// or http://."
    );
    browser.saves(&format!("{LIST}/new"), &new).await.assert_redirect();
    let list = browser.list(LIST).await;
    assert_eq!(list.column("title"), ["Rust"]);
    let id = list.ids().remove(0);

    let form = format!("{LIST}/{id}/edit");
    browser
        .saves(&form, &[("title", "Rust's own site")])
        .await
        .assert_redirect();
    let form = browser.form(&form).await;
    assert_eq!(form.value("title"), "Rust's own site");
    assert_eq!(form.value("address"), "https://www.rust-lang.org");

    let said = browser.bulk(LIST, "delete", &[id]).await;
    assert_eq!(said.notice(), "Links deleted: 1.");

    Ok(())
}

#[laravel::test(app = create)]
async fn a_subscriber_finds_no_links(app: Application) -> laravel::Result<()> {
    let sue = user_in("Sue", SUBSCRIBER).await?;
    let mut browser = Browser::of(&app, &sue).await;

    browser.get(LIST).await.assert_forbidden();

    Ok(())
}
