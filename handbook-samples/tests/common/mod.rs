//! An application with the admin in it, for the samples to be tested in.
#![allow(dead_code)]

#[path = "../../../tests/common/browser.rs"]
pub mod browser;

use laravel::foundation::ApplicationBuilder;
use laravel::model;
use laravel::testing::prelude::*;

pub use browser::*;

laravel::db::migrations!(fn migrations = "../tests/migrations");

/// The admin, and nothing else yet.
pub fn builder() -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DB_CONNECTION", "sqlite")
        .with_env("DATABASE_URL", "sqlite::memory:")
        .with_env("APP_URL", "https://example.test")
        .with_migrations(migrations())
        .with_auth(|auth, _| {
            auth.session::<model::Users<Account>>();
        })
        .with_providers(|providers| {
            providers.add(otwdesign_admin::service_provider::<Account>());
        })
        .refresh_database()
}

/// The admin with every sample.
pub fn with_samples() -> ApplicationBuilder {
    builder().with_providers(|providers| {
        providers.add(handbook_samples::service_provider::<Account>());
    })
}
