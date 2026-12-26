//! A form that keeps a picture of the library: whichever package that library is from.

use std::collections::BTreeMap;

use laravel::container::Registrar;
use laravel::model::{create, model, update};
use laravel::prelude::*;
use otwdesign_admin::capability::EDITOR;
use otwdesign_admin::{
    Access, Action, Column, Field, IntegerKey, Invalid, Library, ListQuery, Listing, RegistersAdmin, Resource, Row,
    Values,
};

const EDIT: &str = "edit_albums";

pub(crate) fn register(app: &mut Registrar) {
    app.admin().capability(EDIT, "Edit albums").roles([EDITOR]);
    app.admin().resource(Albums).order(46);
}

#[model(table = "albums")]
pub struct Album {
    pub id: i64,
    pub name: String,
    /// The library's record. It has no foreign key: the library may be any package's.
    pub cover_id: Option<i64>,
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
        let mut fields = vec![Field::text("name", "Name").required().max(80)];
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

            Values::from([("name".to_owned(), album.name), ("cover".to_owned(), cover)])
        }))
    }

    async fn create(&self, _: &Request, values: &Values) -> laravel::Result<Result<String, Invalid>> {
        let album = create!(Album {
            name: values["name"].clone(),
            cover_id: values.get("cover").and_then(|id| i64::spelled(id))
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
            cover_id: cover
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

/// The covers' addresses for a page of the site, all in one go. The ids of files that are gone are left out.
pub async fn addresses(albums: &[Album]) -> laravel::Result<BTreeMap<i64, String>> {
    let ids: Vec<i64> = albums.iter().filter_map(|album| album.cover_id).collect();
    let files = otwdesign_media::attachments(&ids).await?;

    Ok(files.into_iter().map(|(id, file)| (id, file.url)).collect())
}
