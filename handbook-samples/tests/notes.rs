//! Formatted text, earlier versions, autosaves, View and Preview.

mod common;

use common::*;
use handbook_samples::notes::{Note, import};
use laravel::db;
use laravel::testing::prelude::*;
use otwdesign_admin::capability::{CONTRIBUTOR, EDITOR};
use otwdesign_admin::{Access, capability::UNFILTERED_HTML};
use serde_json::json;
use spatie_permission::HasRoles;

const LIST: &str = "/admin/notes";

fn create() -> Application {
    with_samples().create()
}

async fn note() -> laravel::Result<Note> {
    Ok(Note::find(the_only("notes").await?).await?.expect("the note"))
}

async fn text() -> laravel::Result<String> {
    Ok(note().await?.body)
}

/// The address of the note's form.
async fn form_of_it() -> laravel::Result<String> {
    Ok(format!("{LIST}/{}/edit", the_only("notes").await?))
}

#[laravel::test(app = create)]
async fn a_text_is_filtered_unless_its_writer_is_trusted_with_any_html(app: Application) -> laravel::Result<()> {
    let eve = user_in("Eve", EDITOR).await?;
    let cal = user_in("Cal", CONTRIBUTOR).await?;
    cal.give_permission_to("edit_notes").await?;
    assert!(Access::for_user(&eve).await?.can(UNFILTERED_HTML).await?);

    let typed = [("title", "Bread"), ("body", "<p>Rise</p><script>steal()</script>")];
    let mut by_cal = Browser::of(&app, &cal).await;
    by_cal.saves(&format!("{LIST}/new"), &typed).await.assert_redirect();
    assert_eq!(
        text().await?,
        "<p>Rise</p>steal()",
        "the tag goes, and its words stay as text"
    );
    let at = &form_of_it().await?;

    let mut by_eve = Browser::of(&app, &eve).await;
    by_eve.saves(at, &typed).await.assert_redirect();
    assert!(text().await?.contains("<script"));

    // Cal changes the title and leaves the text as it stands: it is kept to the letter.
    by_cal.saves(at, &[("title", "Rye bread")]).await.assert_redirect();
    assert!(text().await?.contains("<script"));

    // Eve takes the script out while Cal has the form open. His save doesn't bring it back.
    let form = by_cal.form(at).await;
    by_eve.saves(at, &[("body", "<p>Rise</p>")]).await.assert_redirect();
    let told = by_cal.sends(&form, &[("title", "White bread")]).await.notice();
    assert!(told.contains("Somebody else saved this note"), "{told}");
    assert_eq!(text().await?, "<p>Rise</p>");

    Ok(())
}

#[laravel::test(app = create)]
async fn a_change_keeps_what_the_note_said_before(app: Application) -> laravel::Result<()> {
    let eve = user_in("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    let new = [("title", "One"), ("body", "<p>First</p>")];
    browser.saves(&format!("{LIST}/new"), &new).await.assert_redirect();
    let id = the_only("notes").await?;
    let at = format!("{LIST}/{id}/edit");
    browser.saves(&at, &[("title", "Two")]).await.assert_redirect();
    // A tick box is no word of the note, and makes no version.
    browser.saves(&at, &[("public", "1")]).await.assert_redirect();

    let form = browser.page(&at).await["props"].to_string();
    assert!(form.contains("\"revisions\":1"), "{form}");
    let screen = browser.page(&format!("{LIST}/{id}/revisions")).await["props"].to_string();
    assert!(!screen.contains("First"), "the words are asked for one at a time");

    Ok(())
}

/// The table holds a moment, and the screen says when that was on the site.
#[laravel::test]
async fn a_version_has_the_time_of_the_site() -> laravel::Result<()> {
    for (zone, written) in [("UTC", "31 Dec 2026 @ 23:30"), ("Europe/Rome", "1 Jan 2027 @ 00:30")] {
        let app = with_samples().with_env("ADMIN_TIMEZONE", zone).create();
        app.scope(async || {
            app.travel_to("2026-12-31T23:30:00Z".parse::<laravel::time::Timestamp>().unwrap());
            let eve = user_in("Eve", EDITOR).await?;
            let mut browser = Browser::of(&app, &eve).await;
            let new = [("title", "One"), ("body", "<p>First</p>")];
            browser.saves(&format!("{LIST}/new"), &new).await.assert_redirect();
            let id = the_only("notes").await?;
            browser
                .saves(&format!("{LIST}/{id}/edit"), &[("title", "Two")])
                .await
                .assert_redirect();

            let screen = browser.page(&format!("{LIST}/{id}/revisions")).await["props"].to_string();
            assert!(screen.contains(written), "{zone}: {screen}");

            Ok::<_, laravel::Error>(())
        })
        .await?;
    }

    Ok(())
}

#[laravel::test(app = create)]
async fn a_note_is_previewed_and_visitors_find_it_once_it_is_public(app: Application) -> laravel::Result<()> {
    let eve = user_in("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    let new = [("title", "A <b> title"), ("body", "<p>First</p>")];
    browser.saves(&format!("{LIST}/new"), &new).await.assert_redirect();

    let id = the_only("notes").await?;
    let (on_the_site, in_the_admin) = (format!("/notes/{id}"), format!("{LIST}/{id}/preview"));

    app.get(on_the_site.as_str()).await.assert_not_found();
    app.get(in_the_admin.as_str()).await.assert_redirect();
    let preview = browser.get(&in_the_admin).await;
    preview.assert_ok();
    let preview = preview.text();
    assert!(
        preview.contains("<h1>A &lt;b&gt; title</h1>") && preview.contains("<p>First</p>"),
        "{preview}"
    );

    let form = form_of_it().await?;
    browser.saves(&form, &[("public", "1")]).await.assert_redirect();
    assert_eq!(app.get(on_the_site.as_str()).await.text(), preview);

    Ok(())
}

/// What somebody typed and didn't save is kept beside the note, and nobody has it any more once their account is gone.
#[laravel::test(app = create)]
async fn what_was_typed_and_not_saved_goes_with_the_account(app: Application) -> laravel::Result<()> {
    let eve = user_in("Eve", EDITOR).await?;
    let ben = user_in("Ben", EDITOR).await?;
    let mut by_eve = Browser::of(&app, &eve).await;
    let mut by_ben = Browser::of(&app, &ben).await;
    let new = [("title", "Bread"), ("body", "<p>Rise</p>")];
    by_eve.saves(&format!("{LIST}/new"), &new).await.assert_redirect();

    let autosave = format!("{LIST}/{}/autosave", the_only("notes").await?);
    let typed = json!({ "values": { "title": "Rye bread", "body": "<p>Rise</p>" } });
    for browser in [&mut by_eve, &mut by_ben] {
        let kept = browser.send(app.post(&autosave).json(typed.clone())).await;
        kept.assert_ok();
    }
    assert_eq!(note().await?.title, "Bread");
    let whose = async || -> laravel::Result<Vec<i64>> {
        db::table("note_autosaves").order_by("user_id").pluck("user_id").await
    };
    assert_eq!(whose().await?, [eve.id, ben.id]);

    eve.delete().await?;
    assert_eq!(whose().await?, [ben.id]);

    Ok(())
}

/// The account is being deleted while an autosave of theirs arrives. It waits, and then finds nobody to keep it for.
#[laravel::test]
async fn nothing_is_kept_for_somebody_who_is_being_deleted() -> laravel::Result<()> {
    let own = own("handbook_samples_deleted").await?;
    let app = &own.app;
    app.scope(async || {
        let eve = user_in("Eve", EDITOR).await?;
        let mut browser = Browser::of(app, &eve).await;
        let new = [("title", "Bread"), ("body", "<p>Rise</p>")];
        browser.saves(&format!("{LIST}/new"), &new).await.assert_redirect();

        let autosave = format!("{LIST}/{}/autosave", the_only("notes").await?);

        while_it_waits("users", eve.id, async || eve.delete().await.map(drop), async {
            let typed = json!({ "values": { "title": "Rye bread", "body": "<p>Rise</p>" } });
            let answer = browser.send(own.app.post(&autosave).json(typed)).await;
            answer.assert_forbidden();
        })
        .await?;
        assert_eq!(db::table("note_autosaves").count().await?, 0);

        Ok::<_, laravel::Error>(())
    })
    .await?;

    own.drop().await
}

#[laravel::test(app = create)]
async fn what_another_program_wrote_is_filtered() -> laravel::Result<()> {
    import("Old".to_owned(), "<p onclick=\"steal()\">Come <b>in</b></p>").await?;
    assert_eq!(text().await?, "<p>Come <b>in</b></p>");

    Ok(())
}

/// The same, when his save is at the note already and waits for hers.
#[laravel::test]
async fn a_script_that_was_taken_out_meanwhile_stays_out() -> laravel::Result<()> {
    let own = own("handbook_samples_notes").await?;
    let app = &own.app;
    app.scope(async || {
        let eve = user_in("Eve", EDITOR).await?;
        let cal = user_in("Cal", CONTRIBUTOR).await?;
        cal.give_permission_to("edit_notes").await?;
        let new = [("title", "Bread"), ("body", "<p>Rise</p><script>steal()</script>")];
        let mut by_eve = Browser::of(app, &eve).await;
        by_eve.saves(&format!("{LIST}/new"), &new).await.assert_redirect();
        let mut by_cal = Browser::of(app, &cal).await;
        let id = the_only("notes").await?;
        let at = format!("{LIST}/{id}/edit");
        let form = by_cal.form(&at).await;

        while_it_waits(
            "notes",
            id,
            async || {
                db::table("notes")
                    .filter(db::col("id").eq(id))
                    .update(db::values! { body: "<p>Rise</p>" })
                    .await
                    .map(drop)
            },
            async {
                by_cal.sends(&form, &[("title", "White bread")]).await.assert_redirect();
            },
        )
        .await?;
        let note = note().await?;
        assert_eq!((note.title.as_str(), note.body.as_str()), ("Bread", "<p>Rise</p>"));

        Ok::<_, laravel::Error>(())
    })
    .await?;

    own.drop().await
}
