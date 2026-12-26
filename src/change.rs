//! How a change is made: whole or not at all, and never for longer than others can wait.

use laravel::db::{DatabaseError, ErrorKind};
use otwdesign_admin::Access;

/// How long a change may take, in seconds, the wait for what others hold included.
const TAKES: u16 = 5;

/// How many times a change is tried where another one was in its way.
const TRIES: u32 = 3;

/// Makes a change for the request of `access`: `change` is handed the seconds that it has, and makes one transaction that
/// ends within them.
///
/// The usual one is `|seconds| change_within(seconds, ..)`. A change that needs the transaction itself, such as one that
/// reads a formatted text back with `stored_as_written`, takes `transaction_within` in a task of its own. Both go to their
/// end when the browser has left meanwhile.
///
/// Where two changes each wait for a row the other holds, the database ends one of them, with nothing of it kept.
/// That one is made again from its start, so `change` makes the work anew each time it is called.
pub(crate) async fn make<T, F>(access: &Access, change: impl Fn(u16) -> F) -> laravel::Result<T>
where
    F: Future<Output = laravel::Result<T>>,
{
    let mut tries = 1;
    loop {
        match change(access.seconds_left(TAKES)?).await {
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
