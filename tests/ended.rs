//! The database ends a change, for another one or since it ran out of time, and says so with an error of its own: on the
//! three servers, by a change's own statement.

mod common;

use std::sync::Mutex;

use common::*;
use laravel::db::{self, AssertSqlSafe, Driver};
use otwdesign_admin::capability::EDITOR;
use spatie_permission::{PermissionConfig, PermissionRegistrar};

/// How many of the next changes the server ends, with which of its numbers, and whether that comes from a library which
/// sent the statement and has an error of its own.
static ENDS: Mutex<(u32, &str, bool)> = Mutex::new((0, "", false));

/// An error of a library's with the database's inside.
#[derive(Debug)]
struct OfALibrary(Box<dyn std::error::Error + Send + Sync>);

impl std::fmt::Display for OfALibrary {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the library's own words")
    }
}

impl std::error::Error for OfALibrary {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&*self.0)
    }
}

/// Has the server end the change under way, where one more is to be ended.
async fn ends() -> laravel::Result<()> {
    let database = db::default_connection()?;
    if !database.in_transaction() {
        return Ok(());
    }
    let (number, by_a_library) = {
        let mut ends = ENDS.lock().unwrap();
        if ends.0 == 0 {
            return Ok(());
        }
        ends.0 -= 1;

        (ends.1, ends.2)
    };
    let words = if database.driver() == Driver::Postgres {
        format!("do $$ begin raise exception using errcode = '{number}'; end $$")
    } else {
        format!("signal sqlstate 'HY000' set mysql_errno = {number}")
    };
    let ended = database.query(AssertSqlSafe(words)).unprepared().await;

    match ended {
        Err(error) if by_a_library => Err(OfALibrary(error.into()).into()),
        ended => ended.map(drop),
    }
}

/// What a person may do is asked in every change, once it holds its rows: there the server's word comes.
fn with_ends(app: laravel::foundation::ApplicationBuilder) -> laravel::foundation::ApplicationBuilder {
    app.with_services(|app| {
        app.singleton(|app| async move {
            let config = app.config().section::<PermissionConfig>().clone();

            Ok(PermissionRegistrar::new(config)?.before(|_| async move { ends().await.map(|()| None) }))
        });
    })
}

#[laravel::test]
async fn a_change_is_made_again_whoever_hands_on_the_databases_word() -> laravel::Result<()> {
    let own = own_with("site_notices_ended", with_ends).await?;
    let app = &own.app;
    app.scope(async || {
        let numbers = match db::default_connection()?.driver() {
            Driver::Postgres => ["40P01", "40001", "55P03", "57014"],
            Driver::MySql => ["1213", "1020", "1205", "3024"],
            Driver::MariaDb => ["1213", "1020", "1205", "1969"],
            // It has no words for it that a statement could ask for.
            Driver::Sqlite => return Ok(()),
        };
        let eve = user_in("Eve", EDITOR).await?;
        let id = record(&eve, "First", false).await?;
        let mut browser = Browser::of(app, &eve).await;
        for number in &numbers[..2] {
            for by_a_library in [false, true] {
                let title = format!("Kept after {number}, {by_a_library}");
                let form = browser.form(&form_of(id)).await;
                *ENDS.lock().unwrap() = (1, number, by_a_library);
                let saved = browser.sends(&form, &[("title", &title)]).await;
                saved.assert_redirect();
                assert_eq!(stored().await?[0].title, title);
            }
        }
        let kept = stored().await?;
        // Each time it is begun, or once it has waited for as long as the server allows.
        for number in numbers {
            let path = form_of(id);
            let form = browser.form(&path).await;
            *ENDS.lock().unwrap() = (99, number, false);
            let saved = browser.sends(&form, &[("title", "Never kept")]).await;
            assert_eq!(saved.problem(""), said(number), "{number}");
            let shown = browser.bulk(LIST, "show", &[id]).await;
            let left = std::mem::take(&mut ENDS.lock().unwrap().0);
            assert_eq!(shown.notice(), said(number), "{number}");
            assert!(left > 85, "{number}: it was begun {} times", 99 - left);
            assert_eq!(stored().await?, kept, "{number}");
        }

        Ok::<_, laravel::Error>(())
    })
    .await?;

    own.drop().await
}

fn said(number: &str) -> &'static str {
    match number {
        "57014" | "3024" | "1969" => "This took too long and was given up. Nothing was changed: send it again.",
        _ => "Another change was in the way. Nothing was changed: send it again.",
    }
}
