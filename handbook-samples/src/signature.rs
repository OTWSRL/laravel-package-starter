//! A section on everybody's Profile, and on Edit User for whoever manages users.

use laravel::container::Registrar;
use laravel::db;
use otwdesign_admin::{About, Act, Answer, Button, Card, Field, Invalid, RegistersAdmin, Section};

const LONGEST: usize = 80;

pub(crate) fn register(app: &mut Registrar) {
    app.admin().section(Signature);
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
