//! The samples of the Package Handbook that the starter package has no use for: each file is one topic, compiled here
//! and tested in `tests/`.

use std::marker::PhantomData;

use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use otwdesign_admin::AdminUser;

pub mod books;
pub mod reports;
pub mod shelves;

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
    }
}
