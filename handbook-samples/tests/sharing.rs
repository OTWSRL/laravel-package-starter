//! A picture of the library in a box on the posts of another package.

mod common;

use common::*;
use laravel::http::client::Attachment;
use laravel::testing::prelude::*;
use laravel::{db, storage};
use otwdesign_admin::capability::{CONTRIBUTOR, EDITOR};
use otwdesign_content::{Kind, published};
use serde_json::json;

const NEW: &str = "/admin/posts/new";
const BOX: &str = "box-sharing";
/// A picture of one dot.
const DOT: &[u8] = b"\x89\x50\x4e\x47\x0d\x0a\x1a\x0a\x00\x00\x00\x0d\x49\x48\x44\x52\x00\x00\x00\x01\x00\x00\x00\x01\x08\x02\x00\x00\x00\x90\x77\x53\xde\x00\x00\x00\x0c\x49\x44\x41\x54\x78\x9c\x63\x50\x70\x68\x00\x00\x01\x64\x00\xe1\xc7\x13\xc9\xf6\x00\x00\x00\x00\x49\x45\x4e\x44\xae\x42\x60\x82";

fn create() -> Application {
    with_samples()
        .with_providers(|providers| {
            providers.add(otwdesign_content::service_provider::<User>());
            providers.add(otwdesign_media::service_provider::<User>());
        })
        .create()
}

fn chosen(picture: &str) -> String {
    json!({ "picture": picture }).to_string()
}

/// The number of a file that is now in the library.
async fn uploaded(app: &Application, browser: &mut Browser<'_>, name: &str, bytes: &[u8]) -> String {
    let file = Attachment::from_data(bytes.to_vec(), name.to_owned());
    let taken = browser.send(app.post("/admin/media/upload").attach("file", file)).await;
    taken.assert_created();

    taken.json()["row"]["id"].as_str().expect("a number").to_owned()
}

#[laravel::test(app = create)]
async fn a_picture_is_chosen_on_the_form_of_a_post_and_stands_on_its_page(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("public")?;
    let eve = user_in("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    let dot = uploaded(&app, &mut browser, "dot.png", DOT).await;
    let paper = uploaded(&app, &mut browser, "paper.pdf", b"%PDF-1.7 words").await;
    let post = |picture: &str| {
        vec![
            ("status", "publish".to_owned()),
            ("title", "Tea".to_owned()),
            (BOX, chosen(picture)),
        ]
    };

    // The admin says no to a file that is no picture, and to one that isn't there. Then the post isn't saved either.
    for wrong in [paper.as_str(), "999999"] {
        let wrong = post(wrong);
        let wrong: Vec<(&str, &str)> = wrong.iter().map(|(key, value)| (*key, value.as_str())).collect();
        let refused = browser.saves(NEW, &wrong).await.problem("box-sharing-picture");
        assert_eq!(refused, "Choose a picture for Picture for sharing from the library.");
    }
    assert_eq!(db::table("content_entries").count().await?, 0);

    let right = post(&dot);
    let right: Vec<(&str, &str)> = right.iter().map(|(key, value)| (*key, value.as_str())).collect();
    assert!(browser.saves(NEW, &right).await.problems().is_empty());
    let id = the_only("content_entries").await?;
    let form = format!("/admin/posts/{id}/edit");
    let drawn = browser.page(&form).await["props"]["fields"].to_string();
    assert!(drawn.contains("dot.png"), "{drawn}");
    let slug = published(Kind::Post).limit(1).get().await?[0].public_slug.clone();
    let shared = format!("/shared/{}", slug.expect("the address of the post"));
    let page = app.get(&shared).await.text();
    assert!(page.contains("og:image") && page.contains("dot.png"), "{page}");

    // Taken off, it leaves nothing behind.
    let saved = browser.saves(&form, &[(BOX, &chosen(""))]).await;
    assert!(saved.problems().is_empty());
    assert_eq!(db::table("shared_pictures").count().await?, 0);
    app.get(&shared).await.assert_ok().assert_dont_see_html("og:image");

    Ok(())
}

#[laravel::test(app = create)]
async fn somebody_without_the_library_has_no_such_box_and_the_picture_stays(app: Application) -> laravel::Result<()> {
    let cal = user_in("Cal", CONTRIBUTOR).await?;
    let mut browser = Browser::of(&app, &cal).await;
    assert!(browser.saves(NEW, &[("title", "Tea")]).await.problems().is_empty());
    let id = the_only("content_entries").await?;
    db::table("shared_pictures")
        .insert(db::values! { post_id: id, picture_id: 7 })
        .await?;

    let form = format!("/admin/posts/{id}/edit");
    let drawn = browser.page(&form).await["props"].to_string();
    assert!(!drawn.contains("Picture for sharing"), "{drawn}");
    assert!(
        browser
            .saves(&form, &[("title", "Tea and cake")])
            .await
            .problems()
            .is_empty()
    );
    browser.saves(&form, &[(BOX, &chosen("9"))]).await;
    let kept: Vec<i64> = db::table("shared_pictures").pluck("picture_id").await?;
    assert_eq!(kept, [7]);

    Ok(())
}

#[laravel::test(app = create)]
async fn a_picture_goes_with_its_post_and_not_before(app: Application) -> laravel::Result<()> {
    let eve = user_in("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    assert!(browser.saves(NEW, &[("title", "Tea")]).await.problems().is_empty());
    let id = the_only("content_entries").await?;
    // The post beside it keeps its own.
    for post in [id, id + 1] {
        db::table("shared_pictures")
            .insert(db::values! { post_id: post, picture_id: 7 })
            .await?;
    }

    browser.bulk("/admin/posts", "trash", &[id]).await.assert_redirect();
    assert_eq!(db::table("shared_pictures").count().await?, 2);
    browser.bulk("/admin/posts", "delete", &[id]).await.assert_redirect();
    let left: Vec<i64> = db::table("shared_pictures").pluck("post_id").await?;
    assert_eq!(left, [id + 1]);

    Ok(())
}
