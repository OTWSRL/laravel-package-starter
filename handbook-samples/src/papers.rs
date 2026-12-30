//! A list whose records are files that people upload.

use laravel::container::Registrar;
use laravel::http::UploadedFile;
use laravel::model::{create, model};
use laravel::prelude::*;
use laravel::storage;
use otwdesign_admin::capability::EDITOR;
use otwdesign_admin::{
    Access, Action, AdminUser, Attachment, Column, IntegerKey, Invalid, ListQuery, Listing, RegistersAdmin, Resource,
    Row, Uploads,
};
use std::marker::PhantomData;

const ADD: &str = "add_papers";
const LARGEST: u64 = 5 * 1024 * 1024;

pub(crate) fn register<U: AdminUser>(app: &mut Registrar) {
    app.admin().capability(ADD, "Add papers").roles([EDITOR]);
    app.admin().resource(Papers::<U>(PhantomData)).order(47);
}

#[model(table = "papers")]
pub struct Paper {
    pub id: i64,
    pub name: String,
    /// Where it lies on the `public` disk.
    pub path: String,
}

pub struct Papers<U>(PhantomData<fn() -> U>);

impl<U: AdminUser> Resource for Papers<U> {
    fn slug(&self) -> &str {
        "papers"
    }

    fn label(&self) -> &str {
        "Papers"
    }

    fn capability(&self, _: Action<'_>) -> &str {
        ADD
    }

    fn columns(&self) -> Vec<Column> {
        vec![Column::new("name", "Name")]
    }

    fn grid(&self) -> bool {
        true
    }

    fn uploads(&self) -> Option<Uploads> {
        Some(Uploads::new(LARGEST).accept(["pdf"]))
    }

    async fn upload(&self, request: &Request, file: &UploadedFile) -> laravel::Result<Result<Row, Invalid>> {
        // The name and the type are a browser's word. What the file holds is what counts.
        if !file.bytes().await?.starts_with(b"%PDF-") {
            return Ok(Err(Invalid::form("This is no PDF.")));
        }
        // First the slow part. The name on the disk is made up, and never the one that was sent.
        let path = file
            .store_as("papers", format!("{}.pdf", laravel::str::random(24)))
            .disk("public")
            .await?;
        // Then who is sending, as they are now. The file may have taken minutes to arrive.
        let may = match Access::of(request) {
            Some(access) => access.now::<U>().await?.can(ADD).await?,
            None => false,
        };
        if !may {
            storage::disk("public")?.delete(&path).await?;
            laravel::abort!(403);
        }
        let name: String = file
            .client_name()
            .chars()
            .filter(|c| !c.is_control())
            .take(120)
            .collect();
        let paper = create!(Paper { name: name, path: path }).await?;

        row(paper).await.map(Ok)
    }

    async fn attachment(&self, _: &Request, id: &str) -> laravel::Result<Option<Attachment>> {
        let paper = match i64::spelled(id) {
            Some(id) => Paper::find(id).await?,
            None => None,
        };

        Ok(match paper {
            Some(paper) => Some(file(&paper).await?),
            None => None,
        })
    }

    async fn for_visitors(&self, ids: &[String]) -> laravel::Result<Vec<(String, Attachment)>> {
        let ids: Vec<i64> = ids.iter().filter_map(|id| i64::spelled(id)).collect();
        let mut files = Vec::new();
        for paper in Paper::query().filter(Paper::id.is_in(ids)).get().await? {
            files.push((paper.id.to_string(), file(&paper).await?));
        }

        Ok(files)
    }

    async fn list(&self, _: &Request, query: &ListQuery) -> laravel::Result<Listing> {
        let page = Paper::query()
            .order_by(Paper::id.desc())
            .paginate(query.per_page)
            .page(query.page)
            .await?;
        let total = page.total();
        let mut rows = Vec::new();
        for paper in page.into_items() {
            rows.push(row(paper).await?);
        }

        Ok(Listing { rows, total })
    }
}

async fn row(paper: Paper) -> laravel::Result<Row> {
    let file = file(&paper).await?;

    Ok(Row::new(paper.id).cell("name", paper.name).attachment(file))
}

async fn file(paper: &Paper) -> laravel::Result<Attachment> {
    let address = storage::disk("public")?.url(&paper.path).await?;

    Ok(Attachment::new(address, &paper.name, "application/pdf"))
}
