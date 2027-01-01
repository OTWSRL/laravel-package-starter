//! The notes' texts, gone through and written by whoever looks for the same words in every text of a site.

mod common;

use common::*;
use handbook_samples::notes::{Note, import};
use laravel::db::{self, Driver, values};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use otwdesign_admin::Admin;
use otwdesign_admin::capability::EDITOR;
use serde_json::json;

const LIST: &str = "/admin/notes";
const OLD: &str = "http://old.example.com/a_b/";
const NEW: &str = "https://www.example.com/a_b/";

fn create() -> Application {
    with_samples().create()
}

/// Every note's text, in the order of their ids.
async fn bodies() -> laravel::Result<Vec<String>> {
    Note::query().order_by(Note::id.asc()).pluck(Note::body).await
}

/// More notes than one statement looks through, with more that hold the words than are handed over at once.
#[laravel::test(app = create)]
async fn the_words_are_replaced_in_every_note_that_holds_them_and_in_no_other(app: Application) -> laravel::Result<()> {
    let mut expected = Vec::new();
    for nth in 0..230 {
        let (is, will_be) = match nth {
            40..65 | 229 => (format!("<p>{OLD}{nth} {OLD}</p>"), format!("<p>{NEW}{nth} {NEW}</p>")),
            // What a database may take for the same.
            1 => (
                "HTTP://OLD.example.com/a_b/".to_owned(),
                "HTTP://OLD.example.com/a_b/".to_owned(),
            ),
            2 => (
                "http://old.example.com/aXb/".to_owned(),
                "http://old.example.com/aXb/".to_owned(),
            ),
            _ => ("nothing of it".to_owned(), "nothing of it".to_owned()),
        };
        import(format!("Note {nth}"), &is).await?;
        expected.push(will_be);
    }
    let before = bodies().await?;

    let looked = app.command(&format!("words:replace {OLD} {NEW}")).await;
    looked.assert_successful();
    assert_eq!(looked.output().matches("notes: The text of note ").count(), 26);
    assert_eq!(bodies().await?, before, "without --write nothing is written");

    let written = app.command(&format!("words:replace {OLD} {NEW} --write")).await;
    written.assert_successful();
    assert_eq!(written.output().matches(": written").count(), 26);
    assert_eq!(bodies().await?, expected);
    let again = app.command(&format!("words:replace {OLD} {NEW} --write")).await;
    again
        .assert_successful()
        .assert_output_contains("Nothing holds these words.");

    Ok(())
}

/// An earlier version comes back when somebody restores it, and an autosave when they go on with it.
#[laravel::test(app = create)]
async fn what_a_note_said_before_and_what_is_not_saved_are_texts_too(app: Application) -> laravel::Result<()> {
    let eve = user_in("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    let old = format!("<p>{OLD}1</p>");
    let new = [("title", OLD), ("body", old.as_str())];
    browser.saves(&format!("{LIST}/new"), &new).await.assert_redirect();
    let id = the_only("notes").await?;
    let at = format!("{LIST}/{id}/edit");
    browser
        .saves(&at, &[("title", "Two"), ("body", "<p>Now</p>")])
        .await
        .assert_redirect();
    let typed = json!({ "values": { "title": "Three", "body": format!("<p>{OLD}3</p>") } });
    browser
        .send(app.post(format!("{LIST}/{id}/autosave")).json(typed))
        .await
        .assert_ok();

    let written = app.command(&format!("words:replace {OLD} {NEW} --write")).await;
    written.assert_successful();
    for which in [
        format!("An earlier title of note {id}: written"),
        format!("An earlier text of note {id}: written"),
        format!("An unsaved text of note {id}: written"),
    ] {
        assert!(written.output().contains(&which), "{}", written.output());
    }
    let earlier: Vec<(String, String)> = db::table("note_versions").select(["title", "body"]).get().await?;
    assert_eq!(earlier, [(NEW.to_owned(), format!("<p>{NEW}1</p>"))]);
    let unsaved: Vec<String> = db::table("note_autosaves").pluck("body").await?;
    assert_eq!(unsaved, [format!("<p>{NEW}3</p>")]);

    Ok(())
}

/// Nobody edited the note: it has the same date, the same person and no version more. And who has it open is told
/// on saving.
#[laravel::test(app = create)]
async fn a_note_keeps_its_date_and_whoever_has_it_open_is_told(app: Application) -> laravel::Result<()> {
    let eve = user_in("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    let old = format!("<p>{OLD}</p>");
    browser
        .saves(&format!("{LIST}/new"), &[("title", "One"), ("body", &old)])
        .await
        .assert_redirect();
    let id = the_only("notes").await?;
    let form = browser.form(&format!("{LIST}/{id}/edit")).await;
    let was = Note::find(id).await?.expect("the note");

    app.travel(1.hours());
    app.command(&format!("words:replace {OLD} {NEW} --write"))
        .await
        .assert_successful();

    let is = Note::find(id).await?.expect("the note");
    assert_eq!((is.written_by, is.written_at), (was.written_by, was.written_at));
    assert_eq!(db::table("note_versions").count().await?, 0);
    let told = browser
        .sends(&form, &[("body", "<p>Typed meanwhile</p>")])
        .await
        .notice();
    assert!(told.contains("Somebody else saved this note"), "{told}");
    assert_eq!(bodies().await?, [format!("<p>{NEW}</p>")]);

    Ok(())
}

#[laravel::test(app = create)]
async fn a_text_that_was_saved_or_deleted_since_it_was_read_is_left_alone() -> laravel::Result<()> {
    let words = "http://old.example.com/";
    let saved = import("Saved".to_owned(), &format!("{words} once")).await?;
    let gone = import("Gone".to_owned(), &format!("{words} for a while")).await?;
    let stays = import("Stays".to_owned(), &format!("{words} always")).await?;
    let found = laravel::resolve::<Admin>()
        .await?
        .texts_holding(words)
        .next()
        .await?
        .expect("the notes");
    // The same words in other letters: some databases find no difference.
    let other = "HTTP://old.example.com/ once";
    db::table("notes")
        .filter(db::col("id").eq(saved))
        .update(values! { body: other })
        .await?;
    Note::query().filter(Note::id.eq(gone)).delete().await?;

    let mut wrote = Vec::new();
    for text in &found {
        if text.rewrite("new").await? {
            wrote.push(text.title().to_owned());
        }
    }

    assert_eq!(wrote, [format!("The text of note {stays}")]);
    assert_eq!(bodies().await?, [other, "new"]);

    Ok(())
}

/// Somebody's save is under way: the text is compared once it is through.
#[laravel::test]
async fn a_text_that_is_being_saved_is_waited_for() -> laravel::Result<()> {
    let own = own("handbook_samples_words_at_once").await?;
    let app = &own.app;
    app.scope(async || {
        let id = import("Bread".to_owned(), "an old loaf").await?;
        let found = laravel::resolve::<Admin>().await?.texts_holding("old").next().await?;
        let text = &found.expect("the note")[0];

        while_it_waits(
            "notes",
            id,
            async || {
                let saved = db::table("notes").filter(db::col("id").eq(id));
                saved.update(values! { body: "a new loaf" }).await.map(drop)
            },
            async { assert!(!text.rewrite("an older loaf").await.expect("an answer")) },
        )
        .await?;
        assert_eq!(bodies().await?, ["a new loaf"]);

        Ok::<_, laravel::Error>(())
    })
    .await?;

    own.drop().await
}

/// A title has 120 letters at the most. SQLite keeps longer ones too, and the servers refuse or would cut them.
#[laravel::test(app = create)]
async fn a_text_that_does_not_fit_stays_as_it_was_and_the_others_are_written(app: Application) -> laravel::Result<()> {
    let long = format!("{}{}", "x".repeat(110), "old");
    import(long.clone(), "one").await?;
    import("an old one".to_owned(), "two").await?;

    let written = app
        .command("words:replace old 'a word of some more letters' --write")
        .await;

    let titles: Vec<String> = Note::query().order_by(Note::id.asc()).pluck(Note::title).await?;
    assert_eq!(titles[1], "an a word of some more letters one");
    if db::default_connection()?.driver() == Driver::Sqlite {
        written.assert_successful();
    } else {
        written.assert_failed();
        assert_eq!(titles[0], long);
    }

    Ok(())
}

/// A server that stores less than it was handed, as a trigger or an old mode of MySQL has it. SQLite always keeps the whole
/// text, so nothing is asked there.
#[laravel::test]
async fn a_text_that_the_server_would_cut_stays_as_it_was() -> laravel::Result<()> {
    let own = own("handbook_samples_words").await?;
    let app = &own.app;
    app.scope(async || {
        let cuts: &[&str] = match db::default_connection()?.driver() {
            Driver::Sqlite => return Ok(()),
            Driver::Postgres => &[
                "create function cuts() returns trigger language plpgsql as \
                 $$ begin new.body = left(new.body, 5); return new; end $$",
                "create trigger cuts before update on notes for each row execute function cuts()",
            ],
            _ => &["create trigger cuts before update on notes for each row set new.body = left(new.body, 5)"],
        };
        import("Bread".to_owned(), "an old loaf").await?;
        for statement in cuts {
            db::default_connection()?.query(*statement).unprepared().await?;
        }

        let written = app.command("words:replace old new --write").await;

        written.assert_failed();
        assert!(
            written.error_output().contains("doesn't fit"),
            "{}",
            written.error_output()
        );
        assert_eq!(bodies().await?, ["an old loaf"]);

        Ok::<_, laravel::Error>(())
    })
    .await?;

    own.drop().await
}

/// With these a second run would replace its own words, or every place between two letters.
#[laravel::test(app = create)]
async fn words_that_hold_the_old_ones_are_refused(app: Application) -> laravel::Result<()> {
    import("One".to_owned(), "example.com").await?;
    for words in ["example.com www.example.com", "'' www.example.com"] {
        let refused = app.command(&format!("words:replace {words} --write")).await;
        refused.assert_failed();
        assert!(
            refused.error_output().contains("Nothing was changed."),
            "{}",
            refused.error_output()
        );
    }
    assert_eq!(bodies().await?, ["example.com"]);

    Ok(())
}
