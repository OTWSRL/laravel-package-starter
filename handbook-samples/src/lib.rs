//! The samples of the Package Handbook that the starter package has no use for: each file is one topic, compiled here
//! and tested in `tests/`.

use std::marker::PhantomData;

use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::prelude::Request;
use otwdesign_admin::{Access, AdminUser};

pub mod books;
pub mod covers;
pub mod lending;
pub mod notes;
pub mod others;
pub mod papers;
pub mod printers;
pub mod reports;
pub mod shelves;
pub mod signature;
pub mod watchword;
pub mod weather;
pub mod wishes;

laravel::db::migrations!(fn migrations = "database/migrations");

/// How long a change may take, in seconds, the wait for what others hold included.
const TAKES: u16 = 5;

/// What the person may do, as the admin read it when the request arrived.
fn access(request: &Request) -> laravel::Result<Access> {
    let Some(access) = Access::of(request) else {
        laravel::abort!(403);
    };

    Ok(access)
}

/// Every sample in one provider.
pub struct Samples<U>(PhantomData<fn() -> U>);

#[must_use]
pub fn service_provider<U: AdminUser>() -> Samples<U> {
    Samples(PhantomData)
}

impl<U: AdminUser> ServiceProvider for Samples<U> {
    fn register(&self, app: &mut Registrar) {
        app.migrations().add(migrations());
        reports::register::<U>(app);
        shelves::register::<U>(app);
        books::register::<U>(app);
        covers::register(app);
        lending::register(app);
        notes::register::<U>(app);
        papers::register::<U>(app);
        printers::register(app);
        signature::register(app);
        watchword::register(app);
        weather::register(app);
        wishes::register(app);
    }
}
