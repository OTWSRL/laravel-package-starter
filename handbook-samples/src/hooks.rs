//! A settings screen for an address that is called when a book is lent, and the job that calls it.

use std::net::SocketAddr;

use laravel::container::Registrar;
use laravel::db;
use laravel::prelude::*;
use laravel::queue::Queueable;
use laravel::stream::StreamExt;
use laravel::time::ToSpan;
use otwdesign_admin::outside::{self, Address, Outside, Own, Refused};
use otwdesign_admin::{Field, Group, Invalid, Person, RegistersAdmin, SettingsScreen, Values};
use serde_json::json;

const MANAGE: &str = "manage_hooks";

/// More than this of an answer isn't read.
const MOST: usize = 64 * 1024;

pub(crate) fn register(app: &mut Registrar) {
    app.admin().capability(MANAGE, "Change the lending hook");
    app.admin().settings(Hooks).order(85);
}

/// The address, when it is one this site may ask.
fn hook(typed: &str) -> Result<Address, Refused> {
    Outside::https().read(typed)
}

pub struct Hooks;

impl SettingsScreen for Hooks {
    fn slug(&self) -> &str {
        "hooks"
    }

    fn label(&self) -> &str {
        "Hooks"
    }

    fn capability(&self) -> &str {
        MANAGE
    }

    async fn groups(&self, _: &Request) -> laravel::Result<Vec<Group>> {
        Ok(vec![
            Group::new("When a book is lent").field(
                Field::text("hook", "Address to call")
                    .max(500)
                    .help("Begins with https://."),
            ),
        ])
    }

    async fn load(&self) -> laravel::Result<Values> {
        Ok(Values::from([("hook".to_owned(), stored().await?.unwrap_or_default())]))
    }

    async fn check(&self, values: &Values, _: &Person) -> laravel::Result<Result<(), Invalid>> {
        let Some(typed) = values.get("hook").filter(|typed| !typed.is_empty()) else {
            return Ok(Ok(()));
        };
        let refused = match hook(typed) {
            Ok(hook) => hook.addresses().await.err(),
            Err(why) => Some(why),
        };

        Ok(refused.map_or(Ok(()), |why| Err(Invalid::field("hook", why.said()))))
    }

    async fn save(&self, values: Values, _: &Person) -> laravel::Result<Result<(), Invalid>> {
        let hook = values.get("hook").cloned().unwrap_or_default();
        db::table("lending_hooks")
            .upsert(db::values! { id: 1, address: hook }, ["id"], ["address"])
            .await?;

        Ok(Ok(()))
    }
}

async fn stored() -> laravel::Result<Option<String>> {
    db::table("lending_hooks")
        .filter(db::col("id").eq(1))
        .value("address")
        .await
}

#[derive(Debug, Queueable)]
pub struct CallTheHook {
    pub loan: i64,
}

#[laravel::queue::job(name = "lending.hook", tries = 3, backoff = 1.minutes(), timeout = 30.seconds())]
impl CallTheHook {
    async fn handle(self) -> laravel::Result<()> {
        let Some(typed) = stored().await?.filter(|typed| !typed.is_empty()) else {
            return Ok(());
        };
        let Ok(hook) = hook(&typed) else {
            tracing::warn!("Lending: the hook's address isn't one that this site may ask. Look at it in the settings.");

            return Ok(());
        };
        let answer = hook
            .client()
            .post(hook.url())
            .timeout(10.seconds())
            .redact_url()
            .json(json!({ "loan": self.loan }))
            .stream()
            .await?;
        if !answer.status().is_success() {
            tracing::warn!(
                status = answer.status().as_u16(),
                "Lending: the hook didn't take the call."
            );
        }

        Ok(())
    }
}

/// The first part of what the other side says.
pub async fn read(hook: &Address) -> laravel::Result<Vec<u8>> {
    let answer = hook.client().get(hook.url()).redact_url().stream().await?;
    let (mut read, mut chunks) = (Vec::new(), answer.chunks());
    while let Some(chunk) = chunks.next().await {
        read.extend_from_slice(&chunk?);
        if read.len() > MOST {
            break;
        }
    }

    Ok(read)
}

/// The same, and the servers that whoever runs the site named: `files.corp:8080, 127.0.0.1:1025`.
pub fn with_ones_own(typed: &str, hosts_inside: &str) -> Result<Result<Address, Refused>, String> {
    let own = Own::hosts("HOOKS_INSIDE", hosts_inside)?;

    Ok(Outside::https().or(own).read(typed))
}

/// For what isn't asked over HTTP.
pub async fn connects_to(host: &str, port: u16, hosts_inside: &str) -> Result<Vec<SocketAddr>, String> {
    let own = Own::hosts("HOOKS_INSIDE", hosts_inside)?;
    let addresses = outside::addresses(host, port, &own)
        .await
        .map_err(|why| why.said().into_owned())?;

    Ok(addresses)
}
