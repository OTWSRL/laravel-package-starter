//! Times as people type and read them: in the site's time zone, or in this package's own where the owner set one.

use laravel::time::Timestamp;
use laravel::time::civil::DateTime;
use laravel::time::tz::TimeZone;
use otwdesign_admin::time_zone;

use crate::config::SiteNoticesConfig;

/// How a date-and-time field writes its value: `2026-12-24T18:00`.
const TYPED: &str = "%Y-%m-%dT%H:%M";

pub(crate) struct Zone(TimeZone);

impl Zone {
    pub(crate) fn named(name: &str) -> Option<Self> {
        TimeZone::get(name).ok().map(Self)
    }

    /// The one that counts: this package's own, or the site's where it has none. A name that stands for no zone stopped
    /// the application as it started, so here it never stands for the site's.
    pub(crate) fn set() -> Self {
        Self::named(&laravel::config().section::<SiteNoticesConfig>().timezone).unwrap_or_else(|| Self(time_zone()))
    }

    /// The moment a field's value names here. `None` for one that names none.
    pub(crate) fn moment(&self, typed: &str) -> Option<Timestamp> {
        let local = DateTime::strptime(TYPED, typed).ok()?;

        Some(local.to_zoned_datetime(self.0.clone()).ok()?.timestamp())
    }

    /// `at` as a field's value.
    pub(crate) fn typed(&self, at: Timestamp) -> String {
        at.to_zoned_datetime(self.0.clone()).strftime(TYPED).to_string()
    }

    /// `at` as the list shows it.
    pub(crate) fn read(&self, at: Timestamp) -> String {
        at.to_zoned_datetime(self.0.clone())
            .strftime("%Y/%m/%d at %H:%M")
            .to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_read_in_the_zone_and_shown_in_it_again() {
        let rome = Zone::named("Europe/Rome").expect("a zone");
        let at = rome.moment("2026-12-24T18:00").expect("a moment");

        assert_eq!(at.to_string(), "2026-12-24T17:00:00Z");
        assert_eq!(rome.typed(at), "2026-12-24T18:00");
        assert_eq!(rome.read(at), "2026/12/24 at 18:00");
    }

    #[test]
    fn what_names_no_moment_is_none() {
        let utc = Zone::named("UTC").expect("a zone");

        for typed in ["", "tomorrow", "2026-02-30T10:00", "2026-12-24"] {
            assert!(utc.moment(typed).is_none(), "{typed}");
        }
        assert!(Zone::named("Mars/Olympus").is_none());
    }
}
