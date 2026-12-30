//! Formatted text, earlier versions, autosaves, View and Preview: everything a record has that people write in.

use std::marker::PhantomData;

use laravel::container::Registrar;
use laravel::db::{self, Transaction};
use laravel::event::Event;
use laravel::model::{Deleted, create, model, update};
use laravel::prelude::*;
use laravel::time::{Timestamp, tz::TimeZone};
use laravel::{task, view::View};
use otwdesign_admin::capability::EDITOR;
use otwdesign_admin::{
    Access, Action, AdminUser, AnyHistory, AnyOnSite, Autosaved, Column, Field, History, IntegerKey, Invalid,
    KeptBeside, ListQuery, Listing, OnSite, RegistersAdmin, Resource, Row, SiteAddress, Values, Version, Versions,
    Which, filter_html, kept_as_stored, stored_as_written,
};

use crate::{TAKES, access};

const EDIT: &str = "edit_notes";
/// How many earlier versions of a note are kept.
const KEPT: u64 = 25;

pub(crate) fn register<U: AdminUser>(app: &mut Registrar) {
    app.events().listen_at_dispatch(goes_with::<U>).listen(goes_with::<U>);
    app.routing().web(|route| {
        route.get("/notes/{id}", show);
    });
    let admin = app.admin();
    admin.capability(EDIT, "Edit notes").roles([EDITOR]);
    let address = SiteAddress::new("/notes/{slug}").expect("it is written as a browser writes it");
    admin
        .resource(Notes::<U> {
            address,
            user: PhantomData,
        })
        .icon("page")
        .order(45);
}

#[model(table = "notes")]
pub struct Note {
    pub id: i64,
    pub title: String,
    pub body: String,
    pub public: bool,
    pub written_by: Option<i64>,
    pub written_at: Option<Timestamp>,
}

#[model(table = "note_versions")]
struct Earlier {
    id: i64,
    note_id: i64,
    title: String,
    body: String,
    written_by: Option<i64>,
    written_at: Option<Timestamp>,
}

#[model(table = "note_autosaves")]
struct Unsaved {
    id: i64,
    note_id: i64,
    user_id: i64,
    title: String,
    body: String,
    mark: String,
    kept_at: Timestamp,
}

pub struct Notes<U> {
    address: SiteAddress,
    user: PhantomData<fn() -> U>,
}

impl<U: AdminUser> Resource for Notes<U> {
    fn slug(&self) -> &str {
        "notes"
    }

    fn label(&self) -> &str {
        "Notes"
    }

    fn noun(&self) -> (&str, &str) {
        ("note", "notes")
    }

    fn capability(&self, _: Action<'_>) -> &str {
        EDIT
    }

    fn columns(&self) -> Vec<Column> {
        vec![Column::new("title", "Title")]
    }

    async fn list(&self, _: &Request, query: &ListQuery) -> laravel::Result<Listing> {
        let page = Note::query()
            .order_by(Note::id.desc())
            .paginate(query.per_page)
            .page(query.page)
            .await?;
        let total = page.total();
        let rows = page.into_items().into_iter().map(|note| {
            let row = Row::new(note.id).cell("title", note.title);

            // "View" for a note that visitors find, "Preview" for one that they don't.
            if note.public {
                row.public_at(note.id.to_string())
            } else {
                row.previews()
            }
        });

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

    async fn fields(&self, _: &Request, _: Option<&str>) -> laravel::Result<Vec<Field>> {
        Ok(vec![
            Field::text("title", "Title").required().max(120).title(),
            Field::rich_text("body", "Text"),
            Field::checkbox("public", "Show it on the site").side("Publish"),
        ])
    }

    /// `create` and `update` read a text back where they wrote it.
    fn checks_what_it_stored(&self) -> bool {
        true
    }

    async fn find(&self, _: &Request, id: &str) -> laravel::Result<Option<Values>> {
        let Some(id) = i64::spelled(id) else {
            return Ok(None);
        };

        Ok(Note::find(id).await?.map(|note| {
            Values::from([
                ("title".to_owned(), note.title),
                ("body".to_owned(), note.body),
                ("public".to_owned(), if note.public { "1" } else { "" }.to_owned()),
                // No field of the form, so no browser is sent it. `public_slug` reads it.
                ("id".to_owned(), note.id.to_string()),
            ])
        }))
    }

    async fn create(&self, request: &Request, values: &Values) -> laravel::Result<Result<String, Invalid>> {
        let id = add::<U>(access(request)?, Sent::read(request, values).await?).await?;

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
        let (access, sent) = (access(request)?, Sent::read(request, values).await?);

        task::spawn(async move {
            let made = access.made_within(TAKES, async |tx| saved::<U>(tx, &access, id, &sent).await);
            made.await?.said(|_, _| ())
        })
        .await?
    }

    fn history(&self) -> Option<&dyn AnyHistory> {
        Some(self)
    }

    fn on_site(&self) -> Option<&dyn AnyOnSite> {
        Some(self)
    }
}

/// What a form sent, and who sent it.
struct Sent {
    title: String,
    body: String,
    public: bool,
    by: Option<i64>,
    /// Whether the text came back as the record held it, so that no filter looked at it.
    untouched: bool,
    /// Whether they may write any HTML, so that no filter looks at theirs.
    any_html: bool,
}

impl Sent {
    async fn read(request: &Request, values: &Values) -> laravel::Result<Self> {
        let access = access(request)?;

        Ok(Self {
            title: values["title"].clone(),
            body: values["body"].clone(),
            public: values.get("public").is_some_and(|value| value == "1"),
            by: i64::spelled(access.user_id()),
            untouched: kept_as_stored(request, "body"),
            any_html: access.writes_any_html().await?,
        })
    }
}

/// Refuses what somebody sent who may no longer write it, going by what they may do `now`. Every change asks this once it
/// holds its rows: it may have waited, and meanwhile somebody may have taken the role away.
async fn allowed(now: &Access, sent: &Sent) -> laravel::Result<()> {
    // A text that no filter looked at came in by a right, and that may be gone as well.
    if !now.can(EDIT).await? || (sent.any_html && !now.writes_any_html().await?) {
        laravel::abort!(403);
    }

    Ok(())
}

/// Keeps a note that another program wrote. Nobody has filtered its text, so it is done here.
pub async fn import(title: String, html: &str) -> laravel::Result<i64> {
    let sent = Sent {
        title,
        body: filter_html(html),
        public: false,
        by: None,
        untouched: false,
        any_html: false,
    };

    db::transaction(async |tx| added(tx, &sent).await).await
}

/// Adds what somebody wrote.
async fn add<U: AdminUser>(access: Access, sent: Sent) -> laravel::Result<i64> {
    // A task of its own goes to its end when the browser has left meanwhile.
    task::spawn(async move {
        let made = access.made_within(TAKES, async |tx| {
            allowed(&access.now::<U>().await?, &sent).await?;

            added(tx, &sent).await
        });
        made.await?.said(|_, _| ())
    })
    .await?
}

async fn added(tx: &mut Transaction<'_>, sent: &Sent) -> laravel::Result<i64> {
    let note = create!(Note {
        title: sent.title.clone(),
        body: sent.body.clone(),
        public: sent.public,
        written_by: sent.by,
        written_at: laravel::now().timestamp()
    })
    .await?;
    if !stored_as_written(tx, "notes", "body", "id", note.id, &sent.body).await? {
        // The error ends the transaction, and the database takes back what it wrote.
        return Err(Invalid::not_as_written("body", "Text").into());
    }

    Ok(note.id)
}

async fn saved<U: AdminUser>(
    tx: &mut Transaction<'_>,
    access: &Access,
    id: i64,
    sent: &Sent,
) -> laravel::Result<Option<Result<(), Invalid>>> {
    let held = Note::query().filter(Note::id.eq(id)).lock_for_update();
    let Some(mut note) = held.first().await? else {
        return Ok(None);
    };
    allowed(&access.now::<U>().await?, sent).await?;
    let changed = note.body != sent.body;
    if changed && sent.untouched {
        // Somebody changed the text while this save waited. Nobody has filtered the text that it brings back.
        return Ok(Some(Err(Invalid::stale())));
    }
    if changed || note.title != sent.title {
        keep_what_it_said(&note).await?;
        update!(note {
            written_by: sent.by,
            written_at: laravel::now().timestamp()
        })
        .await?;
    }
    update!(note {
        title: sent.title.clone(),
        body: sent.body.clone(),
        public: sent.public
    })
    .await?;
    if changed && !stored_as_written(tx, "notes", "body", "id", id, &sent.body).await? {
        return Err(Invalid::not_as_written("body", "Text").into());
    }

    Ok(Some(Ok(())))
}

/// Puts what the note says now among its versions, and lets go of the oldest.
async fn keep_what_it_said(note: &Note) -> laravel::Result<()> {
    create!(Earlier {
        note_id: note.id,
        title: note.title.clone(),
        body: note.body.clone(),
        written_by: note.written_by,
        written_at: note.written_at
    })
    .await?;
    let too_many = Earlier::query()
        .filter(Earlier::note_id.eq(note.id))
        .order_by(Earlier::id.desc())
        .offset(KEPT)
        .limit(1)
        .first()
        .await?;
    if let Some(oldest) = too_many {
        Earlier::query()
            .filter(Earlier::note_id.eq(note.id) & Earlier::id.le(oldest.id))
            .delete()
            .await?;
    }

    Ok(())
}

impl<U: AdminUser> History for Notes<U> {
    fn texts(&self) -> Vec<&str> {
        vec!["title", "body"]
    }

    fn autosaves(&self) -> bool {
        true
    }

    async fn kept(&self, request: &Request, id: &str) -> laravel::Result<KeptBeside> {
        let Some(id) = i64::spelled(id) else {
            return Ok(KeptBeside::default());
        };
        let versions = Earlier::query().filter(Earlier::note_id.eq(id)).count().await?;
        let mine = unsaved(request, id).await?;

        Ok(KeptBeside::revisions(versions).with_autosave(mine.map(|kept| kept.mark)))
    }

    async fn versions(
        &self,
        request: &Request,
        id: &str,
        older_than: Option<&str>,
        limit: usize,
    ) -> laravel::Result<Versions> {
        let note = match i64::spelled(id) {
            Some(id) => Note::find(id).await?,
            None => None,
        };
        let Some(note) = note else {
            laravel::abort!(404);
        };
        let mut earlier = Earlier::query().filter(Earlier::note_id.eq(note.id));
        if let Some(older_than) = older_than {
            earlier = earlier.filter(Earlier::id.lt(i64::spelled(older_than).unwrap_or(0)));
        }
        let earlier = earlier.order_by(Earlier::id.desc()).limit(limit as u64).get().await?;
        let mine = unsaved(request, note.id).await?;

        Ok(Versions::current(None, at(note.written_at))
            .autosave(mine.as_ref().map(Unsaved::version))
            .earlier(earlier.iter().map(Earlier::version).collect()))
    }

    async fn version(&self, request: &Request, id: &str, which: Which<'_>) -> laravel::Result<Option<Version>> {
        let Some(note) = i64::spelled(id) else {
            return Ok(None);
        };

        Ok(match which {
            Which::Autosave => unsaved(request, note)
                .await?
                .map(|mine| mine.version().values(words(&mine.title, &mine.body))),
            // Of this note: the number comes from an address, and may be a version of another one.
            Which::Revision(asked) => Earlier::query()
                .filter(Earlier::id.eq(i64::spelled(asked).unwrap_or(0)) & Earlier::note_id.eq(note))
                .first()
                .await?
                .map(|earlier| earlier.version().values(words(&earlier.title, &earlier.body))),
        })
    }

    async fn autosave(
        &self,
        request: &Request,
        id: Option<&str>,
        values: &Values,
    ) -> laravel::Result<Option<Result<Autosaved, Invalid>>> {
        let (access, sent) = (access(request)?, Sent::read(request, values).await?);
        let Some(id) = id else {
            // A new note becomes a draft. `values` has no word of "Show it on the site", so nobody sees it.
            return Ok(Some(Ok(Autosaved::added(add::<U>(access, sent).await?))));
        };
        let Some(id) = i64::spelled(id) else {
            return Ok(None);
        };

        task::spawn(async move {
            let made = access
                .made_held_within::<U, _>(TAKES, async |tx, now| {
                    allowed(&now, &sent).await?;

                    beside(tx, id, &sent).await
                })
                .await?;
            made.said(|_, _| ())
        })
        .await?
    }

    async fn forget_autosave(&self, request: &Request, id: &str, mark: &str) -> laravel::Result<()> {
        if let Some(mine) = unsaved(request, i64::spelled(id).unwrap_or(0)).await?
            && mine.mark == mark
        {
            mine.delete().await?;
        }

        Ok(())
    }
}

/// What somebody typed and didn't save goes with their account: inside the transaction that deletes it, and once more
/// when that is through, for what was kept meanwhile.
async fn goes_with<U: AdminUser>(event: Event<Deleted<U>>) -> laravel::Result<()> {
    if let Some(id) = i64::spelled(&event.model.auth_id().to_string()) {
        Unsaved::query().filter(Unsaved::user_id.eq(id)).delete().await?;
    }

    Ok(())
}

/// Keeps what somebody typed beside the note, in the place of what was kept for them before.
async fn beside(tx: &mut Transaction<'_>, id: i64, sent: &Sent) -> laravel::Result<Option<Result<Autosaved, Invalid>>> {
    let (Some(note), Some(by)) = (Note::find(id).await?, sent.by) else {
        return Ok(None);
    };
    Unsaved::query()
        .filter(Unsaved::note_id.eq(id) & Unsaved::user_id.eq(by))
        .delete()
        .await?;
    if (&note.title, &note.body) == (&sent.title, &sent.body) {
        return Ok(Some(Ok(Autosaved::same())));
    }
    let kept = create!(Unsaved {
        note_id: id,
        user_id: by,
        title: sent.title.clone(),
        body: sent.body.clone(),
        mark: laravel::str::random(16),
        kept_at: laravel::now().timestamp()
    })
    .await?;
    if !stored_as_written(tx, "note_autosaves", "body", "id", kept.id, &sent.body).await? {
        return Err(Invalid::not_as_written("body", "Text").into());
    }

    Ok(Some(Ok(Autosaved::beside(kept.mark))))
}

/// What this person typed into the form of the note `id` and hasn't saved.
async fn unsaved(request: &Request, id: i64) -> laravel::Result<Option<Unsaved>> {
    let me = i64::spelled(access(request)?.user_id()).unwrap_or(0);

    Unsaved::query()
        .filter(Unsaved::note_id.eq(id) & Unsaved::user_id.eq(me))
        .first()
        .await
}

impl Earlier {
    fn version(&self) -> Version {
        // The note this row says it is of. The admin holds it against the one in the address.
        Version::revision(self.id, self.note_id).at(at(self.written_at))
    }
}

impl Unsaved {
    fn version(&self) -> Version {
        Version::autosave(self.note_id, self.user_id, self.mark.as_str()).at(at(Some(self.kept_at)))
    }
}

fn at(moment: Option<Timestamp>) -> laravel::time::ZonedDateTime {
    moment
        .unwrap_or_else(|| laravel::now().timestamp())
        .to_zoned_datetime(TimeZone::UTC)
}

fn words(title: &str, body: &str) -> Values {
    Values::from([
        ("title".to_owned(), title.to_owned()),
        ("body".to_owned(), body.to_owned()),
    ])
}

impl<U: AdminUser> OnSite for Notes<U> {
    fn address(&self) -> &SiteAddress {
        &self.address
    }

    /// From what `find` answered: where a visitor finds the note now, or `None` where they find none.
    fn public_slug(&self, values: &Values) -> Option<String> {
        (values["public"] == "1").then(|| values["id"].clone())
    }

    fn previews(&self) -> bool {
        true
    }

    async fn preview(&self, _: &Request, _: &str, values: &Values) -> laravel::Result<Response> {
        Ok(page(&values["title"], &values["body"]).into_response())
    }
}

/// `GET /notes/7`: a note as a visitor sees it.
pub async fn show(Params(id): Params<i64>) -> laravel::Result<View> {
    let note = Note::query()
        .filter(Note::id.eq(id) & Note::public.eq(true))
        .first()
        .await?;
    let Some(note) = note else {
        laravel::abort!(404);
    };

    Ok(page(&note.title, &note.body))
}

/// One page for both, so that a preview shows what visitors will see.
fn page(title: &str, body: &str) -> View {
    view("reports::note", data! { title, body })
}
