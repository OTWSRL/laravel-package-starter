//! Site notices for the admin panel for Laravel Rust: short texts that many people write, and that the site shows
//! once somebody who may publish them says so.
//!
//! Add the provider after the admin's own in `src/app.rs`, naming the application's user type:
//!
//! ```ignore
//! .with_providers(|providers| {
//!     providers.add(otwdesign_admin::service_provider::<User>());
//!     providers.add(laravel_site_notices::service_provider::<User>());
//! })
//! ```
//!
//! This package has no page of the site's own. The application asks for the site notices with [`showing`], and draws
//! them however it likes.

mod capability;
mod change;
mod config;
mod screen;
mod settings;
mod site_notice;
mod tell;
mod when;
mod writer;

use std::fmt;
use std::marker::PhantomData;

use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::foundation::ServiceProvider;
use otwdesign_admin::capability::{AUTHOR, CONTRIBUTOR, EDITOR};
use otwdesign_admin::{AdminUser, RegistersAdmin};

pub use capability::{EDIT, MANAGE, PUBLISH};
pub use config::SiteNoticesConfig;
pub use site_notice::{Shown, showing};

laravel::db::migrations!(fn migrations = "database/migrations");

/// The package's service provider, for an application whose users are `U`.
pub struct SiteNoticesServiceProvider<U> {
    user: PhantomData<fn() -> U>,
}

impl<U> fmt::Debug for SiteNoticesServiceProvider<U> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SiteNoticesServiceProvider")
    }
}

/// The package's service provider, for an application whose users are `U`: the same type the admin's provider is
/// given.
#[must_use]
pub fn service_provider<U: AdminUser>() -> SiteNoticesServiceProvider<U> {
    SiteNoticesServiceProvider { user: PhantomData }
}

impl<U: AdminUser> ServiceProvider for SiteNoticesServiceProvider<U> {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        app.migrations().add(migrations());
        app.events()
            .listen_at_dispatch(writer::is_gone::<U>)
            .listen(writer::is_gone::<U>);

        let admin = app.admin();
        admin
            .capability(EDIT, "Write site notices")
            .roles([EDITOR, AUTHOR, CONTRIBUTOR]);
        admin
            .capability(PUBLISH, "Show, change and delete everyone's site notices")
            .roles([EDITOR]);
        admin.capability(MANAGE, "Change the settings of site notices");
        admin
            .resource(screen::SiteNotices::<U>::new())
            .icon("megaphone")
            .order(30);
        admin.settings(settings::Screen).under(screen::SLUG);
        admin.mail_line(tell::LINE);
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        if let Some(problem) = app.config().section::<SiteNoticesConfig>().problem() {
            return Err(laravel::Error::msg(format!("site notices: {problem}")));
        }

        Ok(())
    }
}
