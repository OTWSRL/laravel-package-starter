//! A site notice, and the ones the site shows now.

use laravel::db::Condition;
use laravel::model::model;
use laravel::time::Timestamp;

use crate::config::SiteNoticesConfig;

pub(crate) const TABLE: &str = "site_notices";

/// The longest a title and a message may be, in characters. The columns hold as many.
pub(crate) const LONGEST_TITLE: usize = 120;
pub(crate) const LONGEST_MESSAGE: usize = 500;

#[model(table = "site_notices")]
pub(crate) struct SiteNotice {
    pub(crate) id: i64,
    /// The key of whoever wrote it. Nobody's any more once that account is deleted.
    pub(crate) user_id: Option<i64>,
    pub(crate) title: String,
    pub(crate) message: String,
    /// Whether somebody who may publish it has said that the site shows it. Until then it waits.
    pub(crate) showing: bool,
    /// When the site stops showing it.
    pub(crate) ends_at: Option<Timestamp>,
    pub(crate) created_at: Timestamp,
    pub(crate) updated_at: Timestamp,
}

/// How a site notice stands now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stands {
    Waiting,
    Showing,
    Over,
}

impl SiteNotice {
    /// The ones that wait for somebody who may publish them.
    pub(crate) fn waits() -> Condition {
        Self::showing.eq(false)
    }

    /// The ones a visitor sees at the moment `now`.
    pub(crate) fn is_seen(now: Timestamp) -> Condition {
        Self::showing.eq(true) & (Self::ends_at.is_null() | Self::ends_at.gt(now))
    }

    pub(crate) fn stands(&self, now: Timestamp) -> Stands {
        match self.ends_at {
            _ if !self.showing => Stands::Waiting,
            Some(ends) if ends <= now => Stands::Over,
            _ => Stands::Showing,
        }
    }
}

/// A site notice as the site shows it. Both are plain text, typed by a person: write them into a page as text, never as
/// HTML. The framework's templates do so by themselves.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Shown {
    /// What stands above the message.
    pub title: String,
    /// The message.
    pub message: String,
}

/// The site notices the site shows now, the newest first, `SITE_NOTICES_AT_ONCE` of them at most. One query.
///
/// # Errors
///
/// Fails when the database can't be read.
pub async fn showing() -> laravel::Result<Vec<Shown>> {
    let most = laravel::config().section::<SiteNoticesConfig>().at_once;
    let records = SiteNotice::query()
        .filter(SiteNotice::is_seen(laravel::now().timestamp()))
        .order_by(SiteNotice::id.desc())
        .limit(most.into())
        .get()
        .await?;

    Ok(records
        .into_iter()
        .map(|record| Shown {
            title: record.title,
            message: record.message,
        })
        .collect())
}
