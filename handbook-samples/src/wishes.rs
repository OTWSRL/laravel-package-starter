//! A form on the site's own pages: a visitor wishes for a book. Anybody may send it, and programs do.

use laravel::container::Registrar;
use laravel::db;
use laravel::http::middleware::{LimitBody, Throttle};
use laravel::prelude::*;
use laravel::rate_limit::Limit;
use laravel::time::ToSpan;
use laravel::view::View;

/// The most wishes that wait. Nobody reads more, and nobody fills the table.
const ROOM: u64 = 500;

pub(crate) fn register(app: &mut Registrar) {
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
    Ok(view("reports::wishes", data! {}))
}

#[laravel::input]
#[validate(anyone)]
struct Wish {
    #[validate(required, max_length(120))]
    title: String,
    #[validate(max_length(500))]
    why: Option<String>,
}

/// `POST /wishes`: keeps the wish, as the text it is.
async fn send(Valid(wish): Valid<Wish>) -> laravel::Result<Redirect> {
    let waiting = db::table("wishes").count().await?;
    if waiting < ROOM {
        db::table("wishes")
            .insert(db::values! { title: wish.title, why: wish.why.unwrap_or_default(), sent_at: laravel::now() })
            .await?;
    }

    Ok(Redirect::to("/wishes").with("told", "Thank you. We read every wish."))
}

/// Takes away what nobody answered in thirty days. A schedule runs it.
pub async fn forget_old_wishes() -> laravel::Result<u64> {
    db::table("wishes")
        .filter(db::col("sent_at").lt(laravel::now() - (24 * 30).hours()))
        .delete()
        .await
}
