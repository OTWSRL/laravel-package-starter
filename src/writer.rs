//! Who is asking, and which site notices they may change.

use std::collections::BTreeMap;

use laravel::event::Event;
use laravel::model::Deleted;
use laravel::prelude::Request;
use otwdesign_admin::{Access, AdminUser, IntegerKey};

use crate::capability::{EDIT, PUBLISH};
use crate::site_notice::SiteNotice;

/// The signed-in person, as far as site notices go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Writer {
    pub(crate) id: i64,
    /// Whether they say what the site shows, and may change everyone's.
    pub(crate) publishes: bool,
}

impl Writer {
    /// The person as they were when the request arrived.
    pub(crate) async fn of(request: &Request) -> laravel::Result<Self> {
        Self::with(&access_of(request)?).await
    }

    /// The person as they are now, for a change: read again, behind the rows the change holds. A request may have
    /// waited for those, and meanwhile somebody may have taken the role away. A `403` when they may not write
    /// site notices any more.
    pub(crate) async fn now<U: AdminUser>(access: &Access) -> laravel::Result<Self> {
        let now = access.now::<U>().await?;
        if !now.can(EDIT).await? {
            laravel::abort!(403);
        }

        Self::with(&now).await
    }

    async fn with(access: &Access) -> laravel::Result<Self> {
        let Some(id) = number(access.user_id()) else {
            laravel::abort!(403);
        };

        Ok(Self {
            id,
            publishes: access.can(PUBLISH).await?,
        })
    }

    /// Whether they may change or delete `record`: their own while it waits, and any where they publish. So
    /// nobody changes what the site shows without whoever may publish it.
    pub(crate) fn may_change(&self, record: &SiteNotice) -> bool {
        self.may_change_one(record.user_id, record.showing)
    }

    /// The same of a site notice that was written `by` this account.
    fn may_change_one(&self, by: Option<i64>, showing: bool) -> bool {
        self.publishes || (by == Some(self.id) && !showing)
    }
}

/// What the person may do, as the admin read it when the request arrived.
pub(crate) fn access_of(request: &Request) -> laravel::Result<Access> {
    let Some(access) = Access::of(request) else {
        laravel::abort!(403);
    };

    Ok(access)
}

/// The key that `text` is the spelling of: its digits and nothing else, so that `07` is nobody's.
pub(crate) fn number(text: &str) -> Option<i64> {
    <i64 as IntegerKey>::spelled(text)
}

/// The names of the users `ids`, in one query however many there are. Somebody who is gone has none here.
pub(crate) async fn names<U: AdminUser>(ids: impl IntoIterator<Item = i64>) -> laravel::Result<BTreeMap<i64, String>> {
    let keys: Vec<U::Key> = ids
        .into_iter()
        .filter_map(|id| <U::Key as IntegerKey>::spelled(&id.to_string()))
        .collect();
    if keys.is_empty() {
        return Ok(BTreeMap::new());
    }
    let users: Vec<U> = U::admin_users().filter(U::META.key.is_in(keys)).get().await?;

    Ok(users
        .into_iter()
        .filter_map(|user| Some((number(&user.auth_id().to_string())?, user.admin_name())))
        .collect())
}

/// The site notices of an account that is deleted stay, and are nobody's from then on. A database may give the number to
/// the next account, which would find somebody else's site notices to be its own. It runs in the transaction that deletes
/// the account, so both happen or neither does, and once more when that is through, for one that was written meanwhile.
pub(crate) async fn is_gone<U: AdminUser>(event: Event<Deleted<U>>) -> laravel::Result<()> {
    if let Some(id) = number(&event.model.auth_id().to_string()) {
        SiteNotice::query()
            .filter(SiteNotice::user_id.eq(id))
            .update()
            .user_id(None::<i64>)
            .await?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whoever_cant_publish_changes_their_own_while_it_waits_and_nothing_else() {
        let writer = Writer {
            id: 7,
            publishes: false,
        };

        assert!(writer.may_change_one(Some(7), false));
        assert!(!writer.may_change_one(Some(7), true), "their own, which the site shows");
        assert!(!writer.may_change_one(Some(8), false), "somebody else's");
        assert!(!writer.may_change_one(None, false), "one whose writer is gone");
    }

    #[test]
    fn whoever_publishes_changes_everyones() {
        let editor = Writer { id: 7, publishes: true };

        for (by, showing) in [(Some(7), false), (Some(7), true), (Some(8), false), (None, true)] {
            assert!(editor.may_change_one(by, showing));
        }
    }

    #[test]
    fn a_number_is_written_in_one_way() {
        assert_eq!(number("7"), Some(7));
        for text in ["07", "+7", " 7", "7.0", "", "seven"] {
            assert_eq!(number(text), None, "{text}");
        }
    }
}
