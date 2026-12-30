//! A form that keeps a picture of the library, and the page that shows it to visitors: whichever package that library is
//! from.

use laravel::container::Registrar;
use laravel::model::{create, model, update};
use laravel::prelude::*;
use laravel::view::View;
use otwdesign_admin::capability::EDITOR;
use otwdesign_admin::{
    Access, Action, Column, Field, IntegerKey, Invalid, Library, ListQuery, Listing, RegistersAdmin, Resource, Row,
    Values,
};

const EDIT: &str = "edit_albums";

pub(crate) fn register(app: &mut Registrar) {
    app.admin().capability(EDIT, "Edit albums").roles([EDITOR]);
    app.admin().resource(Albums).order(46);
    app.views().namespace("covers", laravel::embed!("resources/covers"));
    app.routing().web(|route| {
        route.get("/albums/{id}", show);
    });
}

#[model(table = "albums")]
pub struct Album {
    pub id: i64,
    pub name: String,
    /// The library's record. It has no foreign key: the library may be any package's.
    pub cover_id: Option<i64>,
    pub on_site: bool,
}

pub struct Albums;

impl Resource for Albums {
    fn slug(&self) -> &str {
        "albums"
    }

    fn label(&self) -> &str {
        "Albums"
    }

    fn capability(&self, _: Action<'_>) -> &str {
        EDIT
    }

    fn columns(&self) -> Vec<Column> {
        vec![Column::new("name", "Name")]
    }

    async fn list(&self, _: &Request, query: &ListQuery) -> laravel::Result<Listing> {
        let page = Album::query()
            .order_by(Album::id.desc())
            .paginate(query.per_page)
            .page(query.page)
            .await?;
        let total = page.total();
        let rows = page
            .into_items()
            .into_iter()
            .map(|album| Row::new(album.id).cell("name", album.name));

        Ok(Listing {
            rows: rows.collect(),
            total,
        })
    }

    fn creatable(&self) -> bool {
        true
    }

    fn editable(&self) -> bool {
        true
    }

    async fn fields(&self, request: &Request, id: Option<&str>) -> laravel::Result<Vec<Field>> {
        let mut fields = vec![
            Field::text("name", "Name").required().max(80),
            Field::checkbox("on_site", "Show it on the site"),
        ];
        // `None` where there is no library, or this person may not see it. Then the form has no such field.
        if let Some(access) = Access::of(request)
            && let Some(library) = Library::of(&access).await?
        {
            let mut cover = Field::attachment("cover", "Cover").pictures();
            if let Some(id) = held(id).await?
                && let Some(file) = library.attachment(request, &id.to_string()).await?
            {
                cover = cover.shows(file);
            }
            fields.push(cover);
        }

        Ok(fields)
    }

    async fn find(&self, _: &Request, id: &str) -> laravel::Result<Option<Values>> {
        Ok(album(id).await?.map(|album| {
            let cover = album.cover_id.map(|id| id.to_string()).unwrap_or_default();

            Values::from([
                ("name".to_owned(), album.name),
                ("on_site".to_owned(), u8::from(album.on_site).to_string()),
                ("cover".to_owned(), cover),
            ])
        }))
    }

    async fn create(&self, _: &Request, values: &Values) -> laravel::Result<Result<String, Invalid>> {
        let album = create!(Album {
            name: values["name"].clone(),
            cover_id: values.get("cover").and_then(|id| i64::spelled(id)),
            on_site: values["on_site"] == "1"
        })
        .await?;

        Ok(Ok(album.id.to_string()))
    }

    async fn update(&self, _: &Request, id: &str, values: &Values) -> laravel::Result<Option<Result<(), Invalid>>> {
        let Some(mut album) = album(id).await? else {
            return Ok(None);
        };
        // No entry: this person's form had no such field, and the cover stays.
        let cover = match values.get("cover") {
            Some(id) => i64::spelled(id),
            None => album.cover_id,
        };
        update!(album {
            name: values["name"].clone(),
            cover_id: cover,
            on_site: values["on_site"] == "1"
        })
        .await?;

        Ok(Some(Ok(())))
    }
}

async fn album(id: &str) -> laravel::Result<Option<Album>> {
    match i64::spelled(id) {
        Some(id) => Album::find(id).await,
        None => Ok(None),
    }
}

/// The cover that the record on the form has now.
async fn held(id: Option<&str>) -> laravel::Result<Option<i64>> {
    Ok(album(id.unwrap_or_default()).await?.and_then(|album| album.cover_id))
}

/// `GET /albums/{id}`: an album that is on the site, with its cover.
async fn show(Params(id): Params<i64>) -> laravel::Result<View> {
    let on_site = Album::query().filter(Album::id.eq(id)).filter(Album::on_site.eq(true));
    let Some(album) = on_site.first().await? else {
        laravel::abort!(404);
    };
    // The cover's id is the album's, and never one that a request brings.
    let covers = Library::for_visitors(album.cover_id.as_slice()).await?;
    let cover = album.cover_id.and_then(|id| covers.get(&id));

    Ok(view("covers::album", data! { name => album.name, cover }))
}
