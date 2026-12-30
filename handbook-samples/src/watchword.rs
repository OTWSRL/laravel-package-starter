//! A step after the password: a word that only its owner knows.

use laravel::container::Registrar;
use laravel::db::{self, Builder};
use laravel::hash::{self, PasswordHash};
use otwdesign_admin::{Checked, Person, RegistersAdmin, SignInStep, Visit, Way, Ways};

pub(crate) fn register(app: &mut Registrar) {
    app.admin().sign_in_step(Watchword);
}

pub struct Watchword;

impl SignInStep for Watchword {
    fn name(&self) -> &str {
        "watchword"
    }

    /// How this person can pass. Somebody who has set no word is let in on their password.
    async fn ways(&self, person: &Person, _: &Visit) -> laravel::Result<Ways> {
        Ok(match word_of(person).await? {
            Some(word) => Ways::of([Way::new("word", "Your watchword", "Type your watchword.")]).marked(word.mark),
            None => Ways::none(),
        })
    }

    /// Finds a row wherever somebody may have to type a word by now. The admin asks it before a change, together with who
    /// they are.
    fn may_ask(&self, user_id: &str, _: &Visit) -> Option<Builder> {
        Some(words_of(user_id))
    }

    async fn check(&self, person: &Person, _way: &str, code: &str, _: &Visit) -> laravel::Result<Checked> {
        let Some(word) = word_of(person).await? else {
            return Ok(Checked::Wrong);
        };

        Ok(hash::check(code, word.word).await.into())
    }

    /// The mark by itself, for when "Remember Me" signs somebody in again.
    async fn mark(&self, person: &Person) -> laravel::Result<String> {
        Ok(word_of(person).await?.map(|word| word.mark).unwrap_or_default())
    }

    /// Finds a row for as long as `mark` is this person's. The admin asks it before a change of a session that typed a word
    /// under that mark, and at a page now and then.
    fn mark_stands(&self, user_id: &str, mark: &str) -> Option<Builder> {
        Some(words_of(user_id).filter(db::col("mark").eq(mark)))
    }
}

#[derive(db::FromRow)]
struct Word {
    /// Its hash: whoever reads the table doesn't know the word.
    word: PasswordHash,
    /// Another one for each word that is set. It is no secret.
    mark: String,
}

async fn word_of(person: &Person) -> laravel::Result<Option<Word>> {
    words_of(person.id()).select(["word", "mark"]).first().await
}

/// Sets somebody's word. Whoever typed the one before is asked for this one.
pub async fn set(person: &str, word: &str) -> laravel::Result<()> {
    let hash = hash::make(word.to_owned()).await?;
    let mark = laravel::str::random(32);
    db::table("watchwords")
        .upsert(
            db::values! { person: person, word: hash.as_str(), mark: mark },
            ["person"],
            ["word", "mark"],
        )
        .await
        .map(drop)
}

/// The row of this person, found by the table's key. There is none where they have set no word.
fn words_of(user_id: &str) -> Builder {
    db::table("watchwords").filter(db::col("person").eq(user_id))
}
