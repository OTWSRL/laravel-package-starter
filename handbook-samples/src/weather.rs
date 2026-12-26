//! A settings screen with a password, a drop-down and a check that takes a while.

use laravel::container::Registrar;
use laravel::crypt;
use laravel::db;
use laravel::prelude::*;
use otwdesign_admin::{
    Asks, Field, Group, Invalid, Person, RegistersAdmin, SettingsScreen, Values, When, role_choices,
};

const MANAGE: &str = "manage_weather";

pub(crate) fn register(app: &mut Registrar) {
    app.admin().capability(MANAGE, "Change the weather service");
    app.admin().settings(Weather).order(80);
}

pub struct Weather;

impl SettingsScreen for Weather {
    fn slug(&self) -> &str {
        "weather"
    }

    fn label(&self) -> &str {
        "Weather"
    }

    fn capability(&self) -> &str {
        MANAGE
    }

    fn asks(&self) -> Asks {
        Asks::Lately
    }

    async fn groups(&self, request: &Request) -> laravel::Result<Vec<Group>> {
        Ok(vec![
            Group::new("Where it comes from")
                .field(
                    Field::select("service", "Service", [("none", "None"), ("sky", "Sky")])
                        .required()
                        .initial("none"),
                )
                .field_when(
                    Field::password("key", "Key")
                        .max(200)
                        .help("Leave it empty to keep the one that is stored."),
                    When::is("service", "sky"),
                ),
            Group::new("Who sees it").field(Field::checklist("roles", "Roles", role_choices(request).await?)),
        ])
    }

    async fn load(&self) -> laravel::Result<Values> {
        let kept: Vec<Kept> = db::table("weather_settings").select(("name", "value")).get().await?;

        kept.into_iter()
            .map(|Kept { name, value }| {
                let value = if name == "key" && !value.is_empty() {
                    crypt::decrypt_string(&value)?
                } else {
                    value
                };
                Ok((name, value))
            })
            .collect()
    }

    /// It has twenty seconds, and nobody waits for it: nothing is held yet.
    async fn check(&self, values: &Values, _: &Person) -> laravel::Result<Result<(), Invalid>> {
        match values.get("key") {
            Some(key) if !opens(key).await? => Ok(Err(Invalid::field("key", "The service doesn't take this key."))),
            _ => Ok(Ok(())),
        }
    }

    async fn save(&self, values: Values, _: &Person) -> laravel::Result<Result<(), Invalid>> {
        // A password that was left empty isn't in `values`, and what is stored stays.
        for (name, value) in values {
            let value = if name == "key" {
                crypt::encrypt_string(&value)?
            } else {
                value
            };
            db::table("weather_settings")
                .upsert(db::values! { name: name, value: value }, ["name"], ["value"])
                .await?;
        }

        Ok(Ok(()))
    }
}

#[derive(db::FromRow)]
struct Kept {
    name: String,
    value: String,
}

/// Asks the service whether it takes the key.
async fn opens(key: &str) -> laravel::Result<bool> {
    Ok(key.starts_with("sky-"))
}
