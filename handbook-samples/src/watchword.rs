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
            Some(_) => Ways::of([Way::new("word", "Your watchword", "Type your watchword.")]),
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

        Ok(hash::check(code, word).await.into())
    }
}

/// The word, as its hash: whoever reads the table doesn't know it.
async fn word_of(person: &Person) -> laravel::Result<Option<PasswordHash>> {
    words_of(person.id()).value("word").await
}

/// The row of this person, found by the table's key. There is none where they have set no word.
fn words_of(user_id: &str) -> Builder {
    db::table("watchwords").filter(db::col("person").eq(user_id))
}
