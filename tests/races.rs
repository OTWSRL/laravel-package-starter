//! Two people at the same moment, on a database where they really wait for each other.

mod common;

use common::*;
use laravel::db;
use laravel::model::update;
use otwdesign_admin::capability::{CONTRIBUTOR, EDITOR};
use spatie_permission::HasRoles;

/// A contributor changes the text of a record while an editor, who read the old one, says that the site shows it.
/// Whichever comes second must not put a text on the site that nobody who may publish has seen.
#[laravel::test]
async fn a_text_nobody_looked_at_is_never_shown() -> laravel::Result<()> {
    let own = own("site_notices_shown").await?;
    let app = &own.app;
    app.scope(async || {
        let cal = account("Cal", CONTRIBUTOR).await?;
        let id = record(&cal, "Looked at", false).await?;
        let mut browser = Browser::of(app, &cal).await;
        let form = browser.form(&form_of(id)).await;

        while_it_waits(
            "site_notices",
            id,
            async || {
                db::table("site_notices")
                    .filter(db::col("id").eq(id))
                    .update(db::values! { showing: true })
                    .await
                    .map(drop)
            },
            async {
                browser
                    .sends(&form_of(id), &form, &[("title", "Never looked at")])
                    .await
                    .assert_forbidden();
            },
        )
        .await?;
        let shown = laravel_site_notices::showing().await?;
        assert_eq!(shown[0].title, "Looked at");

        Ok::<_, laravel::Error>(())
    })
    .await?;

    own.drop().await
}

/// Somebody loses their role while their change waits for the row, a tick in the list or a form.
#[laravel::test]
async fn a_role_that_is_gone_by_then_changes_nothing() -> laravel::Result<()> {
    let own = own("site_notices_roles").await?;
    let app = &own.app;
    app.scope(async || {
        for name in ["Ticks", "Saves"] {
            let editor = account(name, EDITOR).await?;
            let id = record(&editor, name, false).await?;
            let mut browser = Browser::of(app, &editor).await;
            let form = browser.form(&form_of(id)).await;

            while_it_waits(
                "site_notices",
                id,
                async || editor.remove_role(EDITOR).await.map(drop),
                async {
                    let answer = if name == "Ticks" {
                        browser.bulk(LIST, "show", &[id]).await
                    } else {
                        browser.sends(&form_of(id), &form, &[("title", "Changed")]).await
                    };
                    answer.assert_forbidden();
                },
            )
            .await?;
        }
        let kept: Vec<(String, bool)> = stored()
            .await?
            .into_iter()
            .map(|one| (one.title, one.showing))
            .collect();
        assert_eq!(kept, [("Ticks".to_owned(), false), ("Saves".to_owned(), false)]);

        Ok::<_, laravel::Error>(())
    })
    .await?;

    own.drop().await
}

/// Somebody becomes a contributor meanwhile. They still write records, and no longer say what the site shows: neither with
/// a tick in the list, nor with a form that a program sends.
#[laravel::test]
async fn who_may_no_longer_publish_by_then_shows_nothing() -> laravel::Result<()> {
    let own = own("site_notices_lower").await?;
    let app = &own.app;
    app.scope(async || {
        for name in ["Ticks", "Saves"] {
            let editor = account(name, EDITOR).await?;
            let id = record(&editor, name, false).await?;
            let mut browser = Browser::of(app, &editor).await;
            let form = browser.form(&form_of(id)).await.by_hand();

            while_it_waits(
                "site_notices",
                id,
                async || {
                    editor.remove_role(EDITOR).await?;
                    editor.assign_role(CONTRIBUTOR).await?;

                    Ok(())
                },
                async {
                    if name == "Ticks" {
                        browser.bulk(LIST, "show", &[id]).await.assert_forbidden();
                    } else {
                        let changes = [("title", "Changed"), ("showing", "1")];
                        browser.sends(&form_of(id), &form, &changes).await.assert_redirect();
                    }
                },
            )
            .await?;
        }
        let kept: Vec<(String, bool)> = stored()
            .await?
            .into_iter()
            .map(|one| (one.title, one.showing))
            .collect();
        assert_eq!(kept, [("Ticks".to_owned(), false), ("Changed".to_owned(), false)]);

        Ok::<_, laravel::Error>(())
    })
    .await?;

    own.drop().await
}

/// Another program takes two records in the other order. Each waits for what the other holds then, the database ends
/// one of the two, and the change that was made here is made again.
#[laravel::test]
async fn a_change_the_database_ended_is_made_again() -> laravel::Result<()> {
    let own = own("site_notices_again").await?;
    let app = &own.app;
    app.scope(async || {
        let eve = account("Eve", EDITOR).await?;
        let ids = [record(&eve, "One", false).await?, record(&eve, "Two", false).await?];
        let mut browser = Browser::of(app, &eve).await;

        while_it_waits(
            "site_notices",
            ids[1],
            async || {
                // MySQL and MariaDB end the change that has written less. These make sure that it isn't this one.
                for _ in 0..10 {
                    record(&eve, "Three", false).await?;
                }
                db::table("site_notices")
                    .filter(db::col("id").eq(ids[0]))
                    .update(db::values! { updated_at: laravel::now().timestamp() })
                    .await
                    .map(drop)
            },
            async {
                browser.bulk(LIST, "show", &ids).await.assert_redirect();
            },
        )
        .await?;
        assert_eq!(browser.told(LIST).await, "2 site notices on the site now.");

        Ok::<_, laravel::Error>(())
    })
    .await?;

    own.drop().await
}

/// Two forms of one record are saved at the same moment: one is kept, and the other is told.
#[laravel::test]
async fn of_two_saves_at_once_one_is_told() -> laravel::Result<()> {
    let own = own("site_notices_saves").await?;
    let app = &own.app;
    app.scope(async || {
        let mut eve = account("Eve", EDITOR).await?;
        update!(eve { name: "Eve" }).await?;
        let id = record(&eve, "First", false).await?;
        for round in 0..10 {
            let (mut one, mut other) = (Browser::of(app, &eve).await, Browser::of(app, &eve).await);
            let (seen, also) = (one.form(&form_of(id)).await, other.form(&form_of(id)).await);
            let (ones, others) = (format!("One {round}"), format!("Other {round}"));
            let (path, again) = (form_of(id), form_of(id));
            let one_title = [("title", ones.as_str())];
            let other_title = [("title", others.as_str())];
            tokio::join!(
                async {
                    one.sends(&path, &seen, &one_title).await.assert_redirect();
                },
                async {
                    other.sends(&again, &also, &other_title).await.assert_redirect();
                }
            );
            let told = [one.told(LIST).await, other.told(LIST).await];
            let refused = told.iter().filter(|said| said.contains("nothing was saved")).count();
            assert_eq!(refused, 1, "{told:?}");
            let kept = &stored().await?[0].title;
            assert_eq!(
                *kept,
                if told[0].contains("nothing was saved") {
                    others
                } else {
                    ones
                }
            );
        }

        Ok::<_, laravel::Error>(())
    })
    .await?;

    own.drop().await
}

/// A record is written while its writer's account is being deleted, after the records there were have been found. It is
/// nobody's too, once the account is gone.
#[laravel::test]
async fn a_record_written_while_its_writer_is_deleted_is_nobodys() -> laravel::Result<()> {
    let own = own("site_notices_deleted").await?;
    let app = &own.app;
    app.scope(async || {
        let cal = account("Cal", CONTRIBUTOR).await?;
        record(&cal, "Before", false).await?;

        db::transaction(async |_| {
            cal.clone().delete().await?;
            assert_eq!(stored().await?[0].user_id, None, "before the deletion is through");
            record(&cal, "Meanwhile", false).await.map(drop)
        })
        .await?;
        let whose: Vec<(String, Option<i64>)> = stored()
            .await?
            .into_iter()
            .map(|one| (one.title, one.user_id))
            .collect();
        assert_eq!(whose, [("Before".to_owned(), None), ("Meanwhile".to_owned(), None)]);

        Ok::<_, laravel::Error>(())
    })
    .await?;

    own.drop().await
}
