//! What the tests share: an application with the admin and this package in it, people with a role each, and a browser.
//!
//! Each test file is a program of its own and uses a part of this.
#![allow(dead_code)]

use std::sync::{Arc, Mutex, PoisonError};

use laravel::auth::{Authenticatable, RememberToken};
use laravel::db;
use laravel::foundation::ApplicationBuilder;
use laravel::hash::PasswordHash;
use laravel::model::{self, create, model};
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use serde_json::Value;
use spatie_permission::HasRoles;

laravel::db::migrations!(fn migrations = "tests/migrations");

pub const PASSWORD: &str = "correct-horse-battery";
/// The list, in the admin.
pub const LIST: &str = "/admin/site-notices";
/// The settings screen.
pub const SETTINGS: &str = "/admin/settings/site-notices";

#[model(table = "accounts")]
#[derive(Authenticatable)]
pub struct Account {
    pub id: i64,
    pub name: String,
    pub email: String,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
}

otwdesign_admin::admin_user!(Account);

// ── The application ─────────────────────────────────────────────────────────────────────────

/// The database the tests run on: SQLite in memory, or the one that `SITE_NOTICES_TEST_DATABASE_URL` names, such as
/// `postgres://postgres@127.0.0.1:54931/site_notices_tests`. Of that one the framework gives each test a copy of its
/// own, which it takes away again.
pub fn database() -> (String, String) {
    match std::env::var("SITE_NOTICES_TEST_DATABASE_URL") {
        Ok(url) if !url.is_empty() => {
            let connection = match url.split("://").next().unwrap_or_default() {
                "postgresql" => "postgres",
                scheme => scheme,
            };
            (connection.to_owned(), url)
        }
        _ => ("sqlite".to_owned(), "sqlite::memory:".to_owned()),
    }
}

fn host(url: &str) -> ApplicationBuilder {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("DB_CONNECTION", database().0)
        .with_env("DATABASE_URL", url)
        .with_env("APP_URL", "https://example.test")
        .with_migrations(migrations())
        .with_auth(|auth, _| {
            auth.session::<model::Users<Account>>();
        })
        .with_providers(|providers| {
            providers.add(otwdesign_admin::service_provider::<Account>());
        })
}

fn with_this_package(host: ApplicationBuilder) -> ApplicationBuilder {
    host.with_providers(|providers| {
        providers.add(laravel_site_notices::service_provider::<Account>());
    })
}

/// The admin and nothing of this package.
pub fn without() -> Application {
    host(&database().1).refresh_database().create()
}

/// The admin with this package, before it is made: for a test that sets something more.
pub fn builder() -> ApplicationBuilder {
    with_this_package(host(&database().1)).refresh_database()
}

/// The admin with this package. `#[laravel::test(app = common::create)]` gives it to a test.
pub fn create() -> Application {
    builder().create()
}

/// A database that one test has to itself, with every table in it, and an application that runs on it as one that is
/// served does. In the environment `testing` everything a test does is one transaction, so nothing there ever waits
/// for anything else.
pub struct Own {
    there: Application,
    name: &'static str,
    pub app: Application,
}

impl Own {
    pub async fn new(name: &'static str) -> laravel::Result<Self> {
        let (connection, url) = database();
        let there = host(&url).create();
        let url = if connection == "sqlite" {
            let file = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("{name}.sqlite"));
            for ending in ["", "-wal", "-shm"] {
                let _ = std::fs::remove_file(format!("{}{ending}", file.display()));
            }

            format!("sqlite://{}?mode=rwc", file.display())
        } else {
            let (server, _) = url.rsplit_once('/').expect("the address names a database");
            run_on(&there, &format!("drop database if exists {name}")).await?;
            run_on(&there, &format!("create database {name}")).await?;

            format!("{server}/{name}")
        };
        let app = with_this_package(host(&url)).with_env("APP_ENV", "staging").create();
        app.command("migrate --force").await.assert_exit_code(0);

        Ok(Self { there, name, app })
    }

    /// Takes the database away.
    pub async fn drop(self) -> laravel::Result<()> {
        self.app
            .scope(async || {
                db::manager().shutdown().await;

                Ok::<_, laravel::Error>(())
            })
            .await?;
        if database().0 != "sqlite" {
            run_on(&self.there, &format!("drop database if exists {}", self.name)).await?;
        }

        Ok(())
    }
}

/// Runs `sql`, whose text is a test's own.
async fn run_on(app: &Application, sql: &str) -> laravel::Result<()> {
    let sql = db::AssertSqlSafe(sql.to_owned());

    app.scope(async || db::default_connection()?.query(sql).unprepared().await.map(drop))
        .await
}

/// An account with the role `role`.
pub async fn account(name: &str, role: &str) -> laravel::Result<Account> {
    otwdesign_admin::install().await?;
    let account = create!(Account {
        name: name,
        email: format!("{}@example.test", name.to_lowercase()),
        password: PASSWORD,
    })
    .await?;
    account.assign_role(role).await?;

    Ok(account)
}

// ── What is stored ──────────────────────────────────────────────────────────────────────────

/// A record as the table has it.
#[derive(Debug, Clone, PartialEq, Eq, db::FromRow)]
pub struct Stored {
    pub id: i64,
    pub user_id: Option<i64>,
    pub title: String,
    pub message: String,
    pub showing: bool,
}

/// Every record, the oldest first.
pub async fn stored() -> laravel::Result<Vec<Stored>> {
    db::table("site_notices")
        .select(("id", "user_id", "title", "message", "showing"))
        .order_by("id")
        .get()
        .await
}

/// Puts a record in the table, past everything the screens ask.
pub async fn record(by: &Account, title: &str, showing: bool) -> laravel::Result<i64> {
    let now = laravel::now().timestamp();
    db::table("site_notices")
        .insert_get_id(
            db::values! {
                user_id: by.id,
                title: title,
                message: format!("{title}, in more words."),
                showing: showing,
                created_at: now,
                updated_at: now,
            },
            "id",
        )
        .await
}

// ── A browser ───────────────────────────────────────────────────────────────────────────────

/// A browser: it keeps the cookies it was sent.
pub struct Browser<'a> {
    app: &'a Application,
    seen: Vec<TestResponse>,
}

impl<'a> Browser<'a> {
    /// One in which `account` has signed in.
    pub async fn of(app: &'a Application, account: &Account) -> Self {
        let mut browser = Self { app, seen: Vec::new() };
        let email = account.email.clone();
        browser
            .send(
                app.post("/admin/login")
                    .form(vec![("email", email.as_str()), ("password", PASSWORD)]),
            )
            .await
            .assert_redirect();

        browser
    }

    pub async fn send(&mut self, mut request: TestRequest) -> &TestResponse {
        for response in &self.seen {
            request = request.with_cookies_from(response);
        }
        let response = request.await;
        self.seen.push(response);

        self.seen.last().expect("an answer")
    }

    pub async fn get(&mut self, path: &str) -> &TestResponse {
        self.send(self.app.get(path)).await
    }

    /// What the page at `path` is made of, as the admin's own script is sent it.
    pub async fn page(&mut self, path: &str) -> Value {
        let html = self.app.get("/admin/login").await.text();
        let version = html
            .split_once("\"version\":\"")
            .and_then(|(_, rest)| rest.split_once('"'))
            .expect("the page says which version of the script it is for")
            .0
            .replace("\\/", "/");
        let request = self
            .app
            .get(path)
            .header("x-inertia", "true")
            .header("x-inertia-version", version);
        let response = self.send(request).await;
        response.assert_ok();

        response.json()
    }

    /// Opens the form at `path`, changes the fields of `changes` in it, and saves it.
    pub async fn saves(&mut self, path: &str, changes: &[(&str, &str)]) -> &TestResponse {
        let form = self.form(path).await;

        self.sends(path, &form, changes).await
    }

    /// The form at `path`, as it is now: what it shows, and the mark of it that a save sends back.
    pub async fn form(&mut self, path: &str) -> Form {
        let props = self.page(path).await["props"].clone();
        // A settings screen has them one step further in.
        let of = if props["options"].is_object() {
            &props["options"]
        } else {
            &props
        };

        Form {
            seen: of["seen"].as_str().map(str::to_owned),
            values: of["values"]
                .as_object()
                .map(|values| {
                    values
                        .iter()
                        .map(|(key, value)| (key.clone(), value.as_str().unwrap_or_default().to_owned()))
                        .collect()
                })
                .unwrap_or_default(),
        }
    }

    /// Saves `form`, which was opened at `path`, with `changes` in it.
    pub async fn sends(&mut self, path: &str, form: &Form, changes: &[(&str, &str)]) -> &TestResponse {
        let mut values = form.values.clone();
        for (key, value) in changes {
            values.retain(|(known, _)| known != key);
            values.push(((*key).to_owned(), (*value).to_owned()));
        }
        let mut sent: Vec<(String, String)> = values
            .into_iter()
            .map(|(key, value)| (format!("values[{key}]"), value))
            .collect();
        sent.extend(form.seen.clone().map(|seen| ("seen".to_owned(), seen)));
        // A new record goes to the list, and a save to the form it came from.
        let request = match path.strip_suffix("/new") {
            Some(list) => self.app.post(list),
            None => self.app.put(path),
        };

        self.send(request.form(sent)).await
    }

    /// Runs the bulk action `action` on `ids`.
    pub async fn bulk(&mut self, action: &str, ids: &[i64]) -> &TestResponse {
        let mut sent = vec![("action".to_owned(), action.to_owned())];
        sent.extend(ids.iter().map(|id| ("ids[]".to_owned(), id.to_string())));

        self.send(self.app.post(format!("{LIST}/bulk")).form(sent)).await
    }

    /// The line above the page that a change led to.
    pub async fn told(&mut self) -> String {
        let page = self.page(LIST).await;

        page["props"]["admin"]["notice"]["message"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    }
}

/// A form as somebody opened it.
#[derive(Debug, Clone)]
pub struct Form {
    seen: Option<String>,
    values: Vec<(String, String)>,
}

/// What a form was refused with, field by field.
pub fn refused(response: &TestResponse) -> String {
    response
        .session("errors")
        .map(|errors| errors.to_string())
        .unwrap_or_default()
}

/// The address of the form of the record `id`.
pub fn form_of(id: i64) -> String {
    format!("{LIST}/{id}/edit")
}

// ── What the database is asked ──────────────────────────────────────────────────────────────

/// Every statement that ran since the last look.
#[derive(Clone, Default)]
pub struct Queries(Arc<Mutex<Vec<String>>>);

impl Queries {
    pub fn listen() -> Self {
        let queries = Self::default();
        let seen = queries.clone();
        db::listen(move |query| {
            let mut seen = seen.0.lock().unwrap_or_else(PoisonError::into_inner);
            seen.push(query.sql.clone());
        });

        queries
    }

    pub fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}
