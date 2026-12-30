//! The mail that says that site notices wait: one for all that came within a few minutes.

use laravel::mail::{self, Message};
use laravel::time::{Span, ToSpan};
use otwdesign_admin::AdminConfig;
use otwdesign_admin::mail::{Line, whole_address};

use crate::screen::SLUG;
use crate::settings;
use crate::site_notice::SiteNotice;

/// The line the mail stands in, where the application's mailer sends mails one after another.
pub(crate) const LINE: &str = "site-notices.waiting";

/// How long the job waits for more site notices before it sends its mail.
fn gathers() -> Span {
    5.minutes()
}

/// Tells whoever the settings name that site notices wait.
#[derive(Debug, laravel::queue::Queueable)]
pub(crate) struct Waiting;

// One of its kind at a time: whoever adds a hundred site notices sends one mail. The hour ends the hold of a job that the
// queue lost.
#[laravel::queue::job(name = "site-notices.waiting", unique_for = 1.hours(), tries = 3, backoff = 1.minutes())]
impl Waiting {
    /// Everything is read now and not when the job was queued. By now the site notices may be shown or gone, and the
    /// settings changed.
    async fn handle(self) -> laravel::Result<()> {
        let kept = settings::kept().await?;
        if !kept.tells || kept.address.is_empty() {
            return Ok(());
        }
        let waiting = SiteNotice::query().filter(SiteNotice::waits()).count().await?;
        if waiting == 0 {
            return Ok(());
        }

        mail::to(kept.address).send(letter(waiting)).await?;

        Ok(())
    }
}

/// Has whoever publishes told that site notices wait. Asked for inside a change it is queued once that change is kept, and
/// never when it isn't.
pub(crate) async fn that_records_wait() -> laravel::Result<()> {
    Waiting.dispatch().delay(gathers()).await.map(drop)
}

/// The letter. It names no site notice: what somebody typed there would otherwise go out in this site's name.
fn letter(waiting: u64) -> Message {
    let (subject, waits) = match waiting {
        1 => (
            "A site notice waits for you".to_owned(),
            "1 site notice waits".to_owned(),
        ),
        several => (
            format!("{several} site notices wait for you"),
            format!("{several} site notices wait"),
        ),
    };
    let waiting = laravel::config()
        .section::<AdminConfig>()
        .url(&format!("{SLUG}?view=waiting"));
    // A mail needs the whole address, under the one that the site is set to have.
    let list = whole_address(&waiting);

    Message::new()
        .subject(subject)
        .text(format!(
            "{waits} until somebody who may publish has looked.\n\nSee them here: {list}\n"
        ))
        .with(Line::of(LINE))
}
