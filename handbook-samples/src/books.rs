//! A list with all its controls, and a form with most kinds of field.

use std::marker::PhantomData;

use laravel::container::Registrar;
use laravel::db;
use laravel::event::Event;
use laravel::model::{Deleted, create, model, update};
use laravel::prelude::*;
use laravel::task;
use otwdesign_admin::capability::EDITOR;
use otwdesign_admin::{
    Action, AdminUser, Belongings, Boxes, BulkAction, Column, Field, Filter, Given, IntegerKey, Invalid, ListQuery,
    Listing, Notice, Person, Piece, RegistersAdmin, Resource, Row, Values, View, When, authorize, look_in_turn,
    searched,
};

use crate::shelves::Shelf;
use crate::{TAKES, access};

pub(crate) const EDIT: &str = "edit_books";

pub(crate) fn register<U: AdminUser>(app: &mut Registrar) {
    let admin = app.admin();
    admin.capability(EDIT, "Edit books").roles([EDITOR]);
    admin.resource(Books::<U>(PhantomData)).icon("book").order(40);
    admin.belongings(Owned);
    admin.routes(|route| {
        route.get("/book-tags", tags);
    });
    app.events().listen_at_dispatch(is_gone::<U>).listen(is_gone::<U>);
}

#[model(table = "books")]
pub struct Book {
    pub id: i64,
    pub title: String,
    pub author: String,
    pub year: i32,
    pub format: String,
    pub address: Option<String>,
    pub tags: String,
    pub owner_id: Option<i64>,
}

pub struct Books<U>(PhantomData<fn() -> U>);

impl<U: AdminUser> Resource for Books<U> {
    fn slug(&self) -> &str {
        "books"
    }

    fn label(&self) -> &str {
        "Books"
    }

    fn noun(&self) -> (&str, &str) {
        ("book", "books")
    }

    fn capability(&self, _: Action<'_>) -> &str {
        EDIT
    }

    fn columns(&self) -> Vec<Column> {
        vec![
            Column::new("title", "Title").sortable(),
            Column::new("author", "Author").sortable(),
            Column::new("year", "Year").sortable().highest_first().numeric(),
        ]
    }

    fn searchable(&self) -> bool {
        true
    }

    fn per_page(&self) -> u64 {
        50
    }

    async fn views(&self, _: &Request) -> laravel::Result<Vec<View>> {
        let files = Book::query().filter(Book::format.eq("file")).count().await?;

        Ok(vec![
            View::new("paper", "On paper"),
            View::new("file", "Files").count(files),
        ])
    }

    async fn filters(&self, _: &Request) -> laravel::Result<Vec<Filter>> {
        let shelves = Shelf::query().order_by(Shelf::name.asc()).limit(200).get().await?;
        let shelves = shelves.into_iter().map(|shelf| (shelf.id.to_string(), shelf.name));

        Ok(vec![Filter::new("shelf", "All shelves", shelves)])
    }

    async fn list(&self, request: &Request, query: &ListQuery) -> laravel::Result<Listing> {
        look_in_turn(request, listed(query.clone())).await
    }

    fn creatable(&self) -> bool {
        true
    }

    fn editable(&self) -> bool {
        true
    }

    /// Other packages may have a box on the form. Each change below ends with a line for them.
    fn extendable(&self) -> bool {
        true
    }

    async fn fields(&self, request: &Request, id: Option<&str>) -> laravel::Result<Vec<Field>> {
        let book = match id.and_then(i64::spelled) {
            Some(id) => Book::find(id).await?,
            None => None,
        };
        let owners = owners::<U>(book.and_then(|book| book.owner_id), searched(request, "owner")).await?;

        Ok(vec![
            Field::text("title", "Title").required().max(120),
            Field::text("author", "Author").required().max(120),
            Field::number("year", "Year")
                .between(1, 9999)
                .help("Leave it empty when nobody knows."),
            Field::select("format", "Format", [("paper", "On paper"), ("file", "A file")])
                .required()
                .initial("paper"),
            Field::text("address", "Address of the file")
                .required()
                .max(200)
                .when(When::is("format", "file")),
            Field::checklist("shelves", "Shelves", tree().await?).adds("shelves", "name", Some("parent")),
            Field::tags("tags", "Tags", "book-tags", 10).max(40),
            Field::lookup("owner", "Belongs to", owners),
        ])
    }

    async fn allows_choice(&self, _: &Request, _: Option<&str>, key: &str, value: &str) -> laravel::Result<bool> {
        let Some(owner) = <U::Key as IntegerKey>::spelled(value) else {
            return Ok(false);
        };

        Ok(key == "owner" && U::admin_users().filter(U::META.key.eq(owner)).exists().await?)
    }

    async fn find(&self, _: &Request, id: &str) -> laravel::Result<Option<Values>> {
        let Some(id) = i64::spelled(id) else {
            return Ok(None);
        };
        let Some(book) = Book::find(id).await? else {
            return Ok(None);
        };
        let shelves = shelves_of(id).await?;

        Ok(Some(Values::from([
            ("title".to_owned(), book.title),
            ("author".to_owned(), book.author),
            (
                "year".to_owned(),
                if book.year == 0 {
                    String::new()
                } else {
                    book.year.to_string()
                },
            ),
            ("format".to_owned(), book.format),
            ("address".to_owned(), book.address.unwrap_or_default()),
            ("shelves".to_owned(), shelves),
            ("tags".to_owned(), book.tags),
            (
                "owner".to_owned(),
                book.owner_id.map(|id| id.to_string()).unwrap_or_default(),
            ),
        ])))
    }

    async fn create(&self, request: &Request, values: &Values) -> laravel::Result<Result<String, Invalid>> {
        let boxes = Boxes::of(request);
        let (access, values) = (access(request)?, values.clone());

        // A task of its own goes to its end when the browser has left meanwhile.
        let id = task::spawn(async move {
            let added = access.made_within(TAKES, async |_| {
                // There is no row to hold yet. But this may have waited for its turn, so ask who it is now.
                if !access.now::<U>().await?.can(EDIT).await? {
                    laravel::abort!(403);
                }
                let book = create!(Book {
                    title: values["title"].clone(),
                    author: values["author"].clone(),
                    year: year(&values),
                    format: values["format"].clone(),
                    address: values.get("address").cloned(),
                    tags: values["tags"].clone(),
                    owner_id: i64::spelled(&values["owner"])
                })
                .await?;
                put_on(book.id, numbers(&values["shelves"])).await?;
                boxes.save(book.id).await?;

                Ok(book.id)
            });
            added.await?.said(|_, _| ())
        })
        .await??;

        Ok(Ok(id.to_string()))
    }

    async fn update(
        &self,
        request: &Request,
        id: &str,
        values: &Values,
    ) -> laravel::Result<Option<Result<(), Invalid>>> {
        let Some(id) = i64::spelled(id) else {
            return Ok(None);
        };
        let boxes = Boxes::of(request);
        let (access, values) = (access(request)?, values.clone());

        task::spawn(async move {
            let saved = access.made_within(TAKES, async |_| {
                // Hold the book first. Somebody else may have it, and then this waits.
                let held = Book::query().filter(Book::id.eq(id)).lock_for_update();
                let Some(mut book) = held.first().await? else {
                    return Ok(None);
                };
                // Then ask who this is now. Meanwhile somebody may have taken the role away.
                if !access.now::<U>().await?.can(EDIT).await? {
                    laravel::abort!(403);
                }
                update!(book {
                    title: values["title"].clone(),
                    author: values["author"].clone(),
                    year: year(&values),
                    format: values["format"].clone(),
                    // A field that didn't show has no entry in `values`, and typing "file" again finds the address.
                    address: values.get("address").cloned().or(book.address.clone()),
                    tags: values["tags"].clone(),
                    owner_id: i64::spelled(&values["owner"])
                })
                .await?;
                put_on(id, numbers(&values["shelves"])).await?;
                boxes.save(id).await?;

                Ok(Some(Ok(())))
            });
            saved.await?.said(|_, _| ())
        })
        .await?
    }

    fn bulk_actions(&self) -> Vec<BulkAction> {
        vec![
            BulkAction::new("shelve", "Put on a shelf").on_row().plain(),
            BulkAction::new("delete", "Delete")
                .on_row()
                .confirm("Delete these books?"),
        ]
    }

    fn page_of(&self, action: &str) -> Option<&str> {
        (action == "shelve").then_some("shelve-books")
    }

    async fn bulk(&self, request: &Request, action: &str, ids: &[String]) -> laravel::Result<Notice> {
        // "Put on a shelf" comes here from a list that was open before it had its page, or from a script.
        if action != "delete" {
            return Ok(Notice::error(
                "No book was put on a shelf. Choose it once more, and then the shelf.",
            ));
        }
        let access = access(request)?;
        let ids: Vec<i64> = ids.iter().filter_map(|id| i64::spelled(id)).collect();
        let deleted = task::spawn(async move {
            let made = access.made_within(TAKES, async |_| {
                // Hold the books first, always in the same order. Whoever saves one at this moment is through by now, or
                // waits and finds no book.
                let held = Book::query().filter(Book::id.is_in(ids)).lock_for_update();
                let held = held.order_by(Book::id.asc()).get().await?;
                // Then ask who this is now. Meanwhile somebody may have taken the role away.
                if !access.now::<U>().await?.can(EDIT).await? {
                    laravel::abort!(403);
                }
                let ids: Vec<i64> = held.iter().map(|book| book.id).collect();
                Boxes::gone("books", &ids).await?;
                for table in ["book_shelf", "loans"] {
                    db::table(table)
                        .filter(db::col("book_id").is_in(ids.clone()))
                        .delete()
                        .await?;
                }

                Book::query().filter(Book::id.is_in(ids)).delete().await
            });
            made.await?.said(|_, _| ())
        })
        .await??;

        Ok(Notice::success(format!("Books deleted: {deleted}.")))
    }
}

/// The admin has judged it: digits from 1 to 9999, or empty. 0 is a book whose year nobody knows.
fn year(values: &Values) -> i32 {
    values["year"].parse().unwrap_or(0)
}

/// The books that belong to somebody, for the page that asks what becomes of them when that user is deleted.
struct Owned;

impl Belongings for Owned {
    fn id(&self) -> &str {
        "books"
    }

    async fn of(&self, users: &[String]) -> laravel::Result<Vec<String>> {
        let users: Vec<i64> = users.iter().filter_map(|id| i64::spelled(id)).collect();

        Ok(match Book::query().filter(Book::owner_id.is_in(users)).count().await? {
            0 => vec![],
            1 => vec!["1 book".to_owned()],
            many => vec![format!("{many} books")],
        })
    }

    async fn give(&self, from: &str, to: &Person, piece: &Piece) -> laravel::Result<Given> {
        let (from, to): (i64, i64) = (from.parse()?, to.id().parse()?);
        let behind: i64 = piece.behind().unwrap_or("0").parse()?;
        // The next of theirs in the order of the keys, and then the change by those keys.
        let ids: Vec<i64> = Book::query()
            .filter(Book::owner_id.eq(from) & Book::id.gt(behind))
            .order_by(Book::id.asc())
            .limit(piece.at_most() as u64)
            .pluck(Book::id)
            .await?;
        let theirs = Book::query().filter(Book::id.is_in(ids.clone()) & Book::owner_id.eq(from));
        let given = update!(theirs { owner_id: to }).await?;

        Ok(piece.given(given, &ids))
    }
}

/// The books of an account that is deleted stay, and are nobody's from then on. A database may give the number to the next
/// account. It runs in the transaction that deletes the account, and once more when that is through, for a book that was
/// given to it meanwhile.
async fn is_gone<U: AdminUser>(event: Event<Deleted<U>>) -> laravel::Result<()> {
    if let Some(id) = i64::spelled(&event.model.auth_id().to_string()) {
        Book::query()
            .filter(Book::owner_id.eq(id))
            .update()
            .owner_id(None::<i64>)
            .await?;
    }

    Ok(())
}

/// One page of the books. It takes the question with it, because it may go on after its request has ended.
async fn listed(query: ListQuery) -> laravel::Result<Listing> {
    let mut books = Book::query();
    if let Some(format) = &query.view {
        books = books.filter(Book::format.eq(format));
    }
    if let Some(shelf) = query.filters.get("shelf").and_then(|id| i64::spelled(id)) {
        let on_it = db::table("book_shelf")
            .filter(db::col("shelf_id").eq(shelf))
            .select(["book_id"]);
        books = books.filter(Book::id.is_in(on_it));
    }
    if let Some(search) = &query.search {
        books = books.filter(Book::title.contains(search) | Book::author.contains(search));
    }
    books = match query.sort.as_ref().map(|sort| (sort.column.as_str(), sort.descending)) {
        Some(("title", false)) => books.order_by(Book::title.asc()),
        Some(("title", true)) => books.order_by(Book::title.desc()),
        Some(("author", false)) => books.order_by(Book::author.asc()),
        Some(("author", true)) => books.order_by(Book::author.desc()),
        Some(("year", false)) => books.order_by(Book::year.asc()),
        Some(("year", true)) => books.order_by(Book::year.desc()),
        _ => books,
    };
    // Last by the key: two books of one year would else change places from page to page.
    let page = books
        .order_by(Book::id.desc())
        .paginate(query.per_page)
        .page(query.page)
        .await?;
    let total = page.total();
    let rows = page.into_items().into_iter().map(|book| {
        Row::new(book.id)
            .cell("title", book.title)
            .cell("author", book.author)
            .cell(
                "year",
                if book.year == 0 {
                    String::new()
                } else {
                    book.year.to_string()
                },
            )
    });

    Ok(Listing {
        rows: rows.collect(),
        total,
    })
}

/// Up to a hundred people, the book's own first: what the lookup offers.
async fn owners<U: AdminUser>(own: Option<i64>, typed: Option<String>) -> laravel::Result<Vec<(String, String)>> {
    let own = own.and_then(|id| <U::Key as IntegerKey>::spelled(&id.to_string()));
    let mut people: Vec<U> = match own.clone() {
        Some(own) => U::admin_users().filter(U::META.key.eq(own)).get().await?,
        None => Vec::new(),
    };
    let mut others = U::admin_users();
    if let Some(own) = own {
        others = others.filter(U::META.key.ne(own));
    }
    if let Some(matches) = typed.and_then(|typed| U::admin_search(&typed)) {
        others = others.filter(matches);
    }
    people.extend(others.limit(99).get().await?);

    Ok(people
        .into_iter()
        .map(|user| (user.auth_id().to_string(), user.admin_name()))
        .collect())
}

/// The shelves as a tree of tick boxes: each with how deep it stands.
async fn tree() -> laravel::Result<Vec<(String, String, usize)>> {
    let shelves = Shelf::query().order_by(Shelf::name.asc()).limit(200).get().await?;
    let mut tree = Vec::new();
    for top in shelves.iter().filter(|shelf| shelf.parent_id.is_none()) {
        tree.push((top.id.to_string(), top.name.clone(), 0));
        let inside = shelves.iter().filter(|shelf| shelf.parent_id == Some(top.id));
        tree.extend(inside.map(|shelf| (shelf.id.to_string(), shelf.name.clone(), 1)));
    }

    Ok(tree)
}

/// The ids in the value of a checklist: `3,7`.
fn numbers(value: &str) -> Vec<i64> {
    value.split(',').filter_map(i64::spelled).collect()
}

async fn shelves_of(book: i64) -> laravel::Result<String> {
    let ids: Vec<i64> = db::table("book_shelf")
        .filter(db::col("book_id").eq(book))
        .order_by("shelf_id")
        .pluck("shelf_id")
        .await?;

    Ok(ids.iter().map(i64::to_string).collect::<Vec<_>>().join(","))
}

/// Puts the book on these shelves and on no other.
async fn put_on(book: i64, shelves: Vec<i64>) -> laravel::Result<()> {
    db::table("book_shelf")
        .filter(db::col("book_id").eq(book))
        .delete()
        .await?;
    for shelf in shelves {
        db::table("book_shelf")
            .insert(db::values! { book_id: book, shelf_id: shelf })
            .await?;
    }

    Ok(())
}

/// The names the box of tags suggests: `[["novel", 12], ["rust", 3]]`, each with how many books have it.
async fn tags(request: Request) -> laravel::Result<Json<Vec<(String, u64)>>> {
    // This address lets in whoever may enter the admin. Who may be told the names is asked here.
    authorize(&request, EDIT).await?;
    let typed = searched(&request, "tags").unwrap_or_default();
    let mut counts = std::collections::BTreeMap::new();
    for line in Book::query().filter(Book::tags.ne("")).limit(500).get().await? {
        for tag in line.tags.split(", ").filter(|tag| tag.starts_with(&typed)) {
            *counts.entry(tag.to_owned()).or_insert(0) += 1;
        }
    }

    Ok(Json(counts.into_iter().take(20).collect()))
}
