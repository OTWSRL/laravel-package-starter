//! A list that takes files, and a form that keeps one of the library.

mod common;

use common::*;
use handbook_samples::covers::Album;
use handbook_samples::papers::Paper;
use laravel::http::client::Attachment;
use laravel::storage;
use laravel::testing::TestRequest;
use laravel::testing::prelude::*;
use otwdesign_admin::RegistersAdmin;
use otwdesign_admin::capability::{CONTRIBUTOR, EDITOR};
use spatie_permission::HasRoles;

fn create() -> Application {
    with_samples()
        .with_services(|app| {
            app.admin().library("papers");
        })
        .create()
}

fn upload(app: &Application, bytes: &[u8], name: &str) -> TestRequest {
    app.post("/admin/papers/upload")
        .header("sec-fetch-site", "same-origin")
        .header("accept", "application/json")
        .attach("file", Attachment::from_data(bytes.to_vec(), name.to_owned()))
}

#[laravel::test(app = create)]
async fn a_paper_is_judged_by_what_it_holds(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("public")?;
    let eve = account("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;

    let refused = browser.send(upload(&app, b"<script>", "notes.pdf")).await;
    refused.assert_unprocessable();
    assert!(refused.text().contains("This is no PDF."), "{}", refused.text());
    assert_eq!(Paper::query().count().await?, 0);

    browser
        .send(upload(&app, b"%PDF-1.7 words", "../../notes.pdf"))
        .await
        .assert_created();
    let paper = Paper::query().first().await?.expect("a paper");
    assert!(paper.path.starts_with("papers/"), "{}", paper.path);
    disk.assert_exists(&paper.path).await;

    let list = browser.page("/admin/papers").await;
    assert_eq!(list["props"]["rows"][0]["file"]["mime"], "application/pdf");

    Ok(())
}

#[laravel::test(app = create)]
async fn a_cover_is_a_picture_of_the_library(app: Application) -> laravel::Result<()> {
    let _disk = storage::fake("public")?;
    let eve = account("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    browser
        .send(upload(&app, b"%PDF-1.7 words", "notes.pdf"))
        .await
        .assert_created();

    let paper = the_only("papers").await?.to_string();
    let new = "/admin/albums/new";
    for cover in [paper.as_str(), "999999", "nonsense"] {
        let answer = browser.saves(new, &[("name", "Summer"), ("cover", cover)]).await;
        assert!(refused(answer).contains("cover"), "{cover}: {}", refused(answer));
    }
    browser.saves(new, &[("name", "Summer")]).await.assert_redirect();
    let album = Album::find(the_only("albums").await?).await?.expect("the album");
    assert_eq!(album.cover_id, None);

    Ok(())
}

#[laravel::test(app = create)]
async fn somebody_without_the_library_leaves_the_cover_as_it_is(app: Application) -> laravel::Result<()> {
    let cal = account("Cal", CONTRIBUTOR).await?;
    cal.give_permission_to("edit_albums").await?;
    laravel::db::table("albums")
        .insert(laravel::db::values! { name: "Summer", cover_id: 7 })
        .await?;
    let mut browser = Browser::of(&app, &cal).await;
    let id = the_only("albums").await?;
    let form = &format!("/admin/albums/{id}/edit");
    let fields = browser.page(form).await["props"]["fields"].to_string();
    assert!(!fields.contains("cover"), "{fields}");
    browser
        .saves(form, &[("name", "Autumn"), ("cover", "9")])
        .await
        .assert_redirect();
    let album = Album::find(id).await?.expect("the album");
    assert_eq!((album.name.as_str(), album.cover_id), ("Autumn", Some(7)));

    Ok(())
}
