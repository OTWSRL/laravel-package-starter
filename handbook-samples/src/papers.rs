//! A list whose records are files that people upload.

use laravel::container::Registrar;
use laravel::http::UploadedFile;
use laravel::model::{create, model};
use laravel::prelude::*;
use laravel::{storage, task};
use otwdesign_admin::capability::EDITOR;
use otwdesign_admin::{
    Access, Action, AdminUser, Attachment, BulkAction, Column, IntegerKey, Invalid, ListQuery, Listing, Notice,
    RegistersAdmin, Resource, Row, Unmade, Uploads,
};
use std::marker::PhantomData;

use crate::{TAKES, access};

const MANAGE: &str = "manage_papers";
const LARGEST: u64 = 5 * 1024 * 1024;

pub(crate) fn register<U: AdminUser>(app: &mut Registrar) {
    app.admin().capability(MANAGE, "Manage papers").roles([EDITOR]);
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
        MANAGE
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
            Some(access) => access.now::<U>().await?.can(MANAGE).await?,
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

    fn bulk_actions(&self) -> Vec<BulkAction> {
        vec![
            BulkAction::new("delete", "Delete")
                .on_row()
                .confirm("Delete these papers?"),
        ]
    }

    /// Each paper is a change of its own, because its file goes right behind it.
    async fn bulk(&self, request: &Request, _: &str, ids: &[String]) -> laravel::Result<Notice> {
        let access = access(request)?;
        let ids: Vec<i64> = ids.iter().filter_map(|id| i64::spelled(id)).collect();
        let deleted = task::spawn(async move {
            let mut deleted = 0;
            for id in ids {
                match delete::<U>(&access, id).await {
                    Ok(was_there) => deleted += u32::from(was_there),
                    Err(error) => return Err(stopped(error, deleted)),
                }
            }

            Ok(deleted)
        })
        .await??;

        Ok(Notice::success(format!("Papers deleted: {deleted}.")))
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

/// Deletes a paper and then its file. Says whether there was one.
async fn delete<U: AdminUser>(access: &Access, id: i64) -> laravel::Result<bool> {
    let made = access.tried_within(TAKES, async |_| {
        let held = Paper::query().filter(Paper::id.eq(id)).lock_for_update();
        let Some(paper) = held.first().await? else {
            return Ok(None);
        };
        // This may have waited, and somebody may have taken the role away meanwhile.
        if !access.now::<U>().await?.can(MANAGE).await? {
            laravel::abort!(403);
        }
        Paper::query().filter(Paper::id.eq(id)).delete().await?;

        Ok(Some(paper.path))
    });
    // The file goes behind the change, and stays when nobody knows whether the record is gone.
    let Some(path) = made.await?.said(|_, _| ())? else {
        return Ok(false);
    };
    storage::disk("public")?.delete(&path).await?;

    Ok(true)
}

/// What the page says when `error` came after so many papers were `deleted`.
fn stopped(error: laravel::Error, deleted: u32) -> laravel::Error {
    let Some(why) = Unmade::of(&error) else {
        return error;
    };
    let words = match why {
        Unmade::NotKnown => format!(
            "Papers deleted: {deleted}. The database did not say whether one more is gone. Look at the list before you \
             send it again."
        ),
        _ if deleted > 0 => format!("Papers deleted: {deleted}. The others are still there: send it again."),
        // Nothing was changed, and the page says that by itself.
        _ => return error,
    };

    // The page has the words. The log has what ended it as well.
    why.said(words)
        .context(format!("Papers: a deletion ended with: {error}"))
}

async fn row(paper: Paper) -> laravel::Result<Row> {
    let file = file(&paper).await?;

    Ok(Row::new(paper.id).cell("name", paper.name).attachment(file))
}

async fn file(paper: &Paper) -> laravel::Result<Attachment> {
    let address = storage::disk("public")?.url(&paper.path).await?;

    Ok(Attachment::new(address, &paper.name, "application/pdf"))
}
