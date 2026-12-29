//! How a change is made: whole or not at all, in turn with everybody else's, and never for longer than others can wait.

use laravel::db::{DatabaseError, ErrorKind};
use laravel::task;
use otwdesign_admin::Access;

/// How long a change may take, in seconds, the wait for what others hold included.
const TAKES: u16 = 5;

/// How many times a change is tried where another one was in its way.
const TRIES: u32 = 3;

/// Makes a change for the request of `access`: all that `change` does is one transaction.
///
/// The admin lets in a few of one person's changes at a time. The next waits for its turn without a database connection,
/// so whoever sends a thousand saves at once waits for themselves, and the site goes on. Once it is in, a change has
/// [`TAKES`] seconds, or what its request has left. A task of its own goes to its end when the browser has left meanwhile.
///
/// Where two changes each wait for a row the other holds, the database ends one of them, with nothing of it kept.
/// That one is made again from its start, so `change` makes the work anew each time it is called.
pub(crate) async fn make<T, F>(access: Access, change: impl Fn(Access) -> F + Send + 'static) -> laravel::Result<T>
where
    T: Send + 'static,
    F: Future<Output = laravel::Result<T>> + Send + 'static,
{
    task::spawn(async move {
        let mut tries = 1;
        loop {
            // On the heap: a transaction is several layers deep, and each holds what it wraps.
            let once = Box::pin(change(access.clone()));
            match access.made_within(TAKES, async move |_| once.await).await {
                Err(error) if tries < TRIES && was_in_the_way(&error) => tries += 1,
                // There is no line in the log to write: `said` answers with what was made, or that nobody knows.
                ended => return ended?.said(|_, _| ()),
            }
        }
    })
    .await?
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
