//! What a person has to hold. Each is a permission of Spatie's, which the Roles screen gives and takes away.

/// See the list, write site notices, and change one's own while they wait.
pub const EDIT: &str = "edit_site_notices";

/// Say which site notices the site shows, and change and delete everyone's.
pub const PUBLISH: &str = "publish_site_notices";

/// Change the settings.
pub const MANAGE: &str = "manage_site_notices";
