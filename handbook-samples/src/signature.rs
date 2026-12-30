//! A section on everybody's Profile, and on Edit User for whoever manages users, and a column in the list of users.

use std::collections::BTreeMap;

use laravel::container::Registrar;
use laravel::db;
use laravel::event::Event;
use laravel::model::Deleted;
use laravel::prelude::*;
use otwdesign_admin::{
    About, Act, AdminUser, Answer, Button, Card, Cells, Column, Extension, Field, Invalid, RegistersAdmin, Section,
};

const LONGEST: usize = 80;

pub(crate) fn register<U: AdminUser>(app: &mut Registrar) {
    app.admin().section(Signature);
    app.admin().extend("users", SignatureColumn);
    app.events().listen_at_dispatch(goes_with::<U>).listen(goes_with::<U>);
}

/// A signature goes with the account: inside the transaction that deletes it, and once more when that is through, for
/// one that was saved meanwhile.
async fn goes_with<U: AdminUser>(event: Event<Deleted<U>>) -> laravel::Result<()> {
    db::table("signatures")
        .filter(db::col("person").eq(event.model.auth_id().to_string()))
        .delete()
        .await
        .map(drop)
}

pub struct Signature;

impl Section for Signature {
    fn id(&self) -> &str {
        "signature"
    }

    fn title(&self) -> &str {
        "Signature"
    }

    async fn show(&self, about: &About) -> laravel::Result<Option<Card>> {
        let now = signature_of(about.person().id()).await?;

        Ok(Some(
            Card::new()
                .text("It stands under everything this person writes.")
                .field(Field::text("line", "Signature").max(LONGEST).initial(now))
                .buttons([Button::new("save", "Save signature").primary()]),
        ))
    }

    async fn act(&self, act: &Act) -> laravel::Result<Answer> {
        // The action and the value come from a browser. The card that was drawn holds nobody to them.
        if act.action() != "save" {
            laravel::abort!(404);
        }
        let line = act.value("line").trim().to_owned();
        if line.chars().count() > LONGEST {
            return Ok(Answer::refused(Invalid::field(
                "line",
                "A signature has 80 characters at most.",
            )));
        }
        let person = act.about().person().id().to_owned();
        act.change(async move { keep(&person, &line).await }).await?;

        Ok(Answer::done("Signature saved."))
    }
}

/// The same signature in the list of users.
struct SignatureColumn;

impl Extension for SignatureColumn {
    fn id(&self) -> &str {
        "signature"
    }

    fn columns(&self) -> Vec<Column> {
        vec![Column::new("line", "Signature")]
    }

    async fn cells(&self, _: &Request, ids: &[String]) -> laravel::Result<Cells> {
        let signed: Vec<Signed> = db::table("signatures")
            .filter(db::col("person").is_in(ids.to_vec()))
            .get()
            .await?;

        Ok(signed
            .into_iter()
            .map(|signed| (signed.person, BTreeMap::from([("line".to_owned(), signed.line)])))
            .collect())
    }
}

#[derive(Debug, db::FromRow)]
struct Signed {
    person: String,
    line: String,
}

async fn signature_of(person: &str) -> laravel::Result<String> {
    let line: Option<String> = db::table("signatures")
        .filter(db::col("person").eq(person))
        .value("line")
        .await?;

    Ok(line.unwrap_or_default())
}

async fn keep(person: &str, line: &str) -> laravel::Result<()> {
    db::table("signatures")
        .upsert(db::values! { person: person, line: line }, ["person"], ["line"])
        .await
        .map(drop)
}
