//! Papers are deleted one after the other. When one of them can't be, the page says what became of the others.

mod common;

use std::sync::Mutex;

use common::*;
use handbook_samples::papers::Paper;
use laravel::db::{self, Driver};
use laravel::foundation::ApplicationBuilder;
use laravel::storage;
use otwdesign_admin::capability::{AUTHOR, EDITOR};
use otwdesign_admin::{BeginAgain, NotKnown};
use spatie_permission::{HasRoles, PermissionConfig, PermissionRegistrar};

const LIST: &str = "papers";

/// How many papers are left when the next one can't be deleted, and why it can't.
type Stop = (u64, fn() -> laravel::Error);

static STOPS: Mutex<Option<Stop>> = Mutex::new(None);

/// What a person may do is asked in every change, once it holds its paper: there it comes to nothing.
fn with_stops(app: ApplicationBuilder) -> ApplicationBuilder {
    app.with_services(|app| {
        app.singleton(|app| async move {
            let config = app.config().section::<PermissionConfig>().clone();

            Ok(PermissionRegistrar::new(config)?.before(|_| async move {
                let stops = *STOPS.lock().unwrap();
                match stops {
                    Some((left, why))
                        if db::default_connection()?.in_transaction() && Paper::query().count().await? == left =>
                    {
                        Err(why())
                    }
                    _ => Ok(None),
                }
            }))
        });
    })
}

/// Papers with these names and their files, by their numbers.
async fn papers(names: &[&str]) -> laravel::Result<Vec<i64>> {
    let mut ids = Vec::new();
    for name in names {
        let path = format!("papers/{name}.pdf");
        storage::disk("public")?.put(&path, "%PDF-1.7 words").await?;
        let id = db::table("papers").insert_get_id(db::values! { name: *name, path: path }, "id");
        ids.push(id.await?);
    }

    Ok(ids)
}

/// The names of the papers that are there, and of the files that are.
async fn left() -> laravel::Result<(Vec<String>, Vec<String>)> {
    let names = db::table("papers").order_by("name").pluck("name").await?;
    let mut files = Vec::new();
    for name in ["a", "b", "c"] {
        if storage::disk("public")?.exists(&format!("papers/{name}.pdf")).await? {
            files.push(name.to_owned());
        }
    }

    Ok((names, files))
}

fn both(names: &[&str]) -> (Vec<String>, Vec<String>) {
    let names: Vec<String> = names.iter().map(|&name| name.to_owned()).collect();

    (names.clone(), names)
}

/// The status, what the page says, and whether nothing was changed.
fn told(answer: &Reply) -> (u16, String, Option<bool>) {
    let said = answer.json();

    (
        answer.status().as_u16(),
        said["message"].as_str().unwrap_or_default().to_owned(),
        said["nothing_changed"].as_bool(),
    )
}

#[laravel::test]
async fn a_deletion_that_stopped_says_what_is_gone() -> laravel::Result<()> {
    let own = own_with("handbook_samples_papers", with_stops).await?;
    own.app
        .scope(async || {
            let _disk = storage::fake("public")?;
            let eve = user_in("Eve", EDITOR).await?;
            let mut browser = Browser::of(&own.app, &eve).await;
            let ids = papers(&["a", "b", "c"]).await?;
            let stops = |stops: Option<Stop>| *STOPS.lock().unwrap() = stops;

            // At the first one the page says by itself that nothing was changed.
            stops(Some((3, || BeginAgain.into())));
            let (_, words, nothing_changed) = told(&browser.bulk(LIST, "delete", &ids).await);
            assert!(words.contains("Nothing was changed: send it again."), "{words}");
            assert_eq!(nothing_changed, Some(true));
            assert_eq!(left().await?, both(&["a", "b", "c"]));

            stops(Some((2, || BeginAgain.into())));
            let words = "Papers deleted: 1. The others are still there: send it again.";
            let answer = browser.bulk(LIST, "delete", &ids).await;
            assert_eq!(told(&answer), (409, words.to_owned(), Some(false)));
            // What the log would say of it.
            let error = answer.error().expect("an error").to_string();
            assert!(error.contains(&BeginAgain.to_string()), "{error}");
            assert_eq!(left().await?, both(&["b", "c"]));

            // As the page has it, with the one ticked that is gone.
            stops(Some((1, || laravel::Error::new(504, NotKnown))));
            let words = "Papers deleted: 1. The database did not say whether one more is gone. Look at the list before you \
                         send it again.";
            let answer = browser.bulk(LIST, "delete", &ids).await;
            assert_eq!(told(&answer), (504, words.to_owned(), Some(false)));
            assert_eq!(left().await?, both(&["c"]));

            stops(None);
            assert_eq!(browser.bulk(LIST, "delete", &ids).await.notice(), "Papers deleted: 1.");
            assert_eq!(left().await?, both(&[]));

            Ok::<_, laravel::Error>(())
        })
        .await?;

    own.drop().await
}

/// Somebody else has the second paper for longer than a change waits.
#[laravel::test]
async fn a_paper_that_somebody_holds_stays_and_so_does_what_is_ticked() -> laravel::Result<()> {
    let own = own("handbook_samples_held").await?;
    own.app
        .scope(async || {
            // It has one writer at a time: whoever holds one paper there holds all of them.
            if db::default_connection()?.driver() == Driver::Sqlite {
                return Ok(());
            }
            let _disk = storage::fake("public")?;
            let eve = user_in("Eve", EDITOR).await?;
            let mut browser = Browser::of(&own.app, &eve).await;
            let ids = papers(&["a", "b", "c"]).await?;
            let (holds, held) = tokio::sync::oneshot::channel();
            let (answered, is_answered) = tokio::sync::oneshot::channel();
            let holder = db::transaction(async |_| {
                Paper::query()
                    .filter(Paper::id.eq(ids[1]))
                    .lock_for_update()
                    .get()
                    .await?;
                let _ = holds.send(());
                let _ = is_answered.await;

                Ok(())
            });
            let (let_go, ()) = tokio::join!(holder, async {
                let _ = held.await;
                let (_, words, nothing_changed) = told(&browser.bulk(LIST, "delete", &ids).await);
                let _ = answered.send(());
                assert_eq!(words, "Papers deleted: 1. The others are still there: send it again.");
                assert_eq!(nothing_changed, Some(false));
            });
            let_go?;
            assert_eq!(left().await?, both(&["b", "c"]));

            assert_eq!(browser.bulk(LIST, "delete", &ids).await.notice(), "Papers deleted: 2.");
            assert_eq!(left().await?, both(&[]));

            Ok::<_, laravel::Error>(())
        })
        .await?;

    own.drop().await
}

/// The role goes while the deletion waits for the paper. An author still enters the admin, and may delete no paper.
#[laravel::test]
async fn whoever_lost_the_role_meanwhile_deletes_nothing() -> laravel::Result<()> {
    let own = own("handbook_samples_role").await?;
    own.app
        .scope(async || {
            let _disk = storage::fake("public")?;
            let eve = user_in("Eve", EDITOR).await?;
            let mut browser = Browser::of(&own.app, &eve).await;
            let ids = papers(&["a"]).await?;
            while_it_waits(
                "papers",
                ids[0],
                async || {
                    eve.remove_role(EDITOR).await?;

                    eve.assign_role(AUTHOR).await.map(drop)
                },
                async {
                    browser.bulk(LIST, "delete", &ids).await.assert_forbidden();
                },
            )
            .await?;
            assert_eq!(left().await?, both(&["a"]));

            Ok::<_, laravel::Error>(())
        })
        .await?;

    own.drop().await
}
