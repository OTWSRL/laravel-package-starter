//! A box and a column on the posts of another package.

mod common;

use common::*;
use laravel::db;
use laravel::testing::prelude::*;
use otwdesign_admin::capability::{ADMINISTRATOR, CONTRIBUTOR, EDITOR};
use otwdesign_content::{Kind, published};
use serde_json::{Value, json};

const LIST: &str = "/admin/posts";
/// The box is one value of the form: `box-` and the extension's name, and its fields as JSON.
const BOX: &str = "box-listings";
const LONG_ENOUGH: &str = "How to brew a pot of tea that doesn't taste of the kettle.";

fn create() -> Application {
    with_samples()
        .with_providers(|providers| {
            providers.add(otwdesign_content::service_provider::<Account>());
        })
        .create()
}

fn typed(title: &str, description: &str) -> String {
    json!({ "title": title, "description": description }).to_string()
}

/// What stands in the column of the only post.
async fn cell(browser: &mut Browser<'_>) -> Value {
    browser.page(LIST).await["props"]["rows"][0].clone()
}

#[laravel::test(app = create)]
async fn a_listing_is_typed_on_the_form_of_a_post_and_read_on_its_page(app: Application) -> laravel::Result<()> {
    let ada = account("Ada", ADMINISTRATOR).await?;
    let mut browser = Browser::of(&app, &ada).await;
    let listing = typed("Tea & <cake>", LONG_ENOUGH);
    let post = [
        ("status", "publish"),
        ("title", "Tea"),
        ("body", "<p>Come in</p>"),
        (BOX, listing.as_str()),
    ];
    let saved = browser.saves(&format!("{LIST}/new"), &post).await;
    assert_eq!(refused(saved), "");

    let row = cell(&mut browser).await.to_string();
    assert!(row.contains("Tea & <cake>"), "{row}");
    let posts = published(Kind::Post).limit(1).get().await?;
    let slug = posts[0].public_slug.clone().expect("the address of the post");
    let page = app.get(format!("/read/{slug}")).await.text();
    assert!(page.contains("<title>Tea &amp; &lt;cake&gt;</title>"), "{page}");
    assert!(page.contains("name=\"description\" content=\"How to brew"), "{page}");

    // Emptied, it leaves nothing behind, and the post's own title stands there again.
    let form = format!("{LIST}/{}/edit", the_only("content_entries").await?);
    let saved = browser.saves(&form, &[(BOX, &typed("", ""))]).await;
    assert_eq!(refused(saved), "");
    assert_eq!(db::table("search_listings").count().await?, 0);
    let page = app.get(format!("/read/{slug}")).await.text();
    assert!(
        page.contains("<title>Tea</title>") && !page.contains("name=\"description\""),
        "{page}"
    );

    Ok(())
}

#[laravel::test(app = create)]
async fn a_refused_box_saves_neither_itself_nor_the_post(app: Application) -> laravel::Result<()> {
    let eve = account("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    let new = format!("{LIST}/new");
    let short = typed("Tea", "Too short.");
    let saved = browser.saves(&new, &[("title", "Tea"), (BOX, short.as_str())]).await;
    assert!(refused(saved).contains("Write 50 characters or more"));
    assert_eq!(db::table("content_entries").count().await?, 0);

    // Somebody without the capability has no box, and what they send for it is refused.
    let cal = account("Cal", CONTRIBUTOR).await?;
    let mut by_cal = Browser::of(&app, &cal).await;
    let form = by_cal.page(&new).await["props"].to_string();
    assert!(!form.contains("Search engine listing"), "{form}");
    let sent = typed("Tea", LONG_ENOUGH);
    by_cal.saves(&new, &[("title", "Tea"), (BOX, sent.as_str())]).await;
    assert_eq!(db::table("search_listings").count().await?, 0);

    Ok(())
}

#[laravel::test(app = create)]
async fn a_listing_goes_with_its_post_and_not_before(app: Application) -> laravel::Result<()> {
    let eve = account("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    let listing = typed("Tea", LONG_ENOUGH);
    let post = [("title", "Tea"), (BOX, listing.as_str())];
    assert_eq!(refused(browser.saves(&format!("{LIST}/new"), &post).await), "");
    let id = the_only("content_entries").await?;

    browser.bulk(LIST, "trash", &[id]).await.assert_redirect();
    assert_eq!(db::table("search_listings").count().await?, 1);
    browser.bulk(LIST, "delete", &[id]).await.assert_redirect();
    assert_eq!(db::table("content_entries").count().await?, 0);
    assert_eq!(db::table("search_listings").count().await?, 0);

    Ok(())
}

/// The box costs the form one statement and the list one, however many posts there are.
#[laravel::test(app = create)]
async fn a_list_asks_for_the_whole_page_at_once(app: Application) -> laravel::Result<()> {
    let eve = account("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    let listing = typed("Tea", LONG_ENOUGH);
    for _ in 0..3 {
        let post = [("title", "Tea"), (BOX, listing.as_str())];
        assert_eq!(refused(browser.saves(&format!("{LIST}/new"), &post).await), "");
    }
    let queries = Queries::listen();
    browser.page(LIST).await;
    let asked = queries.take();
    let ours: Vec<_> = asked.iter().filter(|sql| sql.contains("search_listings")).collect();
    assert_eq!(ours.len(), 1, "{ours:#?}");

    Ok(())
}
