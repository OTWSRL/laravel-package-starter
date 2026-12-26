//! Pages of a package's own, in the menu and behind the admin's door.

use laravel::container::Registrar;
use laravel::db;
use laravel::http::UploadedFile;
use laravel::prelude::*;
use laravel::validation::ValidRequest;
use laravel::view::View;
use otwdesign_admin::capability::EDITOR;
use otwdesign_admin::{Access, AdminConfig, AdminUser, RegistersAdmin, authorize, confirm, takes_files};

const SEE: &str = "see_reports";
const IMPORT: &str = "import_books";

pub(crate) fn register<U: AdminUser>(app: &mut Registrar) {
    app.views().namespace("reports", laravel::embed!("resources/views"));

    let admin = app.admin();
    admin.capability(SEE, "See reports").roles([EDITOR]);
    admin.menu("Reports", "reports").icon("chart").order(60).capability(SEE);
    admin.menu("By year", "reports/years").under("reports").capability(SEE);
    admin.routes(|route| {
        route.get("/reports", reports);
        route.get("/reports/years", years);
        route.get("/reports/secret", secret);
    });

    admin.capability(IMPORT, "Import books");
    admin.routes(|route| {
        takes_files(route.post("/reports/import", import::<U>), 5, IMPORT);
    });
}

async fn reports(request: Request) -> laravel::Result<View> {
    authorize(&request, SEE).await?;
    let books = db::table("books").count().await?;
    let back = laravel::config().section::<AdminConfig>().url("");

    Ok(view("reports::index", data! { books, back }))
}

/// How many books each year has, for a script.
async fn years(request: Request) -> laravel::Result<Json<Vec<(i64, i64)>>> {
    authorize(&request, SEE).await?;
    let years: Vec<Year> = db::table("books")
        .select(("year", db::col("*").count().alias("books")))
        .group_by(["year"])
        .order_by("year")
        .get()
        .await?;

    Ok(Json(years.into_iter().map(|year| (year.year, year.books)).collect()))
}

#[derive(db::FromRow)]
struct Year {
    year: i64,
    books: i64,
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

async fn import<U: AdminUser>(sent: ValidRequest<Books>) -> laravel::Result<String> {
    let (form, request) = sent.into_parts();
    // The form has arrived by now, and that took as long as its sender made it take. So ask again who they are.
    let Some(arrived) = Access::of(&request) else {
        laravel::abort!(403);
    };
    if !arrived.now::<U>().await?.can(IMPORT).await? {
        laravel::abort!(403);
    }
    let bytes = form.books.bytes().await?;

    Ok(format!(
        "{} lines read.",
        String::from_utf8_lossy(&bytes).lines().count()
    ))
}
