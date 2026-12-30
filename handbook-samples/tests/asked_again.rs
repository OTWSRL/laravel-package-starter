//! Somebody loses their role while a change of theirs waits. Each sample whose change waits asks again who they are, and
//! changes nothing.

mod common;

use common::*;
use laravel::db;
use laravel::time::ToSpan;
use otwdesign_admin::capability::{AUTHOR, CONTRIBUTOR, EDITOR};
use spatie_permission::HasRoles;

/// Makes the account an author. An author enters the admin, and may change nothing of these samples.
async fn made_an_author(account: &Account) -> laravel::Result<()> {
    account.remove_role(EDITOR).await?;
    account.assign_role(AUTHOR).await?;

    Ok(())
}

/// A record of each list, written past the list.
async fn record(table: &str) -> laravel::Result<i64> {
    let values = match table {
        "books" => db::values! { title: "As it was", author: "Ada", format: "paper" },
        "notes" => db::values! { title: "As it was", body: "<p>Rise</p>", public: false },
        _ => db::values! { name: "As it was" },
    };

    db::table(table).insert_get_id(values, "id").await
}

/// The names of what is in `table`.
async fn names(table: &str) -> laravel::Result<Vec<String>> {
    let name = if table == "shelves" { "name" } else { "title" };

    db::table(table).order_by("id").pluck(name).await
}

#[laravel::test]
async fn a_change_that_waited_for_a_record_asks_again() -> laravel::Result<()> {
    let own = own("handbook_samples_row").await?;
    let app = &own.app;
    app.scope(async || {
        for (table, does) in [
            ("books", "save"),
            ("books", "delete"),
            ("notes", "save"),
            ("shelves", "delete"),
        ] {
            db::table(table).delete().await?;
            let editor = account(&format!("{does}-{table}"), EDITOR).await?;
            let id = record(table).await?;
            let mut browser = Browser::of(app, &editor).await;
            let list = format!("/admin/{table}");
            let at = format!("{list}/{id}/edit");
            let form = browser.form(&at).await;

            while_it_waits(table, id, async || made_an_author(&editor).await, async {
                let answer = if does == "delete" {
                    browser.bulk(&list, "delete", &[id]).await
                } else {
                    browser.sends(&at, &form, &[("title", "Changed")]).await
                };
                assert_eq!(answer.status(), 403, "{does} {table}");
            })
            .await?;
            assert_eq!(names(table).await?, ["As it was"], "{does} {table}");
        }

        Ok::<_, laravel::Error>(())
    })
    .await?;

    own.drop().await
}

/// Three changes of one person are made at a time. While three wait for a note, a new record waits for its turn.
#[laravel::test]
async fn a_change_that_waited_for_its_turn_asks_again() -> laravel::Result<()> {
    let own = own("handbook_samples_turn").await?;
    let app = &own.app;
    app.scope(async || {
        let note = record("notes").await?;
        let at = &format!("/admin/notes/{note}/edit");
        for (table, typed) in [
            ("books", [("title", "New"), ("author", "Ada")]),
            ("notes", [("title", "New"), ("body", "<p>Rise</p>")]),
        ] {
            let editor = account(table, EDITOR).await?;
            let mut saves = Vec::new();
            for _ in 0..3 {
                let mut browser = Browser::of(app, &editor).await;
                let form = browser.form(at).await;
                saves.push(async move {
                    browser
                        .sends(at, &form, &[("title", "Changed")])
                        .await
                        .assert_forbidden();
                });
            }
            let mut browser = Browser::of(app, &editor).await;
            let new = &format!("/admin/{table}/new");
            let form = browser.form(new).await;

            while_it_waits("notes", note, async || made_an_author(&editor).await, async {
                let (one, two, three) = (saves.remove(0), saves.remove(0), saves.remove(0));
                tokio::join!(one, two, three, async {
                    laravel::task::sleep(200.milliseconds()).await;
                    let answer = browser.sends(new, &form, &typed).await;
                    assert_eq!(answer.status(), 403, "{table}");
                });
            })
            .await?;
            let left = if table == "notes" { vec!["As it was"] } else { vec![] };
            assert_eq!(names(table).await?, left, "{table}");
        }

        Ok::<_, laravel::Error>(())
    })
    .await?;

    own.drop().await
}

/// Editors may write any HTML. Whoever is no editor any more, and may still write notes, doesn't store what no filter has
/// looked at: neither with a save that waited for the note, nor beside it.
#[laravel::test]
async fn a_text_that_waited_is_not_stored_by_a_right_that_is_gone() -> laravel::Result<()> {
    let own = own("handbook_samples_html").await?;
    let app = &own.app;
    app.scope(async || {
        let cal = account("Cal", CONTRIBUTOR).await?;
        cal.give_permission_to("edit_notes").await?;
        cal.assign_role(EDITOR).await?;
        let id = record("notes").await?;
        let at = format!("/admin/notes/{id}/edit");
        let mut browser = Browser::of(app, &cal).await;
        let form = browser.form(&at).await;

        while_it_waits("notes", id, async || cal.remove_role(EDITOR).await.map(drop), async {
            let script = [("body", "<p>Rise</p><script>steal()</script>")];
            browser.sends(&at, &form, &script).await.assert_forbidden();
        })
        .await?;
        let text: Vec<String> = db::table("notes").pluck("body").await?;
        assert_eq!(text, ["<p>Rise</p>"]);

        Ok::<_, laravel::Error>(())
    })
    .await?;

    own.drop().await
}
