//! The settings screen, and the mail that says that records wait.

mod common;

use common::*;
use laravel::db;
use laravel::mail::{self, Message};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use otwdesign_admin::capability::{ADMINISTRATOR, CONTRIBUTOR, EDITOR};

/// Writes the record `title` as somebody at the form does.
async fn writes(browser: &mut Browser<'_>, title: &str, more: &[(&str, &str)]) {
    let changes = [&[("title", title), ("message", "In more words.")], more].concat();
    let said = browser.saves(&format!("{LIST}/new"), &changes).await;
    assert_eq!(said.notice(), "Site notice added.");
}

#[laravel::test(app = common::create)]
async fn an_administrator_says_who_is_told(app: Application) -> laravel::Result<()> {
    let ada = user_in("Ada", ADMINISTRATOR).await?;
    let mut browser = Browser::of(&app, &ada).await;

    let refused = browser.saves(SETTINGS, &[("tells", "1")]).await;
    assert_eq!(refused.problem("address"), "Send it to is required.");
    let refused = browser.saves(SETTINGS, &[("tells", "1"), ("address", "nobody")]).await;
    assert!(!refused.problem("address").is_empty());

    let named = [("tells", "1"), ("address", "desk@example.test")];
    assert_eq!(browser.saves(SETTINGS, &named).await.notice(), "Settings saved.");
    assert_eq!(browser.form(SETTINGS).await.value("address"), "desk@example.test");

    Ok(())
}

/// Sets the settings past the screen.
async fn tells(tells: bool, address: &str) -> laravel::Result<()> {
    db::table("site_notices_settings")
        .update(db::values! { tells: tells, address: address })
        .await
        .map(drop)
}

/// `sync`, the queue of the tests, runs a job at once: so each record has its mail here.
#[laravel::test(app = common::create)]
async fn a_record_that_waits_is_told_of_once_somebody_is_named(app: Application) -> laravel::Result<()> {
    let (cal, eve) = (user_in("Cal", CONTRIBUTOR).await?, user_in("Eve", EDITOR).await?);
    let mail = mail::fake();
    let (mut cal, mut eve) = (Browser::of(&app, &cal).await, Browser::of(&app, &eve).await);

    writes(&mut cal, "Nobody is named", &[]).await;
    assert!(mail.sent::<Message>().is_empty());
    tells(false, "desk@example.test").await?;
    writes(&mut cal, "Nobody wants to know", &[]).await;
    assert!(mail.sent::<Message>().is_empty());

    tells(true, "desk@example.test").await?;
    writes(&mut eve, "Shown at once", &[("showing", "1")]).await;
    assert!(mail.sent::<Message>().is_empty(), "nothing of it waits");

    writes(&mut cal, "<b>Buy now</b>", &[]).await;
    let sent = mail.sent::<Message>();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].to()[0].email(), "desk@example.test");
    assert_eq!(sent[0].subject(), "3 site notices wait for you");
    let text = sent[0].text().unwrap_or_default();
    assert!(
        text.contains("https://example.test/admin/site-notices?view=waiting"),
        "{text}"
    );
    assert!(!text.contains("Buy now"), "what somebody typed isn't sent: {text}");

    Ok(())
}

/// On a queue it is one job however many records came, and it sends one mail a few minutes later.
#[laravel::test]
async fn many_records_are_one_job_and_one_mail() -> laravel::Result<()> {
    let app = builder().with_env("QUEUE_CONNECTION", "database").create();

    app.scope(async || {
        let cal = user_in("Cal", CONTRIBUTOR).await?;
        tells(true, "desk@example.test").await?;
        let mail = mail::fake();
        let mut browser = Browser::of(&app, &cal).await;

        for title in ["One", "Two", "Three"] {
            writes(&mut browser, title, &[]).await;
        }
        assert_eq!(db::table("jobs").count().await?, 1);
        let works = async || {
            app.command("queue:work --stop-when-empty").await.assert_exit_code(0);
        };
        works().await;
        assert!(mail.sent::<Message>().is_empty(), "it waits for more of them");
        app.travel(6.minutes());
        works().await;
        let sent = mail.sent::<Message>();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].subject(), "3 site notices wait for you");

        // The next one has a job of its own again.
        writes(&mut browser, "Four", &[]).await;
        assert_eq!(db::table("jobs").count().await?, 1);

        Ok(())
    })
    .await
}
