//! A box and a column on the posts of another package.

mod common;

use common::*;
use laravel::db;
use laravel::testing::prelude::*;
use otwdesign_admin::capability::{ADMINISTRATOR, CONTRIBUTOR, EDITOR};
use otwdesign_content::{Kind, published};
use serde_json::Value;

const LIST: &str = "/admin/posts";
/// The fields of the box, by the names they have in the whole form: `box-`, the extension's id, and the field's own key.
const TITLE: &str = "box-listings-title";
const DESCRIPTION: &str = "box-listings-description";
const LONG_ENOUGH: &str = "How to brew a pot of tea that doesn't taste of the kettle.";

fn create() -> Application {
    with_samples()
        .with_providers(|providers| {
            providers.add(otwdesign_content::service_provider::<User>());
        })
        .create()
}

/// What stands in the column of the only post.
async fn cell(browser: &mut Browser<'_>) -> Value {
    browser.page(LIST).await["props"]["rows"][0].clone()
}

#[laravel::test(app = create)]
async fn a_listing_is_typed_on_the_form_of_a_post_and_read_on_its_page(app: Application) -> laravel::Result<()> {
    let ada = user_in("Ada", ADMINISTRATOR).await?;
    let mut browser = Browser::of(&app, &ada).await;
    let post = [
        ("status", "publish"),
        ("title", "Tea"),
        ("body", "<p>Come in</p>"),
        (TITLE, "Tea & <cake>"),
        (DESCRIPTION, LONG_ENOUGH),
    ];
    let saved = browser.saves(&format!("{LIST}/new"), &post).await;
    assert!(saved.problems().is_empty());

    let row = cell(&mut browser).await.to_string();
    assert!(row.contains("Tea & <cake>"), "{row}");
    let posts = published(Kind::Post).limit(1).get().await?;
    let slug = posts[0].public_slug.clone().expect("the address of the post");
    let page = app.get(format!("/read/{slug}")).await.text();
    assert!(page.contains("<title>Tea &amp; &lt;cake&gt;</title>"), "{page}");
    assert!(page.contains("name=\"description\" content=\"How to brew"), "{page}");

    // Emptied, it leaves nothing behind, and the post's own title stands there again.
    let form = format!("{LIST}/{}/edit", the_only("content_entries").await?);
    let saved = browser.saves(&form, &[(TITLE, ""), (DESCRIPTION, "")]).await;
    assert!(saved.problems().is_empty());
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
    let eve = user_in("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    let new = format!("{LIST}/new");
    let saved = browser
        .saves(&new, &[("title", "Tea"), (DESCRIPTION, "Too short.")])
        .await;
    let said = saved.problem(DESCRIPTION);
    assert!(said.contains("Write 50 characters or more"), "{said}");
    assert_eq!(db::table("content_entries").count().await?, 0);

    // Somebody without the capability has no box, and what they send for it is refused.
    let cal = user_in("Cal", CONTRIBUTOR).await?;
    let mut by_cal = Browser::of(&app, &cal).await;
    let form = by_cal.page(&new).await["props"].to_string();
    assert!(!form.contains("Search engine listing"), "{form}");
    by_cal
        .saves(&new, &[("title", "Tea"), (DESCRIPTION, LONG_ENOUGH)])
        .await
        .assert_forbidden();
    assert_eq!(db::table("search_listings").count().await?, 0);

    Ok(())
}

#[laravel::test(app = create)]
async fn a_listing_goes_with_its_post_and_not_before(app: Application) -> laravel::Result<()> {
    let eve = user_in("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    let post = [("title", "Tea"), (DESCRIPTION, LONG_ENOUGH)];
    let saved = browser.saves(&format!("{LIST}/new"), &post).await;
    assert!(saved.problems().is_empty());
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
    let eve = user_in("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    for _ in 0..3 {
        let post = [("title", "Tea"), (DESCRIPTION, LONG_ENOUGH)];
        let saved = browser.saves(&format!("{LIST}/new"), &post).await;
        assert!(saved.problems().is_empty());
    }
    let queries = Queries::listen();
    browser.page(LIST).await;
    let asked = queries.take();
    let ours: Vec<_> = asked.iter().filter(|sql| sql.contains("search_listings")).collect();
    assert_eq!(ours.len(), 1, "{ours:#?}");

    Ok(())
}
