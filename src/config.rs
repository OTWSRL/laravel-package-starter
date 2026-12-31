//! What the site's owner sets in the environment.

use laravel::config::Section;

use crate::when::Zone;

/// The package's settings that come from the environment. An application may set them in `with_config` as well, and
/// what it sets there stands.
#[derive(Debug, Clone, Section)]
pub struct SiteNoticesConfig {
    /// How many site notices the site shows at once, the newest first: 1 to 20.
    #[env("SITE_NOTICES_AT_ONCE", default = 3)]
    pub at_once: u16,
    /// The time zone people type times in, by its name, such as `Europe/Rome`. Empty, as it is unless it is set, it is
    /// the site's, which the admin's `ADMIN_TIMEZONE` names.
    #[env("SITE_NOTICES_TIMEZONE", default = "")]
    pub timezone: String,
}

impl SiteNoticesConfig {
    /// What is wrong with these settings. The application doesn't start on it.
    pub(crate) fn problem(&self) -> Option<String> {
        if !(1..=20).contains(&self.at_once) {
            return Some(format!(
                "SITE_NOTICES_AT_ONCE is a number from 1 to 20, and it is {}",
                self.at_once
            ));
        }
        if !self.timezone.is_empty() && Zone::named(&self.timezone).is_none() {
            return Some(format!(
                "SITE_NOTICES_TIMEZONE is `{}`, which is no time zone's name. Name one from the time zone database, such \
                 as Europe/Rome, or leave it unset for the site's, which ADMIN_TIMEZONE names",
                self.timezone
            ));
        }

        None
    }
}
