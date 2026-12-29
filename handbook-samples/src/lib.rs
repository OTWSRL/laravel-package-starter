//! The samples of the Package Handbook that the starter package has no use for: each file is one topic, compiled here
//! and tested in `tests/`.

use std::marker::PhantomData;

use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use otwdesign_admin::AdminUser;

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
        shelves::register(app);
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
