//! The form that anybody may send.

mod common;

use common::*;
use handbook_samples::wishes::forget_old_wishes;
use laravel::mail::Message;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use laravel::{db, mail};

fn create() -> Application {
    with_samples().create()
}

async fn waiting() -> laravel::Result<u64> {
    db::table("wishes").count().await
}

#[laravel::test(app = create)]
async fn a_wish_is_kept_as_text_and_a_long_one_is_refused(app: Application) -> laravel::Result<()> {
    app.get("/wishes").await.assert_ok().assert_see_html("name=\"_token\"");
    let sent = app.post("/wishes").form([("title", "<b>Emma</b>"), ("why", "")]).await;
    sent.assert_redirect();
    let title: Option<String> = db::table("wishes").value("title").await?;
    assert_eq!(title.unwrap_or_default(), "<b>Emma</b>");
    let long = "a".repeat(121);
    let sent = app.post("/wishes").form([("title", long.as_str()), ("why", "")]).await;
    assert!(refused(&sent).contains("title"), "{}", refused(&sent));
    assert_eq!(waiting().await?, 1);

    Ok(())
}

#[laravel::test(app = create)]
async fn a_program_that_sends_many_is_stopped(app: Application) -> laravel::Result<()> {
    for _ in 0..3 {
        app.post("/wishes")
            .form([("title", "Emma"), ("why", "")])
            .await
            .assert_redirect();
    }
    let fourth = app.post("/wishes").form([("title", "Emma"), ("why", "")]).await;
    assert_eq!(fourth.status().as_u16(), 429);
    assert_eq!(waiting().await?, 3);

    Ok(())
}

#[laravel::test(app = create)]
async fn the_table_has_an_end(app: Application) -> laravel::Result<()> {
    for _ in 0..500 {
        db::table("wishes")
            .insert(db::values! { title: "Emma", why: "", sent_at: laravel::now() - (24 * 31).hours() })
            .await?;
    }
    app.post("/wishes")
        .form([("title", "One more"), ("why", "")])
        .await
        .assert_redirect();
    assert_eq!(waiting().await?, 500);
    assert_eq!(forget_old_wishes().await?, 500);

    Ok(())
}

#[laravel::test(app = create)]
async fn a_visit_within_the_minute_asks_nothing(app: Application) -> laravel::Result<()> {
    app.get("/wishes").await.assert_ok();
    let queries = Queries::listen();
    app.get("/wishes").await.assert_ok().assert_see_html("0 wishes wait");
    assert_eq!(queries.take(), Vec::<String>::new());
    app.post("/wishes")
        .form([("title", "Emma"), ("why", "")])
        .await
        .assert_redirect();
    app.travel(61.seconds());
    app.get("/wishes").await.assert_see_html("1 wishes wait");

    Ok(())
}

#[laravel::test(app = create)]
async fn nobody_is_flooded_with_mail_through_the_form(app: Application) -> laravel::Result<()> {
    let letters = mail::fake();
    for address in ["ben@example.test", "Ben@example.test", "BEN@example.test"] {
        let form = [("title", "Emma"), ("why", "Buy pills"), ("email", address)];
        app.post("/wishes").form(form).await.assert_redirect();
    }
    letters.assert_queued_times::<Message>(2);
    assert_eq!(waiting().await?, 3);

    Ok(())
}
