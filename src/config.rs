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
    /// The time zone people type times in, by its name, such as `Europe/Rome`.
    #[env("SITE_NOTICES_TIMEZONE", default = "UTC")]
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
        if Zone::named(&self.timezone).is_none() {
            return Some(format!(
                "SITE_NOTICES_TIMEZONE is the name of a time zone, such as Europe/Rome, and there is none named `{}`",
                self.timezone
            ));
        }

        None
    }
}
