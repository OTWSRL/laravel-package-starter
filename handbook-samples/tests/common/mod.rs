//! An application with the admin in it, for the samples to be tested in.
#![allow(dead_code)]

#[path = "../../../tests/common/browser.rs"]
pub mod browser;
#[path = "../../../tests/common/own.rs"]
pub mod own;

use laravel::foundation::ApplicationBuilder;
use laravel::model;
use laravel::testing::prelude::*;

pub use browser::*;
pub use own::*;

laravel::db::migrations!(fn migrations = "../tests/migrations");

/// SQLite in memory, or the server that `HANDBOOK_TEST_DATABASE_URL` names.
fn database() -> String {
    std::env::var("HANDBOOK_TEST_DATABASE_URL").unwrap_or_else(|_| "sqlite::memory:".to_owned())
}

fn host(url: &str) -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DB_CONNECTION", url.split(':').next().unwrap_or_default())
        .with_env("DATABASE_URL", url)
        .with_env("APP_URL", "https://example.test")
        .with_migrations(migrations())
        .with_auth(|auth, _| {
            auth.session::<model::Users<Account>>();
        })
        .with_providers(|providers| {
            providers.add(otwdesign_admin::service_provider::<Account>());
        })
}

fn samples(host: ApplicationBuilder) -> ApplicationBuilder {
    host.with_providers(|providers| {
        providers.add(handbook_samples::service_provider::<Account>());
    })
}

/// The admin, and nothing else yet.
pub fn builder() -> ApplicationBuilder {
    host(&database()).refresh_database()
}

/// The admin with every sample.
pub fn with_samples() -> ApplicationBuilder {
    samples(builder())
}

/// A database that one test has to itself, with every sample in it.
pub async fn own(name: &'static str) -> laravel::Result<Own> {
    Own::new(name, &database(), |url| samples(host(url))).await
}
