//! The list of site notices, the form that adds and changes one, and what is done to several at once.

use std::collections::BTreeSet;
use std::fmt;
use std::marker::PhantomData;

use laravel::db;
use laravel::model::{create, update};
use laravel::prelude::*;
use laravel::time::Timestamp;
use otwdesign_admin::{
    Access, Action, AdminUser, BulkAction, Column, Field, Invalid, ListQuery, Listing, Notice, Resource, Row, Values,
    View, fingerprint, seen, shown,
};

use crate::capability::{EDIT, PUBLISH};
use crate::change;
use crate::site_notice::{LONGEST_MESSAGE, LONGEST_TITLE, SiteNotice, Stands, TABLE};
use crate::tell;
use crate::when::Zone;
use crate::writer::{Writer, access_of, names, number};

/// The list's name in its address, and the menu item the settings stand under.
pub(crate) const SLUG: &str = "site-notices";

const WAITING: &str = "waiting";
const SHOWING: &str = "showing";

pub(crate) struct SiteNotices<U> {
    user: PhantomData<fn() -> U>,
}

impl<U> SiteNotices<U> {
    pub(crate) const fn new() -> Self {
        Self { user: PhantomData }
    }
}

impl<U> fmt::Debug for SiteNotices<U> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SiteNotices")
    }
}

/// What the form asks. Whoever can't publish has no box that shows the record, and what a browser sends for a field
/// that isn't here never reaches [`Resource::create`] or [`Resource::update`].
fn fields(writer: Writer) -> Vec<Field> {
    let mut fields = vec![
        Field::text("title", "Title").required().max(LONGEST_TITLE),
        Field::textarea("message", "Message").required().max(LONGEST_MESSAGE),
        Field::date_time("ends_at", "Show until")
            .help("Leave it empty for one that stays until somebody takes it down."),
    ];
    if writer.publishes {
        fields.push(Field::checkbox("showing", "Show it on the site"));
    }

    fields
}

/// What the form shows of `record`.
fn values(record: &SiteNotice) -> Values {
    Values::from([
        ("title".to_owned(), record.title.clone()),
        ("message".to_owned(), record.message.clone()),
        (
            "ends_at".to_owned(),
            record.ends_at.map(|at| Zone::set().typed(at)).unwrap_or_default(),
        ),
        ("showing".to_owned(), ticked(record.showing)),
    ])
}

/// A tick box's value.
fn ticked(is: bool) -> String {
    if is { "1".to_owned() } else { String::new() }
}

/// What somebody typed, read.
#[derive(Debug, Clone)]
struct Typed {
    title: String,
    message: String,
    ends_at: Option<Timestamp>,
    /// `None` where the form had no such box.
    showing: Option<bool>,
}

impl Typed {
    /// Reads a form's values. The admin has judged each by its field already: its length, and that a time is one.
    fn read(values: &Values) -> Result<Self, Invalid> {
        let text = |key: &str| values.get(key).cloned().unwrap_or_default();
        let typed = text("ends_at");
        let ends_at = Zone::set().moment(&typed);
        if !typed.is_empty() && ends_at.is_none() {
            return Err(Invalid::field("ends_at", "This is no date and time."));
        }

        Ok(Self {
            title: text("title"),
            message: text("message"),
            ends_at,
            showing: values.get("showing").map(|value| value == "1"),
        })
    }

    /// The time the record has from now on, where it `had` one before. A time that is over already is refused, unless
    /// nobody touched it: the form then sends back what it showed, which has no seconds.
    fn ends(&self, had: Option<Timestamp>, now: Timestamp) -> Result<Option<Timestamp>, Invalid> {
        let zone = Zone::set();
        let shows = |at: Option<Timestamp>| at.map(|at| zone.typed(at));
        if shows(self.ends_at) == shows(had) {
            return Ok(had);
        }
        if self.ends_at.is_some_and(|ends| ends <= now) {
            return Err(Invalid::field(
                "ends_at",
                "This time is over already. Choose a later one.",
            ));
        }

        Ok(self.ends_at)
    }
}

/// How many records there are, and how many of each kind.
#[derive(db::FromRow)]
struct Counts {
    every: i64,
    waiting: i64,
}

impl<U: AdminUser> Resource for SiteNotices<U> {
    fn slug(&self) -> &str {
        SLUG
    }

    fn label(&self) -> &str {
        "Site notices"
    }

    fn noun(&self) -> (&str, &str) {
        ("site notice", "site notices")
    }

    fn capability(&self, action: Action<'_>) -> &str {
        match action {
            Action::List | Action::Create | Action::Edit | Action::Bulk("delete") => EDIT,
            // Showing, hiding, and any name a browser makes up.
            Action::Bulk(_) => PUBLISH,
        }
    }

    fn columns(&self) -> Vec<Column> {
        vec![
            Column::new("title", "Title").sortable(),
            Column::new("stands", "Status"),
            Column::new("ends_at", "Shown until").sortable(),
            Column::new("by", "Written by"),
        ]
    }

    fn searchable(&self) -> bool {
        true
    }

    fn creatable(&self) -> bool {
        true
    }

    fn editable(&self) -> bool {
        true
    }

    fn bulk_actions(&self) -> Vec<BulkAction> {
        vec![
            BulkAction::new("show", "Show on the site").on_row().plain(),
            BulkAction::new("hide", "Take down").on_row().plain(),
            BulkAction::new("delete", "Delete permanently")
                .on_row()
                .confirm("Delete these site notices? This can't be undone."),
        ]
    }

    async fn views(&self, _: &Request) -> laravel::Result<Vec<View>> {
        let waits = false;
        let counts: Option<Counts> = db::table(TABLE)
            .select((
                db::col("*").count().alias("every"),
                db::raw!("count(case when showing = {waits} then 1 end)").alias("waiting"),
            ))
            .first()
            .await?;
        let (every, waiting) = counts.map_or((0, 0), |counts| (counts.every, counts.waiting));
        let count = |rows: i64| u64::try_from(rows).unwrap_or(0);

        Ok(vec![
            View::new(WAITING, "Waiting").count(count(waiting)),
            View::new(SHOWING, "Published").count(count(every - waiting)),
        ])
    }

    async fn list(&self, request: &Request, query: &ListQuery) -> laravel::Result<Listing> {
        let writer = Writer::of(request).await?;
        let mut records = SiteNotice::query();
        match query.view.as_deref() {
            Some(WAITING) => records = records.filter(SiteNotice::waits()),
            Some(SHOWING) => records = records.filter(!SiteNotice::waits()),
            _ => {}
        }
        if let Some(search) = &query.search {
            records = records.filter(SiteNotice::title.contains(search) | SiteNotice::message.contains(search));
        }
        records = match query.sort.as_ref().map(|sort| (sort.column.as_str(), sort.descending)) {
            Some(("title", false)) => records.order_by(SiteNotice::title.asc()),
            Some(("title", true)) => records.order_by(SiteNotice::title.desc()),
            Some(("ends_at", false)) => records.order_by(SiteNotice::ends_at.asc()),
            Some(("ends_at", true)) => records.order_by(SiteNotice::ends_at.desc()),
            _ => records,
        };
        // Last by its key, so that records with one title keep their places from page to page.
        let page = records
            .order_by(SiteNotice::id.desc())
            .paginate(query.per_page)
            .page(query.page)
            .await?;
        let total = page.total();
        let records = page.into_items();
        let writers: BTreeSet<i64> = records.iter().filter_map(|record| record.user_id).collect();
        let names = names::<U>(writers).await?;
        let (zone, now) = (Zone::set(), laravel::now().timestamp());

        let rows = records.into_iter().map(|record| {
            let stands = match record.stands(now) {
                Stands::Waiting => "Waiting",
                Stands::Showing => "On the site",
                Stands::Over => "Over",
            };
            let by = record.user_id.and_then(|id| names.get(&id)).map_or("—", String::as_str);
            let row = Row::new(record.id)
                .cell("title", &record.title)
                .cell("stands", stands)
                .cell("ends_at", record.ends_at.map(|at| zone.read(at)).unwrap_or_default())
                .cell("by", by)
                .without(if record.showing { "show" } else { "hide" });

            if writer.may_change(&record) { row } else { row.locked() }
        });

        Ok(Listing {
            rows: rows.collect(),
            total,
        })
    }

    async fn fields(&self, request: &Request, _: Option<&str>) -> laravel::Result<Vec<Field>> {
        Ok(fields(Writer::of(request).await?))
    }

    async fn find(&self, request: &Request, id: &str) -> laravel::Result<Option<Values>> {
        let Some(id) = number(id) else {
            return Ok(None);
        };
        let Some(record) = SiteNotice::find(id).await? else {
            return Ok(None);
        };
        if !Writer::of(request).await?.may_change(&record) {
            laravel::abort!(403);
        }

        Ok(Some(values(&record)))
    }

    async fn withholds(&self, _: &Request, id: &str) -> laravel::Result<Vec<String>> {
        let showing = match number(id) {
            Some(id) => SiteNotice::find(id).await?.is_some_and(|record| record.showing),
            None => false,
        };
        Ok(vec![if showing { "show" } else { "hide" }.to_owned()])
    }

    async fn create(&self, request: &Request, values: &Values) -> laravel::Result<Result<String, Invalid>> {
        let typed = match Typed::read(values) {
            Ok(typed) => typed,
            Err(invalid) => return Ok(Err(invalid)),
        };
        if let Err(invalid) = typed.ends(None, laravel::now().timestamp()) {
            return Ok(Err(invalid));
        }

        let added = change::make(access_of(request)?, move |access| add::<U>(access, typed.clone())).await?;

        Ok(added.unwrap_or_else(|said| Err(Invalid::form(said))))
    }

    async fn update(
        &self,
        request: &Request,
        id: &str,
        values: &Values,
    ) -> laravel::Result<Option<Result<(), Invalid>>> {
        let Some(id) = number(id) else {
            return Ok(None);
        };
        let typed = match Typed::read(values) {
            Ok(typed) => typed,
            Err(invalid) => return Ok(Some(Err(invalid))),
        };
        let form = seen(request).map(str::to_owned);

        let saved = change::make(access_of(request)?, move |access| {
            save::<U>(access, id, typed.clone(), form.clone())
        })
        .await?;

        Ok(saved.unwrap_or_else(|said| Some(Err(Invalid::form(said)))))
    }

    async fn bulk(&self, request: &Request, action: &str, ids: &[String]) -> laravel::Result<Notice> {
        let Some(asked) = Asked::named(action) else {
            return Ok(Notice::error("There is no such action."));
        };
        let ids: BTreeSet<i64> = ids.iter().filter_map(|id| number(id)).collect();

        let done = change::make(access_of(request)?, move |access| {
            several::<U>(access, asked, ids.clone())
        })
        .await?;

        Ok(done.unwrap_or_else(Notice::error))
    }
}

/// Adds a record. It waits unless somebody who may publish it ticked the box.
async fn add<U: AdminUser>(access: Access, typed: Typed) -> laravel::Result<Result<String, Invalid>> {
    let writer = Writer::now::<U>(&access).await?;
    let showing = writer.publishes && typed.showing == Some(true);
    let record = create!(SiteNotice {
        user_id: writer.id,
        title: typed.title,
        message: typed.message,
        showing: showing,
        ends_at: typed.ends_at
    })
    .await?;
    if !showing {
        tell::that_records_wait().await?;
    }

    Ok(Ok(record.id.to_string()))
}

/// Saves a record over what `form` showed of it.
///
/// The order is the point. The record is held first, and everything that decides is read after that: who is asking,
/// whether the record is theirs to change, and whether it still is what their form showed. A save that waited here
/// behind another one would else go by what was true before.
async fn save<U: AdminUser>(
    access: Access,
    id: i64,
    typed: Typed,
    form: Option<String>,
) -> laravel::Result<Option<Result<(), Invalid>>> {
    let held = SiteNotice::query().filter(SiteNotice::id.eq(id)).lock_for_update();
    let Some(mut record) = held.first().await? else {
        return Ok(None);
    };
    let writer = Writer::now::<U>(&access).await?;
    if !writer.may_change(&record) {
        laravel::abort!(403);
    }
    if form.is_some_and(|form| form != fingerprint(&shown(&fields(writer), &values(&record)))) {
        return Ok(Some(Err(Invalid::stale())));
    }
    let ends_at = match typed.ends(record.ends_at, laravel::now().timestamp()) {
        Ok(ends_at) => ends_at,
        Err(invalid) => return Ok(Some(Err(invalid))),
    };
    let showing = if writer.publishes {
        typed.showing.unwrap_or(record.showing)
    } else {
        record.showing
    };
    update!(record {
        title: typed.title,
        message: typed.message,
        ends_at: ends_at,
        showing: showing
    })
    .await?;

    Ok(Some(Ok(())))
}

/// What is done to the ticked records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    Show,
    Hide,
    Delete,
}

impl Asked {
    fn named(action: &str) -> Option<Self> {
        match action {
            "show" => Some(Self::Show),
            "hide" => Some(Self::Hide),
            "delete" => Some(Self::Delete),
            _ => None,
        }
    }
}

/// Does what was `asked` to every ticked record, or to none of them.
async fn several<U: AdminUser>(access: Access, asked: Asked, ids: BTreeSet<i64>) -> laravel::Result<Notice> {
    // All of them in one read and in the order of their keys: two people who ticked the same ones wait for each
    // other, and neither ever holds what the other needs.
    let held = SiteNotice::query()
        .filter(SiteNotice::id.is_in(ids))
        .order_by(SiteNotice::id.asc())
        .lock_for_update()
        .get()
        .await?;
    let writer = Writer::now::<U>(&access).await?;
    if asked != Asked::Delete && !writer.publishes {
        laravel::abort!(403);
    }
    if held.is_empty() {
        return Ok(Notice::error("Those site notices are gone already."));
    }
    // Every one is looked at before the first is changed.
    let others = held.iter().filter(|record| !writer.may_change(record)).count();
    if others > 0 {
        return Ok(Notice::error(format!(
            "{others} of the site notices you ticked can't be deleted by you, so none was. You can delete your own \
             while they wait."
        )));
    }
    let now = laravel::now().timestamp();
    let over = held
        .iter()
        .filter(|record| record.ends_at.is_some_and(|ends| ends <= now));
    if asked == Asked::Show && over.count() > 0 {
        return Ok(Notice::error(
            "The time of a site notice you ticked is over, so none was shown. Give it a later one first.",
        ));
    }

    let kept = SiteNotice::query().filter(SiteNotice::id.is_in(held.iter().map(|record| record.id)));
    let done = match asked {
        Asked::Show => {
            kept.update().showing(true).await?;
            "on the site now"
        }
        Asked::Hide => {
            kept.update().showing(false).await?;
            "taken down"
        }
        Asked::Delete => {
            kept.delete().await?;
            "deleted"
        }
    };

    Ok(Notice::success(match held.len() {
        1 => format!("1 site notice {done}."),
        several => format!("{several} site notices {done}."),
    }))
}
