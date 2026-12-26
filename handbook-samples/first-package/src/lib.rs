//! A list of links, kept in the admin.

use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::model::{create, model, update};
use laravel::prelude::*;
use otwdesign_admin::capability::EDITOR;
use otwdesign_admin::{
    Action, BulkAction, Column, Field, IntegerKey, Invalid, ListQuery, Listing, Notice, RegistersAdmin, Resource, Row,
    Values,
};

laravel::db::migrations!(fn migrations = "database/migrations");

/// What somebody has to be allowed to do to see and change the links.
const EDIT_LINKS: &str = "edit_links";

#[model(table = "links")]
struct Link {
    id: i64,
    title: String,
    address: String,
}

struct Links;

impl Resource for Links {
    fn slug(&self) -> &str {
        "links"
    }

    fn label(&self) -> &str {
        "Links"
    }

    fn noun(&self) -> (&str, &str) {
        ("link", "links")
    }

    fn capability(&self, _: Action<'_>) -> &str {
        EDIT_LINKS
    }

    fn columns(&self) -> Vec<Column> {
        vec![Column::new("title", "Title"), Column::new("address", "Address")]
    }

    async fn list(&self, _: &Request, query: &ListQuery) -> laravel::Result<Listing> {
        let page = Link::query()
            .order_by(Link::id.desc())
            .paginate(query.per_page)
            .page(query.page)
            .await?;
        let total = page.total();
        let rows = page
            .into_items()
            .into_iter()
            .map(|link| {
                Row::new(link.id)
                    .cell("title", link.title)
                    .cell("address", link.address)
            })
            .collect();

        Ok(Listing { rows, total })
    }

    fn creatable(&self) -> bool {
        true
    }

    fn editable(&self) -> bool {
        true
    }

    async fn fields(&self, _: &Request, _: Option<&str>) -> laravel::Result<Vec<Field>> {
        Ok(vec![
            Field::text("title", "Title").required().max(120),
            Field::text("address", "Address").required().max(500),
        ])
    }

    async fn find(&self, _: &Request, id: &str) -> laravel::Result<Option<Values>> {
        Ok(link(id)
            .await?
            .map(|link| Values::from([("title".to_owned(), link.title), ("address".to_owned(), link.address)])))
    }

    async fn create(&self, _: &Request, values: &Values) -> laravel::Result<Result<String, Invalid>> {
        if let Some(invalid) = refused(values) {
            return Ok(Err(invalid));
        }
        let link = create!(Link {
            title: values["title"].clone(),
            address: values["address"].clone()
        })
        .await?;

        Ok(Ok(link.id.to_string()))
    }

    async fn update(&self, _: &Request, id: &str, values: &Values) -> laravel::Result<Option<Result<(), Invalid>>> {
        let Some(mut link) = link(id).await? else {
            return Ok(None);
        };
        if let Some(invalid) = refused(values) {
            return Ok(Some(Err(invalid)));
        }
        update!(link {
            title: values["title"].clone(),
            address: values["address"].clone()
        })
        .await?;

        Ok(Some(Ok(())))
    }

    fn bulk_actions(&self) -> Vec<BulkAction> {
        vec![
            BulkAction::new("delete", "Delete permanently")
                .on_row()
                .confirm("Delete these links?"),
        ]
    }

    async fn bulk(&self, _: &Request, _: &str, ids: &[String]) -> laravel::Result<Notice> {
        let ids: Vec<i64> = ids.iter().filter_map(|id| i64::spelled(id)).collect();
        let deleted = Link::query().filter(Link::id.is_in(ids)).delete().await?;

        Ok(Notice::success(format!("Links deleted: {deleted}.")))
    }
}

async fn link(id: &str) -> laravel::Result<Option<Link>> {
    match i64::spelled(id) {
        Some(id) => Link::find(id).await,
        None => Ok(None),
    }
}

/// An address that begins with `javascript:` would run in the page of whoever clicks it.
fn refused(values: &Values) -> Option<Invalid> {
    let address = &values["address"];
    let is_a_page = address.starts_with("https://") || address.starts_with("http://");

    (!is_a_page).then(|| Invalid::field("address", "An address begins with https:// or http://."))
}

pub struct LinksServiceProvider;

impl ServiceProvider for LinksServiceProvider {
    fn register(&self, app: &mut Registrar) {
        app.migrations().add(migrations());
        app.admin().capability(EDIT_LINKS, "Edit links").roles([EDITOR]);
        app.admin().resource(Links).icon("book").order(30);
    }
}
