//! What a package can do with the others: posts, files, sign-in codes and mail.

use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::http::client;
use laravel::mail::SentMessage;
use laravel::prelude::*;
use laravel::view::View;
use otwdesign_admin::mail::whole_address;
use otwdesign_admin::{Field, Library};
use otwdesign_content::{DiscourageSearchEngines, Kind, discourages_search_engines, find_published, published};
use otwdesign_mailer::{Failure, Letter, RegistersMailer, Service, Settings, http};
use otwdesign_otp::{Channel, Message, RegistersOtp};
use serde::Serialize;
use serde_json::json;

pub fn service_provider() -> OthersServiceProvider {
    OthersServiceProvider
}

pub struct OthersServiceProvider;

impl ServiceProvider for OthersServiceProvider {
    fn register(&self, app: &mut Registrar) {
        app.views().namespace("others", laravel::embed!("resources/others"));
        app.routing().web(|route| {
            route.get("/latest", latest);
            route.get("/latest/{slug}", one);
        });
        app.routing().routes(|route| {
            // In no group, so that a proxy may keep it. Nothing but this line puts the header on it.
            route.get("/titles", titles).middleware(DiscourageSearchEngines);
            route.get("/latest.txt", sitemap);
        });
        app.otp().channel(Pager);
        app.mailer().service(Pigeons);
    }
}

#[derive(Serialize)]
struct Teaser {
    title: String,
    link: String,
    picture: Option<String>,
}

/// `GET /latest`: the ten newest posts, each with its picture.
async fn latest() -> laravel::Result<View> {
    let posts = published(Kind::Post).limit(10).in_brief().await?;
    let ids: Vec<i64> = posts.iter().filter_map(|post| post.featured_media).collect();
    let pictures = Library::for_visitors(&ids).await?;

    let mut teasers = Vec::new();
    for post in posts {
        let picture = post.featured_media.and_then(|id| pictures.get(&id));
        teasers.push(Teaser {
            title: post.title,
            link: route!(one, post.public_slug)?,
            picture: picture.map(|picture| picture.url.clone()),
        });
    }

    Ok(view("others::latest", data! { teasers }))
}

/// `GET /latest/{slug}`: one post.
async fn one(Params(slug): Params<String>) -> laravel::Result<View> {
    let Some(post) = find_published(Kind::Post, &slug).await? else {
        laravel::abort!(404);
    };

    Ok(view("others::post", data! { title => post.title, body => post.body }))
}

/// `GET /titles`: the titles of the ten newest posts, on a page without a session.
async fn titles() -> laravel::Result<View> {
    let posts = published(Kind::Post).limit(10).in_brief().await?;
    let titles: Vec<String> = posts.into_iter().map(|post| post.title).collect();

    Ok(view("others::titles", data! { titles }))
}

/// `GET /latest.txt`: a sitemap, one address in each line. There is none while search engines are discouraged.
async fn sitemap() -> laravel::Result<String> {
    if discourages_search_engines().await? {
        laravel::abort!(404);
    }
    let mut lines = String::new();
    for post in published(Kind::Post).limit(100).in_brief().await? {
        lines.push_str(&whole_address(&route!(one, post.public_slug)?));
        lines.push('\n');
    }

    Ok(lines)
}

/// A channel for sign-in codes: a pager.
pub struct Pager;

impl Channel for Pager {
    fn id(&self) -> &str {
        "pager"
    }

    fn label(&self) -> &str {
        "Pager"
    }

    fn asks_for(&self) -> Option<Field> {
        Some(Field::text("pager", "Pager number").max(20))
    }

    /// One number however it is typed, since the limits are counted by it. Or why it is none.
    fn address(&self, typed: &str) -> Result<String, String> {
        let digits: String = typed.chars().filter(char::is_ascii_digit).collect();

        (digits.len() == 7)
            .then_some(digits)
            .ok_or_else(|| "A pager's number has seven digits.".to_owned())
    }

    async fn send(&self, to: &str, message: &Message) -> laravel::Result<()> {
        client::post("https://pager.example/send")
            .json(json!({ "to": to, "text": message.text() }))
            .await?
            .ensure_successful()?;

        Ok(())
    }
}

/// A service that sends the site's mail.
pub struct Pigeons;

impl Service for Pigeons {
    fn id(&self) -> &str {
        "pigeons"
    }

    fn label(&self) -> &str {
        "Pigeon post"
    }

    fn fields(&self) -> Vec<Field> {
        vec![
            Field::text("loft", "Loft").required(),
            Field::password("whistle", "Whistle").required(),
        ]
    }

    async fn send(&self, settings: &Settings, letter: &Letter<'_>) -> Result<SentMessage, Failure> {
        let to: Vec<&str> = letter.recipients().map(|address| address.email()).collect();
        let request = http::client()
            .post("https://pigeons.example/fly")
            .token(settings.get("whistle"))
            .json(json!({ "from": settings.get("loft"), "to": to, "says": letter.text() }));
        letter.handing_over();
        let answer = http::ask("Pigeon post", request)
            .await?
            .accepted(|said| said["reason"].as_str().map(Into::into))?;

        Ok(SentMessage::new(answer["bird"].as_str().unwrap_or_default()))
    }
}
