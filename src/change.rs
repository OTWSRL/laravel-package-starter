//! How a change is made: whole or not at all, in turn with everybody else's, and never for longer than others can wait.

use laravel::task;
use otwdesign_admin::Access;

/// How long a change may take, in seconds, the wait for what others hold included.
const TAKES: u16 = 5;

/// Makes a change for the request of `access`: all that `change` does is one transaction. Hand its error on. When it came
/// to nothing at no fault of its own, the admin's page says so by itself, and what was typed or ticked stays.
///
/// The admin lets in a few of one person's changes at a time. The next waits for its turn without a database connection,
/// so whoever sends a thousand saves at once waits for themselves, and the site goes on. Once it is in, a change has
/// [`TAKES`] seconds, or what its request has left. A task of its own goes to its end when the browser has left meanwhile.
///
/// Where two changes each wait for a row the other holds, the database ends one of them, with nothing of it kept. The
/// admin makes that one again from its start, so `change` makes the work anew each time it is called.
pub(crate) async fn make<T, F>(
    access: Access,
    change: impl Fn(Access) -> F + Send + Sync + 'static,
) -> laravel::Result<T>
where
    T: Send + 'static,
    F: Future<Output = laravel::Result<T>> + Send + 'static,
{
    task::spawn(async move {
        // On the heap: a transaction is several layers deep, and each holds what it wraps.
        let made = access.tried_within(TAKES, async |_| Box::pin(change(access.clone())).await);

        // There is no line in the log to write: `said` answers with what was made, or that nobody knows.
        made.await?.said(|_, _| ())
    })
    .await?
}
