//! Sections, steps, cards and settings screens.

mod common;

use common::*;
use handbook_samples::printers::Printer;
use handbook_samples::watchword;
use laravel::db;
use laravel::http::client::Attachment;
use laravel::testing::TestRequest;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use otwdesign_admin::capability::{ADMINISTRATOR, EDITOR};
use spatie_permission::HasRoles;

fn create() -> Application {
    with_samples().create()
}

#[laravel::test(app = create)]
async fn a_person_keeps_a_signature_on_their_own_profile(app: Application) -> laravel::Result<()> {
    let eve = user_in("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    let card = browser.card_of("profile", "signature").await;
    assert!(card.has("save", &[]));

    let line = [("line", "Eve, from the desk")];
    browser.presses(&card, "save", &line).await.assert_ok();
    let long = "x".repeat(81);
    let refused = browser.presses(&card, "save", &[("line", &long)]).await;
    assert!(!refused.problem("line").is_empty());
    browser.presses(&card, "other", &[]).await.assert_not_found();
    let kept: Option<String> = db::table("signatures").value("line").await?;
    assert_eq!(kept.as_deref(), Some("Eve, from the desk"));

    // Whoever manages users reads it in their list. It goes with the account.
    let ada = user_in("Ada", ADMINISTRATOR).await?;
    let mut by_ada = Browser::of(&app, &ada).await;
    let people = by_ada.page("users").await["props"]["rows"].to_string();
    assert!(people.contains("Eve, from the desk"), "{people}");
    eve.delete().await?;
    assert_eq!(db::table("signatures").count().await?, 0);

    Ok(())
}

async fn sets_a_watchword(person: &User, word: &str) -> laravel::Result<()> {
    watchword::set(&person.id.to_string(), word).await
}

fn types(app: &Application, word: &str) -> TestRequest {
    app.post("/admin/login/code")
        .form(vec![("way", "word"), ("code", word)])
}

#[laravel::test(app = create)]
async fn whoever_has_a_watchword_is_asked_for_it(app: Application) -> laravel::Result<()> {
    let eve = user_in("Eve", EDITOR).await?;
    sets_a_watchword(&eve, "sesame").await?;
    let mut browser = Browser::of(&app, &eve).await;
    browser.get("/admin/books").await.assert_redirect_to("/admin/login");

    browser.send(types(&app, "wrong")).await;
    browser.get("/admin/books").await.assert_redirect_to("/admin/login");
    browser.send(types(&app, "sesame")).await;
    browser.get("/admin/books").await.assert_ok();

    Ok(())
}

/// Somebody sets a word while a session of theirs is open that was let in on the password alone. It is asked for the word
/// before it changes anything.
#[laravel::test(app = create)]
async fn a_session_from_before_the_watchword_changes_nothing_without_it(app: Application) -> laravel::Result<()> {
    let ada = user_in("Ada", ADMINISTRATOR).await?;
    let mut browser = Browser::of(&app, &ada).await;
    let import = || {
        app.post("/admin/reports/import")
            .header("sec-fetch-site", "same-origin")
            .attach("books", Attachment::from_data("one\ntwo\n", "books.csv"))
    };
    browser.send(import()).await.assert_redirect_to("/admin/reports");

    sets_a_watchword(&ada, "sesame").await?;
    browser.send(import()).await.assert_redirect_to("/admin/login/code");
    browser.send(types(&app, "sesame")).await;
    browser.send(import()).await.assert_redirect_to("/admin/reports");

    Ok(())
}

/// Another word is set while a session is open that typed the one before. It is asked for the new one before it changes
/// anything, and at a page within a quarter of an hour.
#[laravel::test(app = create)]
async fn a_session_that_typed_an_old_watchword_is_asked_for_the_new_one(app: Application) -> laravel::Result<()> {
    let ada = user_in("Ada", ADMINISTRATOR).await?;
    sets_a_watchword(&ada, "sesame").await?;
    let mut browser = Browser::of(&app, &ada).await;
    browser.send(types(&app, "sesame")).await;
    let new = [("name", "Desk"), ("host", "10.0.0.7")];
    browser.saves("/admin/printers/new", &new).await.assert_redirect();

    sets_a_watchword(&ada, "alohomora").await?;
    browser.get("/admin/books").await.assert_ok();
    let import = app
        .post("/admin/reports/import")
        .header("sec-fetch-site", "same-origin")
        .attach("books", Attachment::from_data("one\ntwo\n", "books.csv"));
    browser.send(import).await.assert_redirect_to("/admin/login/code");
    browser.send(types(&app, "sesame")).await;
    browser
        .get("/admin/books")
        .await
        .assert_redirect_to("/admin/login/code");
    browser.send(types(&app, "alohomora")).await;
    browser.get("/admin/books").await.assert_ok();

    sets_a_watchword(&ada, "sesame").await?;
    app.travel(16.minutes());
    browser
        .get("/admin/books")
        .await
        .assert_redirect_to("/admin/login/code");

    Ok(())
}

#[laravel::test(app = create)]
async fn a_card_shows_more_to_whoever_typed_their_password_lately(app: Application) -> laravel::Result<()> {
    let ada = user_in("Ada", ADMINISTRATOR).await?;
    let eve = user_in("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &ada).await;
    let new = [("name", "Desk"), ("host", "10.0.0.7")];
    browser.saves("/admin/printers/new", &new).await.assert_redirect();
    assert_eq!(Printer::query().count().await?, 1);

    let id = the_only("printers").await?;
    let at = &format!("/admin/printers/{id}/card");
    let card = browser.card(at).await;
    let refused = browser.presses(&card, "test", &[("page", "")]).await;
    assert_eq!(refused.problem("page"), "Say what to print.");
    let printed = browser.presses(&card, "test", &[("page", "Hello")]).await;
    assert_eq!(printed.notice(), "Desk prints it now.");
    browser.presses(&card, "other", &[]).await.assert_not_found();

    // Somebody who holds the capability and doesn't manage users sees the card, and no form.
    eve.give_permission_to("manage_printers").await?;
    let mut hers = Browser::of(&app, &eve).await;
    hers.get(&format!("/admin/printers/{id}/edit")).await.assert_forbidden();
    let card = hers.card(at).await.json().to_string();
    assert!(
        card.contains("10.0.0.7") && !card.contains("Show the address"),
        "{card}"
    );
    app.travel(16.minutes());
    let card = hers.card(at).await.json().to_string();
    assert!(
        !card.contains("10.0.0.7") && card.contains("Show the address"),
        "{card}"
    );

    Ok(())
}

#[laravel::test(app = create)]
async fn a_key_is_checked_stored_as_a_secret_and_never_shown(app: Application) -> laravel::Result<()> {
    let ada = user_in("Ada", ADMINISTRATOR).await?;
    let mut browser = Browser::of(&app, &ada).await;
    let screen = "/admin/settings/weather";
    let wrong = browser.saves(screen, &[("service", "sky"), ("key", "nonsense")]).await;
    assert_eq!(wrong.problem("key"), "The service doesn't take this key.");
    let said = browser.saves(screen, &[("service", "sky"), ("key", "sky-7f3")]).await;
    assert_eq!(said.notice(), "Settings saved.");
    let stored: Option<String> = db::table("weather_settings")
        .filter(db::col("name").eq("key"))
        .value("value")
        .await?;
    assert!(!stored.expect("a key").contains("sky-7f3"));
    assert!(!browser.page(screen).await.to_string().contains("sky-7f3"));

    // Left empty, it stays.
    let key = || db::table("weather_settings").filter(db::col("name").eq("key"));
    browser.saves(screen, &[("roles", "")]).await.assert_redirect();
    assert_eq!(key().count().await?, 1);

    // Stored under another `APP_KEY`, it can't be read. The screen still opens, to have it typed again.
    key().update(db::values! { value: "nothing that can be read" }).await?;
    browser.get(screen).await.assert_ok();

    Ok(())
}
