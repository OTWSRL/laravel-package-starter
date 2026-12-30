//! Sections, steps, cards and settings screens.

mod common;

use common::*;
use handbook_samples::printers::Printer;
use laravel::db;
use laravel::hash;
use laravel::http::client::Attachment;
use laravel::testing::TestRequest;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use otwdesign_admin::capability::{ADMINISTRATOR, EDITOR};
use serde_json::json;
use spatie_permission::HasRoles;

fn create() -> Application {
    with_samples().create()
}

#[laravel::test(app = create)]
async fn a_person_keeps_a_signature_on_their_own_profile(app: Application) -> laravel::Result<()> {
    let eve = account("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    let profile = browser.page("/admin/profile").await.to_string();
    assert!(profile.contains("Save signature"), "{profile}");

    let at = "/admin/profile/sections/signature/save";
    browser
        .presses(at, json!({ "values": { "line": "Eve, from the desk" } }))
        .await
        .assert_ok();
    let long = "x".repeat(81);
    browser
        .presses(at, json!({ "values": { "line": long } }))
        .await
        .assert_unprocessable();
    browser
        .presses("/admin/profile/sections/signature/other", json!({}))
        .await
        .assert_not_found();
    let kept: Option<String> = db::table("signatures").value("line").await?;
    assert_eq!(kept.as_deref(), Some("Eve, from the desk"));

    // Whoever manages users reads it in their list. It goes with the account.
    let ada = account("Ada", ADMINISTRATOR).await?;
    let mut by_ada = Browser::of(&app, &ada).await;
    let people = by_ada.page("/admin/users").await["props"]["rows"].to_string();
    assert!(people.contains("Eve, from the desk"), "{people}");
    eve.delete().await?;
    assert_eq!(db::table("signatures").count().await?, 0);

    Ok(())
}

async fn sets_a_watchword(person: &Account, word: &str) -> laravel::Result<()> {
    let word = hash::make(word).await?;
    db::table("watchwords")
        .insert(db::values! { person: person.id.to_string(), word: word.as_str() })
        .await?;

    Ok(())
}

fn types(app: &Application, word: &str) -> TestRequest {
    app.post("/admin/login/code")
        .form(vec![("way", "word"), ("code", word)])
}

#[laravel::test(app = create)]
async fn whoever_has_a_watchword_is_asked_for_it(app: Application) -> laravel::Result<()> {
    let eve = account("Eve", EDITOR).await?;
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
    let ada = account("Ada", ADMINISTRATOR).await?;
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

#[laravel::test(app = create)]
async fn a_card_shows_more_to_whoever_typed_their_password_lately(app: Application) -> laravel::Result<()> {
    let ada = account("Ada", ADMINISTRATOR).await?;
    let eve = account("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &ada).await;
    let new = [("name", "Desk"), ("host", "10.0.0.7")];
    browser.saves("/admin/printers/new", &new).await.assert_redirect();
    assert_eq!(Printer::query().count().await?, 1);

    let id = the_only("printers").await?;
    let at = &format!("/admin/printers/{id}/card");
    let refused = browser
        .presses(at, json!({ "action": "test", "values": { "page": "" } }))
        .await
        .text();
    assert!(refused.contains("Say what to print."), "{refused}");
    let printed = browser
        .presses(at, json!({ "action": "test", "values": { "page": "Hello" } }))
        .await
        .text();
    assert!(printed.contains("Desk prints it now."), "{printed}");
    browser
        .presses(at, json!({ "action": "other" }))
        .await
        .assert_not_found();

    // Somebody who holds the capability and doesn't manage users sees the card, and no form.
    eve.give_permission_to("manage_printers").await?;
    let mut hers = Browser::of(&app, &eve).await;
    hers.get(&format!("/admin/printers/{id}/edit")).await.assert_forbidden();
    let card = hers.page(at).await["props"].to_string();
    assert!(
        card.contains("10.0.0.7") && !card.contains("Show the address"),
        "{card}"
    );
    app.travel(16.minutes());
    let card = hers.page(at).await["props"].to_string();
    assert!(
        !card.contains("10.0.0.7") && card.contains("Show the address"),
        "{card}"
    );

    Ok(())
}

#[laravel::test(app = create)]
async fn a_key_is_checked_stored_as_a_secret_and_never_shown(app: Application) -> laravel::Result<()> {
    let ada = account("Ada", ADMINISTRATOR).await?;
    let mut browser = Browser::of(&app, &ada).await;
    let screen = "/admin/settings/weather";
    // The page sends a password as a JSON string, so that nothing trims it.
    let wrong = browser
        .saves(screen, &[("service", "sky"), ("key", "\"nonsense\"")])
        .await;
    assert!(
        refused(wrong).contains("The service doesn't take this key."),
        "{} {}",
        wrong.status(),
        refused(wrong)
    );
    browser
        .saves(screen, &[("service", "sky"), ("key", "\"sky-7f3\"")])
        .await
        .assert_redirect();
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
