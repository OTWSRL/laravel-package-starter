use laravel::foundation::ApplicationBuilder;
use laravel::prelude::*;
use laravel::view::View;
use laravel::{Application, model};
use otwdesign_admin::RegistersAdmin;

use crate::models::Account;

laravel::db::migrations!(fn migrations = "database/migrations");

/// `GET /`: a page of the site's own, with the records above it.
async fn home() -> laravel::Result<View> {
    let site_notices = laravel_site_notices::showing().await?;

    Ok(view("home", data! { site_notices }))
}

pub fn configure() -> ApplicationBuilder {
    Application::configure()
        .with_migrations(migrations())
        .with_auth(|auth, _| {
            auth.session::<model::Users<Account>>();
        })
        .with_providers(|providers| {
            providers.add(otwdesign_admin::service_provider::<Account>());
            providers.add(laravel_site_notices::service_provider::<Account>());
        })
        .with_services(|app| {
            // This application is a member of the package's workspace, so the lock file is one up.
            app.admin().packages(otwdesign_admin::packages!("../Cargo.lock"));
        })
        .with_routing(|routing, _| {
            routing.web(|route| {
                route.get("/", home);
            });
            routing.health("/up");
        })
}
