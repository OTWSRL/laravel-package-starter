//! Pages of a package's own, in the menu and behind the admin's door: one in the admin's frame, one without it, an answer
//! for a script, and a form that takes a file.

use laravel::container::Registrar;
use laravel::db;
use laravel::http::UploadedFile;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use laravel::view::View;
use otwdesign_admin::capability::EDITOR;
use otwdesign_admin::{
    Access, AdminConfig, AdminUser, Framed, Notice, RegistersAdmin, authorize, confirm, framed, takes_files,
};
use serde::Serialize;

const SEE: &str = "see_reports";
const IMPORT: &str = "import_books";

pub(crate) fn register<U: AdminUser>(app: &mut Registrar) {
    app.views().namespace("reports", laravel::embed!("resources/views"));
    app.routing().assets("reports", laravel::embed!("resources/files"));

    let admin = app.admin();
    admin.capability(SEE, "See reports").roles([EDITOR]);
    admin.menu("Reports", "reports").icon("chart").order(60).capability(SEE);
    admin.menu("On paper", "reports/paper").under("reports").capability(SEE);
    admin.routes(|route| {
        route.get("/reports", reports);
        route.get("/reports/paper", paper);
        route.get("/reports/years", years);
        route.get("/reports/secret", secret);
    });

    admin.capability(IMPORT, "Import books");
    admin.routes(|route| {
        takes_files(route.post("/reports/import", import::<U>), 5, IMPORT);
    });
}

async fn reports(request: Request) -> laravel::Result<Framed> {
    let access = authorize(&request, SEE).await?;
    let years = by_year().await?;
    let books: i64 = years.iter().map(|year| year.books).sum();
    let most = years.iter().map(|year| year.books).max();
    let from = here("reports/years");
    let import = access.can(IMPORT).await?.then(|| here("reports/import"));
    let html = view("reports::index", data! { years, books, most, from, import }).render()?;

    Ok(framed("Reports", html)
        .style("reports", "reports.css")
        .script("reports", "reports.js"))
}

/// An address inside the admin, wherever the owner of the site put it.
fn here(path: &str) -> String {
    laravel::config().section::<AdminConfig>().url(path)
}

/// The same for a printer: a page without the admin's frame.
async fn paper(request: Request) -> laravel::Result<View> {
    authorize(&request, SEE).await?;
    let years = by_year().await?;
    let back = here("reports");

    Ok(view("reports::paper", data! { years, back }))
}

/// How many books each year has, for a script.
async fn years(request: Request) -> laravel::Result<Json<Vec<(i64, i64)>>> {
    authorize(&request, SEE).await?;
    let years = by_year().await?;

    Ok(Json(years.into_iter().map(|year| (year.year, year.books)).collect()))
}

#[derive(Serialize, db::FromRow)]
struct Year {
    year: i64,
    books: i64,
}

async fn by_year() -> laravel::Result<Vec<Year>> {
    db::table("books")
        .filter(db::col("year").gt(0))
        .select(("year", db::col("*").count().alias("books")))
        .group_by(["year"])
        .order_by(db::col("year").desc())
        .limit(100)
        .get()
        .await
}

/// A page that a session left open must not show.
async fn secret(request: Request) -> laravel::Result<Response> {
    authorize(&request, SEE).await?;
    let here = laravel::config().section::<AdminConfig>().url("reports/secret");
    if let Some(ask) = confirm::required(&request, &here)? {
        return Ok(ask.into_response());
    }

    Ok("Only for whoever typed their password lately.".into_response())
}

#[laravel::input]
#[validate(authenticated)]
struct Books {
    #[validate(required, extensions("csv"))]
    books: UploadedFile,
}

async fn import<U: AdminUser>(sent: ValidRequest<Books>) -> laravel::Result<Redirect> {
    let (form, request) = sent.into_parts();
    // The form has arrived by now, and that took as long as its sender made it take. So ask again who they are.
    let Some(arrived) = Access::of(&request) else {
        laravel::abort!(403);
    };
    if !arrived.now::<U>().await?.can(IMPORT).await? {
        laravel::abort!(403);
    }
    let bytes = form.books.bytes().await?;
    let lines = String::from_utf8_lossy(&bytes).lines().count();
    Notice::success(format!("{lines} lines read.")).on_next_page(&request)?;

    Ok(Redirect::to(here("reports")))
}
