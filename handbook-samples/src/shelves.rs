//! A list whose form stands beside it, for records of one or two short fields.

use std::collections::HashMap;
use std::marker::PhantomData;

use laravel::container::Registrar;
use laravel::db;
use laravel::model::{create, model, update};
use laravel::prelude::*;
use laravel::task;
use otwdesign_admin::capability::EDITOR;
use otwdesign_admin::{
    Action, AdminUser, BulkAction, Column, Field, IntegerKey, Invalid, ListQuery, Listing, Notice, RegistersAdmin,
    Resource, Row, TreePage, Values,
};

use crate::{TAKES, access};

pub(crate) const MANAGE: &str = "manage_shelves";

pub(crate) fn register<U: AdminUser>(app: &mut Registrar) {
    let admin = app.admin();
    admin.capability(MANAGE, "Manage shelves").roles([EDITOR]);
    admin.resource(Shelves::<U>(PhantomData)).under("books").order(2);
}

#[model(table = "shelves")]
pub(crate) struct Shelf {
    pub(crate) id: i64,
    pub(crate) name: String,
    pub(crate) parent_id: Option<i64>,
}

struct Shelves<U>(PhantomData<fn() -> U>);

impl<U: AdminUser> Resource for Shelves<U> {
    fn slug(&self) -> &str {
        "shelves"
    }

    fn label(&self) -> &str {
        "Shelves"
    }

    fn noun(&self) -> (&str, &str) {
        ("shelf", "shelves")
    }

    fn capability(&self, _: Action<'_>) -> &str {
        MANAGE
    }

    fn columns(&self) -> Vec<Column> {
        vec![Column::new("name", "Name")]
    }

    async fn list(&self, _: &Request, query: &ListQuery) -> laravel::Result<Listing> {
        // The key of every shelf and of the one it stands in, by the names.
        let keys: Vec<(i64, Option<i64>)> = db::table("shelves")
            .select(["id", "parent_id"])
            .order_by(Shelf::name.asc())
            .order_by(Shelf::id.asc())
            .get()
            .await?;
        let page = TreePage::of(keys, query);
        // The rest is read for this page alone.
        let shelves = Shelf::query().filter(Shelf::id.is_in(page.ids())).get().await?;
        let names: HashMap<i64, String> = shelves.into_iter().map(|shelf| (shelf.id, shelf.name)).collect();

        Ok(page.listing(|id| Some(Row::new(id).cell("name", names.get(&id)?))))
    }

    fn creatable(&self) -> bool {
        true
    }

    fn editable(&self) -> bool {
        true
    }

    fn adds_beside_list(&self) -> bool {
        true
    }

    async fn fields(&self, _: &Request, _: Option<&str>) -> laravel::Result<Vec<Field>> {
        // The first hundred shelves at the top. A list that can grow longer takes a lookup, on a screen of its own.
        let tops = Shelf::query()
            .filter(Shelf::parent_id.is_null())
            .order_by(Shelf::name.asc())
            .limit(100)
            .get()
            .await?;
        let tops = tops.into_iter().map(|shelf| (shelf.id.to_string(), shelf.name));

        Ok(vec![
            Field::text("name", "Name").required().max(80),
            Field::select("parent", "Stands in", tops),
        ])
    }

    async fn find(&self, _: &Request, id: &str) -> laravel::Result<Option<Values>> {
        let Some(id) = i64::spelled(id) else {
            return Ok(None);
        };

        Ok(Shelf::find(id).await?.map(|shelf| {
            Values::from([
                ("name".to_owned(), shelf.name),
                (
                    "parent".to_owned(),
                    shelf.parent_id.map(|id| id.to_string()).unwrap_or_default(),
                ),
            ])
        }))
    }

    async fn create(&self, _: &Request, values: &Values) -> laravel::Result<Result<String, Invalid>> {
        if taken(&values["name"], None).await? {
            return Ok(Err(Invalid::field("name", "There is a shelf with this name already.")));
        }
        let shelf = create!(Shelf {
            name: values["name"].clone(),
            parent_id: i64::spelled(&values["parent"])
        })
        .await?;

        Ok(Ok(shelf.id.to_string()))
    }

    async fn update(&self, _: &Request, id: &str, values: &Values) -> laravel::Result<Option<Result<(), Invalid>>> {
        let Some(id) = i64::spelled(id) else {
            return Ok(None);
        };
        let Some(mut shelf) = Shelf::find(id).await? else {
            return Ok(None);
        };
        if taken(&values["name"], Some(id)).await? {
            return Ok(Some(Err(Invalid::field(
                "name",
                "There is a shelf with this name already.",
            ))));
        }
        let parent = i64::spelled(&values["parent"]);
        if let Some(why) = misplaced(id, parent).await? {
            return Ok(Some(Err(Invalid::field("parent", why))));
        }
        update!(shelf {
            name: values["name"].clone(),
            parent_id: parent
        })
        .await?;

        Ok(Some(Ok(())))
    }

    fn bulk_actions(&self) -> Vec<BulkAction> {
        vec![
            BulkAction::new("delete", "Delete")
                .on_row()
                .confirm("Delete these shelves?"),
        ]
    }

    async fn bulk(&self, request: &Request, _: &str, ids: &[String]) -> laravel::Result<Notice> {
        let access = access(request)?;
        let ids: Vec<i64> = ids.iter().filter_map(|id| i64::spelled(id)).collect();
        // A task of its own goes to its end when the browser has left meanwhile.
        let deleted = task::spawn(async move {
            let made = access.made_within(TAKES, async |_| {
                // Hold the shelves first, always in the same order. Somebody else may have one, and then this waits.
                let held = Shelf::query().filter(Shelf::id.is_in(ids)).lock_for_update();
                let held = held.order_by(Shelf::id.asc()).get().await?;
                // Then ask who this is now. Meanwhile somebody may have taken the role away.
                if !access.now::<U>().await?.can(MANAGE).await? {
                    laravel::abort!(403);
                }

                deleted(held.iter().map(|shelf| shelf.id).collect()).await
            });
            made.await?.said(|_, _| ())
        })
        .await??;

        Ok(Notice::success(format!("Shelves deleted: {deleted}.")))
    }
}

/// Deletes shelves for a command. Nobody is signed in there, so nobody's role is asked for.
pub async fn take_down(ids: Vec<i64>) -> laravel::Result<u64> {
    db::transaction(async |_| deleted(ids).await).await
}

/// Deletes these shelves and takes the books off them. What stood inside one of them moves to the top. Call it inside a
/// transaction: all of it happens, or nothing.
async fn deleted(ids: Vec<i64>) -> laravel::Result<u64> {
    Shelf::query()
        .filter(Shelf::parent_id.is_in(ids.clone()))
        .update()
        .parent_id(None::<i64>)
        .await?;
    db::table("book_shelf")
        .filter(db::col("shelf_id").is_in(ids.clone()))
        .delete()
        .await?;

    Shelf::query().filter(Shelf::id.is_in(ids)).delete().await
}

/// Why the shelf `id` can't stand inside `parent`. The tree on a book's form has the shelves at the top and those right
/// inside them, and would leave out any other.
async fn misplaced(id: i64, parent: Option<i64>) -> laravel::Result<Option<&'static str>> {
    let Some(parent) = parent else {
        return Ok(None);
    };
    if parent == id {
        return Ok(Some("A shelf can't stand inside itself."));
    }
    let has_others = Shelf::query().filter(Shelf::parent_id.eq(id)).exists().await?;

    Ok(has_others.then_some("There are shelves inside this one, so it can only stand at the top."))
}

/// Whether another shelf than `own` has this name.
async fn taken(name: &str, own: Option<i64>) -> laravel::Result<bool> {
    let mut same = Shelf::query().filter(Shelf::name.eq(name));
    if let Some(own) = own {
        same = same.filter(Shelf::id.ne(own));
    }

    same.exists().await
}
