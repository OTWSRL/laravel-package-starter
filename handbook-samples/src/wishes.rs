//! A form on the site's own pages: a visitor wishes for a book. Anybody may send it, and programs do.

use laravel::console::command;
use laravel::container::Registrar;
use laravel::http::middleware::{LimitBody, Throttle};
use laravel::mail::Message;
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::time::ToSpan;
use laravel::view::View;
use laravel::{cache, db, mail};

/// The most wishes that wait. Nobody reads more, and nobody fills the table.
const ROOM: u64 = 500;

pub(crate) fn register(app: &mut Registrar) {
    // Three o'clock UTC. Nobody minds which hour of the night it is here.
    app.schedule().command("wishes:forget").daily_at("03:00");
    app.routing().web(|route| {
        route.get("/wishes", form);
        route
            .post("/wishes", send)
            .middleware(LimitBody::bytes(16 * 1024))
            .middleware(Throttle::per_minute(3).and(Limit::per_day(20)).bucket("wishes"));
    });
}

/// `GET /wishes`: the form.
async fn form() -> laravel::Result<View> {
    let waiting = how_many().await?;

    Ok(view("reports::wishes", data! { waiting }))
}

/// How many wishes wait, as they were counted within the last minute.
async fn how_many() -> laravel::Result<u64> {
    // The database's name in it: a site may have one for each customer, and all of them share this cache.
    let key = format!("wishes.waiting:{}", db::manager().default_connection_name());
    cache::remember(&key, 1.minutes(), async || db::table("wishes").count().await).await
}

#[laravel::input]
#[validate(anyone)]
struct Wish {
    #[validate(required, max_length(120))]
    title: String,
    #[validate(max_length(500))]
    why: Option<String>,
    #[validate(email, max_length(190))]
    email: Option<String>,
}

/// `POST /wishes`: keeps the wish, as the text it is.
async fn send(Valid(wish): Valid<Wish>) -> laravel::Result<Redirect> {
    let waiting = db::table("wishes").count().await?;
    if waiting < ROOM {
        db::table("wishes")
            .insert(db::values! { title: wish.title, why: wish.why.unwrap_or_default(), sent_at: laravel::now() })
            .await?;
        if let Some(address) = &wish.email {
            thank(address).await?;
        }
    }

    Ok(Redirect::to("/wishes").with("told", "Thank you. We read every wish."))
}

/// Writes to the address that a visitor typed. It may be somebody else's, so nobody gets more than two of these a day, and
/// none of the visitor's words are in it.
async fn thank(address: &str) -> laravel::Result<()> {
    let key = format!("wishes.mail:{}", address.to_lowercase());
    if rate_limit::attempt(&key, Limit::per_day(2)).await?.is_err() {
        return Ok(());
    }
    let letter = Message::new()
        .subject("Your wish")
        .text("Thank you for your wish. We read every one.");
    mail::to(address).queue(letter).await?;

    Ok(())
}

/// Take away what nobody answered in thirty days.
#[command("wishes:forget")]
async fn forget_old_wishes(
    /// The database connection to do it at, where the site has several.
    #[arg(long)]
    database: Option<String>,
) -> laravel::Result<()> {
    let connection = database.unwrap_or_else(|| db::manager().default_connection_name());

    db::using_connection(connection, async {
        db::table("wishes")
            .filter(db::col("sent_at").lt(laravel::now() - (24 * 30).hours()))
            .delete()
            .await
            .map(drop)
    })
    .await
}
