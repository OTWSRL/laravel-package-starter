use laravel::console::{Console, command};
use laravel::model::create;
use otwdesign_admin::capability::{ADMINISTRATOR, CONTRIBUTOR, EDITOR, SUBSCRIBER};
use spatie_permission::HasRoles;

use crate::models::Account;

/// Create the accounts to try the site with, each with the password in SITE_PASSWORD.
#[command("site:seed")]
async fn seed(console: &mut Console) -> laravel::Result<()> {
    let password = std::env::var("SITE_PASSWORD")
        .ok()
        .filter(|password| !password.is_empty())
        .ok_or_else(|| laravel::Error::msg("Set SITE_PASSWORD to the password the accounts should have"))?;

    otwdesign_admin::install().await?;
    for (name, role) in [
        ("Ada Admin", ADMINISTRATOR),
        ("Eve Editor", EDITOR),
        ("Cal Contributor", CONTRIBUTOR),
        ("Sue Subscriber", SUBSCRIBER),
    ] {
        let email = format!("{}@example.test", role.to_lowercase());
        let account = create!(Account {
            name: name,
            email: email.as_str(),
            password: password.as_str()
        })
        .await?;
        account.assign_role(role).await?;
        console.line(format!("{email}: {role}"));
    }

    Ok(())
}
