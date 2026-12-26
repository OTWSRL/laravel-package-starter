//! How a change is made: whole or not at all, and never for longer than others can wait.

use laravel::db::{DatabaseError, ErrorKind};
use otwdesign_admin::{Access, change_within};

/// How long a change may take, in seconds, the wait for what others hold included.
const TAKES: u16 = 5;

/// How many times a change is tried where another one was in its way.
const TRIES: u32 = 3;

/// Makes a change in one transaction, for the request of `access`. It ends within [`TAKES`] seconds, and goes to its
/// end when the browser has left meanwhile.
///
/// Where two changes each wait for a row the other holds, the database ends one of them, with nothing of it kept.
/// That one is made again from its start, so `change` makes the work anew each time it is called.
pub(crate) async fn make<T, F>(access: &Access, change: impl Fn() -> F) -> laravel::Result<T>
where
    T: Send + 'static,
    F: Future<Output = laravel::Result<T>> + Send + 'static,
{
    let mut tries = 1;
    loop {
        match change_within(access.seconds_left(TAKES)?, change()).await {
            Err(error) if tries < TRIES && was_in_the_way(&error) => tries += 1,
            ended => return ended,
        }
    }
}

/// Whether the database ended a change because another one was in its way. It has kept nothing of it then.
fn was_in_the_way(error: &laravel::Error) -> bool {
    error
        .downcast_ref::<DatabaseError>()
        .and_then(DatabaseError::as_server_error)
        .is_some_and(|server| {
            matches!(
                server.kind,
                ErrorKind::Deadlock | ErrorKind::SerializationFailure | ErrorKind::Busy | ErrorKind::Locked
            )
        })
}
