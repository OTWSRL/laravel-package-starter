//! A package beside the others: their posts, their files, a channel for sign-in codes, a service that sends mail.

mod common;

use common::*;
use laravel::http::Method;
use laravel::http::client::{self, Attachment, response};
use laravel::mail::{self, Message};
use laravel::testing::prelude::*;
use laravel::{db, storage};
use otwdesign_admin::capability::ADMINISTRATOR;
use serde_json::{Value, json};

fn create() -> Application {
    builder()
        .with_env("APP_KEY", "base64:MDEyMzQ1Njc4OTAxMjM0NTY3ODkwMTIzNDU2Nzg5MDE=")
        .with_env("QUEUE_CONNECTION", "sync")
        .with_providers(|providers| {
            providers.add(otwdesign_content::service_provider::<User>());
            providers.add(otwdesign_media::service_provider::<User>());
            providers.add(otwdesign_otp::service_provider::<User>());
            providers.add(otwdesign_mailer::service_provider::<User>());
            providers.add(handbook_samples::others::service_provider());
        })
        .create()
}

/// A picture of one dot.
const DOT: &[u8] = b"\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\x49\x48\x44\x52\x00\x00\x00\x01\x00\x00\x00\x01\x08\x02\x00\x00\x00\x90\x77\x53\xde\x00\x00\x00\x0c\x49\x44\x41\x54\x78\x9c\x63\x50\x70\x68\x00\x00\x01\x64\x00\xe1\xc7\x13\xc9\xf6\x00\x00\x00\x00\x49\x45\x4e\x44\xae\x42\x60\x82";

#[laravel::test(app = create)]
async fn the_newest_posts_have_their_pictures_and_drafts_are_nowhere(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("public")?;
    let ada = user_in("Ada", ADMINISTRATOR).await?;
    let mut browser = Browser::of(&app, &ada).await;
    let request = app
        .post("/admin/media/upload")
        .attach("file", Attachment::from_data(DOT.to_vec(), "dot.png"));
    let taken = browser.send(request).await;
    assert_eq!(taken.status().as_u16(), 201, "{}", taken.text());
    let picture = taken.json()["row"]["id"].as_str().unwrap_or_default().to_owned();

    let written = [
        ("status", "publish"),
        ("title", "Tea & <cake>"),
        ("body", "<p>Come in</p>"),
    ];
    let with_picture = [&written[..], &[("featured_media", &picture)]].concat();
    assert!(
        browser
            .saves("/admin/posts/new", &with_picture)
            .await
            .problems()
            .is_empty()
    );
    let draft = [("status", "draft"), ("title", "Not yet"), ("body", "<p>Wait</p>")];
    assert!(browser.saves("/admin/posts/new", &draft).await.problems().is_empty());

    let kept: Option<i64> = db::table("content_entries").value("featured_media").await?;
    assert!(kept.is_some());
    let queries = Queries::listen();
    let latest = app.get("/latest").await;
    let asked = queries.take();
    assert_eq!(asked.len(), 3, "the posts, and their pictures in two: {asked:#?}");
    let reads_a_text = |sql: &String| {
        sql.split(" from ")
            .next()
            .is_some_and(|columns| columns.contains("body"))
    };
    assert!(!asked.iter().any(reads_a_text), "{asked:#?}");
    let latest = latest.text();
    assert!(latest.contains("Tea &amp; &lt;cake&gt;"), "{latest}");
    assert!(latest.contains("dot"), "the picture: {latest}");
    assert!(!latest.contains("Not yet"), "{latest}");

    let slug: Option<String> = db::table("content_entries")
        .filter(db::col("status").eq("publish"))
        .value("public_slug")
        .await?;
    app.get(format!("/latest/{}", slug.unwrap_or_default()))
        .await
        .assert_ok()
        .assert_see_html("<p>Come in</p>");
    app.get("/latest/not-yet").await.assert_not_found();

    Ok(())
}

/// "Discourage search engines" of Posts and Pages: the header is on the pages of the `web` group by itself, and on one in no
/// group by its own line. The sitemap isn't there.
#[laravel::test(app = create)]
async fn search_engines_are_told_on_every_page_and_find_no_sitemap(app: Application) -> laravel::Result<()> {
    const SAID: &str = "x-robots-tag";
    let ada = user_in("Ada", ADMINISTRATOR).await?;
    let mut browser = Browser::of(&app, &ada).await;
    let post = [
        ("status", "publish"),
        ("title", "Tea & <cake>"),
        ("body", "<p>Come in</p>"),
    ];
    assert!(browser.saves("/admin/posts/new", &post).await.problems().is_empty());
    for page in ["/latest", "/latest/tea-cake", "/titles"] {
        app.get(page).await.assert_ok().assert_header_missing(SAID);
    }
    let sitemap = app.get("/latest.txt").await.assert_ok().text();
    assert_eq!(sitemap, "https://example.test/latest/tea-cake\n");

    let saved = browser
        .saves("/admin/settings/reading", &[("discourage_search_engines", "1")])
        .await;
    assert!(saved.problems().is_empty());
    for page in ["/latest", "/latest/tea-cake", "/titles"] {
        app.get(page).await.assert_ok().assert_header(SAID, "noindex, nofollow");
        // As `curl -I` asks.
        app.request(Method::HEAD, page)
            .await
            .assert_ok()
            .assert_header(SAID, "noindex, nofollow");
    }
    app.get("/titles").await.assert_see_html("Tea &amp; &lt;cake&gt;");
    app.get("/latest.txt").await.assert_not_found();

    Ok(())
}

#[laravel::test(app = create)]
async fn a_code_goes_to_a_pager(app: Application) -> laravel::Result<()> {
    let http = client::fake();
    let ada = user_in("Ada", ADMINISTRATOR).await?;
    let mut browser = Browser::of(&app, &ada).await;
    let card = browser.card_of("profile", "two_step").await;
    let wrong = [("way", "pager"), ("pager", "12")];
    let answer = browser.presses(&card, "send", &wrong).await.problem("pager");
    assert!(answer.contains("seven digits"), "{answer}");
    http.assert_sent_count(0);
    let right = [("way", "pager"), ("pager", "555-01 23")];
    browser.presses(&card, "send", &right).await.assert_ok();
    http.assert_sent(|request| {
        let sent: Value = request.json().unwrap_or_default();

        request.url() == "https://pager.example/send" && sent["to"] == "5550123"
    });

    Ok(())
}

#[laravel::test(app = create)]
async fn the_sites_mail_goes_by_pigeon(app: Application) -> laravel::Result<()> {
    let http = client::fake().with("pigeons.example/*", response().json(json!({ "bird": "Bertha" })));
    let ada = user_in("Ada", ADMINISTRATOR).await?;
    let mut browser = Browser::of(&app, &ada).await;
    let new = app.post("/admin/email-connections").form(vec![
        ("password", "\"correct-horse-battery\""),
        ("values[name]", "Coop"),
        ("values[service]", "pigeons"),
        ("values[pigeons_loft]", "Barn"),
        ("values[pigeons_whistle]", "\"two short\""),
    ]);
    let answer = browser.send(new).await;
    assert!(answer.problems().is_empty());
    let id: Option<i64> = db::table("mailer_connections").value("id").await?;
    db::table("mailer_settings").update(db::values! { main_id: id }).await?;
    mail::to("ben@example.test")
        .send(Message::new().subject("Hello").text("It rains."))
        .await?;
    http.assert_sent(|request| {
        let sent: Value = request.json().unwrap_or_default();

        request.url().contains("pigeons.example") && sent["says"] == "It rains." && sent["from"] == "Barn"
    });

    Ok(())
}
