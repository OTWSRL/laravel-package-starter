//! A box with a picture, on the form of a post: the one that is shown where somebody shares the post. It is a file of the
//! site's library, whichever package that is.

use laravel::container::Registrar;
use laravel::db;
use laravel::prelude::*;
use laravel::view::View;
use otwdesign_admin::{Extension, Field, IntegerKey, Invalid, Library, Person, RegistersAdmin, Values};
use otwdesign_content::{Kind, find_published};

pub(crate) fn register(app: &mut Registrar) {
    app.admin().extend("posts", SharedPicture);

    app.views().namespace("sharing", laravel::embed!("resources/sharing"));
    app.routing().web(|route| {
        route.get("/shared/{slug}", shared);
    });
}

struct SharedPicture;

impl Extension for SharedPicture {
    fn id(&self) -> &str {
        "sharing"
    }

    fn title(&self) -> Option<&str> {
        Some("Sharing")
    }

    fn at_side(&self) -> bool {
        true
    }

    async fn fields(&self, _: &Request, _: Option<&str>) -> laravel::Result<Vec<Field>> {
        Ok(vec![
            Field::attachment("picture", "Picture for sharing")
                .pictures()
                .help("Shown beside a link to this post."),
        ])
    }

    /// The file's id, as text. The admin finds the file behind it.
    async fn load(&self, id: &str) -> laravel::Result<Values> {
        let picture = picture(id.parse()?).await?;
        let picture = picture.map(|id| ("picture".to_owned(), id.to_string()));

        Ok(picture.into_iter().collect())
    }

    /// Inside the transaction that saves the post.
    async fn save(&self, id: &str, values: &Values, _: &Person) -> laravel::Result<Result<(), Invalid>> {
        let Some(picture) = i64::spelled(&values["picture"]) else {
            return self.gone(&[id.to_owned()]).await.map(Ok);
        };
        let post: i64 = id.parse()?;
        db::table("shared_pictures")
            .upsert(
                db::values! { post_id: post, picture_id: picture },
                ["post_id"],
                ["picture_id"],
            )
            .await?;

        Ok(Ok(()))
    }

    /// Inside the transaction that deletes these posts for good.
    async fn gone(&self, ids: &[String]) -> laravel::Result<()> {
        let posts: Vec<i64> = ids.iter().filter_map(|id| i64::spelled(id)).collect();
        db::table("shared_pictures")
            .filter(db::col("post_id").is_in(posts))
            .delete()
            .await
            .map(drop)
    }
}

/// The id of the file that was chosen for a post.
async fn picture(post: i64) -> laravel::Result<Option<i64>> {
    db::table("shared_pictures")
        .filter(db::col("post_id").eq(post))
        .value("picture_id")
        .await
}

/// `GET /shared/{slug}`: a post that is on the site, with its picture in the head of the page.
async fn shared(Params(slug): Params<String>) -> laravel::Result<View> {
    let Some(post) = find_published(Kind::Post, &slug).await? else {
        laravel::abort!(404);
    };
    let picture = picture(post.id).await?;
    let files = Library::for_visitors(picture.as_slice()).await?;
    let picture = picture.and_then(|id| files.get(&id));

    Ok(view("sharing::post", data! { title => post.title, picture }))
}
