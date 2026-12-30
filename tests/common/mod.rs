//! What the tests share: an application with the admin and this package in it, and what is stored. The people and the browser
//! are the admin's own tools for tests, `otwdesign_admin::testing`.
//!
//! Each test file is a program of its own and uses a part of this.
#![allow(dead_code)]

pub mod own;

use laravel::db;
use laravel::foundation::ApplicationBuilder;
use laravel::testing::prelude::*;

pub use otwdesign_admin::testing::*;
pub use own::*;

/// The list, in the admin.
pub const LIST: &str = "site-notices";
/// The settings screen.
pub const SETTINGS: &str = "settings/site-notices";

// ── The application ─────────────────────────────────────────────────────────────────────────

/// The admin with this package. It runs on SQLite in memory, or on the database that `ADMIN_TEST_DATABASE_URL` names: see
/// `site` in the admin's tools.
fn host() -> ApplicationBuilder {
    site(env!("CARGO_MANIFEST_DIR")).with_providers(|providers| {
        providers.add(laravel_site_notices::service_provider::<User>());
    })
}

/// The admin and nothing of this package.
pub fn without() -> Application {
    site(env!("CARGO_MANIFEST_DIR")).refresh_database().create()
}

/// The admin with this package, before it is made: for a test that sets something more.
pub fn builder() -> ApplicationBuilder {
    host().refresh_database()
}

/// The admin with this package. `#[laravel::test(app = common::create)]` gives it to a test.
pub fn create() -> Application {
    builder().create()
}

/// A database that one test has to itself, with this package in it.
pub async fn own(name: &'static str) -> laravel::Result<Own> {
    own_with(name, |app| app).await
}

/// The same, with what `has` gives the application.
pub async fn own_with(
    name: &'static str,
    has: impl Fn(ApplicationBuilder) -> ApplicationBuilder,
) -> laravel::Result<Own> {
    Own::new(name, || has(host())).await
}

// ── What is stored ──────────────────────────────────────────────────────────────────────────

/// A record as the table has it.
#[derive(Debug, Clone, PartialEq, Eq, db::FromRow)]
pub struct Stored {
    pub id: i64,
    pub user_id: Option<i64>,
    pub title: String,
    pub message: String,
    pub showing: bool,
}

/// Every record, the oldest first.
pub async fn stored() -> laravel::Result<Vec<Stored>> {
    db::table("site_notices")
        .select(("id", "user_id", "title", "message", "showing"))
        .order_by("id")
        .get()
        .await
}

/// Puts a record in the table, past everything the screens ask.
pub async fn record(by: &User, title: &str, showing: bool) -> laravel::Result<i64> {
    let now = laravel::now().timestamp();
    db::table("site_notices")
        .insert_get_id(
            db::values! {
                user_id: by.id,
                title: title,
                message: format!("{title}, in more words."),
                showing: showing,
                created_at: now,
                updated_at: now,
            },
            "id",
        )
        .await
}

/// The address of the form of the record `id`.
pub fn form_of(id: i64) -> String {
    format!("{LIST}/{id}/edit")
}
