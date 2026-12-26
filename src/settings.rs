//! The settings screen: whether somebody is told by mail that site notices wait, and who.

use laravel::db;
use laravel::prelude::*;
use otwdesign_admin::{Asks, Field, Group, Invalid, Person, SettingsScreen, Values, When};

use crate::capability::MANAGE;

const TABLE: &str = "site_notices_settings";
/// The one row there is, which the migration puts there.
const ROW: i64 = 1;

/// What the screen keeps.
#[derive(Debug, Clone, PartialEq, Eq, db::FromRow)]
pub(crate) struct Kept {
    pub(crate) tells: bool,
    pub(crate) address: String,
}

/// What is kept now.
pub(crate) async fn kept() -> laravel::Result<Kept> {
    db::table(TABLE)
        .filter(db::col("id").eq(ROW))
        .select(("tells", "address"))
        .first()
        .await?
        .ok_or_else(|| {
            laravel::Error::msg("the table `site_notices_settings` has lost its row: put one with the id 1 back")
        })
}

pub(crate) struct Screen;

impl SettingsScreen for Screen {
    fn slug(&self) -> &str {
        "site-notices"
    }

    fn label(&self) -> &str {
        "Settings"
    }

    fn capability(&self) -> &str {
        MANAGE
    }

    // Whoever took over a session gains nothing here that the password would keep from them.
    fn asks(&self) -> Asks {
        Asks::Never
    }

    async fn groups(&self, _: &Request) -> laravel::Result<Vec<Group>> {
        Ok(vec![
            Group::new("Site notices that wait")
                .text("Somebody who may publish has to look at a site notice before the site shows it.")
                .field(Field::checkbox("tells", "Send an email when site notices wait"))
                .field_when(
                    Field::email("address", "Send it to").required().max(254),
                    When::is("tells", "1"),
                ),
        ])
    }

    async fn load(&self) -> laravel::Result<Values> {
        let kept = kept().await?;

        Ok(Values::from([
            ("tells".to_owned(), if kept.tells { "1" } else { "" }.to_owned()),
            ("address".to_owned(), kept.address),
        ]))
    }

    async fn save(&self, values: Values, _: &Person) -> laravel::Result<Result<(), Invalid>> {
        let text = |key: &str| values.get(key).cloned().unwrap_or_default();
        db::table(TABLE)
            .filter(db::col("id").eq(ROW))
            .update(db::values! { tells: text("tells") == "1", address: text("address") })
            .await?;

        Ok(Ok(()))
    }
}
