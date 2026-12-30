//! How a change is made: whole or not at all, in turn with everybody else's, and never for longer than others can wait.

use laravel::task;
use otwdesign_admin::{Access, Unmade};

/// How long a change may take, in seconds, the wait for what others hold included.
const TAKES: u16 = 5;

/// Makes a change for the request of `access`: all that `change` does is one transaction. One that came to nothing at no
/// fault of its own is a sentence for the person, who may send it again: say it where the screen says what is wrong.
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
) -> laravel::Result<Result<T, &'static str>>
where
    T: Send + 'static,
    F: Future<Output = laravel::Result<T>> + Send + 'static,
{
    task::spawn(async move {
        // On the heap: a transaction is several layers deep, and each holds what it wraps.
        let made = access.tried_within(TAKES, async |_| Box::pin(change(access.clone())).await);

        // There is no line in the log to write: `said` answers with what was made, or that nobody knows.
        match made.await.and_then(|made| made.said(|_, _| ())) {
            Ok(made) => Ok(Ok(made)),
            Err(error) => Unmade::of(&error).map(|why| Err(not_now(why))).ok_or(error),
        }
    })
    .await?
}

const fn not_now(why: Unmade) -> &'static str {
    match why {
        Unmade::NotKnown => {
            "The database did not say whether this was done. Look how it stands now before you send it again."
        }
        Unmade::OutOfTime => "This took too long and was given up. Nothing was changed: send it again.",
        _ => "Another change was in the way. Nothing was changed: send it again.",
    }
}
