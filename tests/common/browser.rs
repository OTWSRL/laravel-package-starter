//! Tools for the tests of any package: accounts with a role, a browser that signs in, reads pages and saves forms, and
//! a count of what the database is asked. Nothing here knows of this package.

use std::sync::{Arc, Mutex, PoisonError};

use laravel::auth::{Authenticatable, RememberToken};
use laravel::db;
use laravel::hash::PasswordHash;
use laravel::model::{create, model};
use laravel::testing::prelude::*;
use laravel::testing::{TestRequest, TestResponse};
use serde_json::Value;
use spatie_permission::HasRoles;

pub const PASSWORD: &str = "correct-horse-battery";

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

    /// Runs the bulk action `action` of the list at `list` on `ids`.
    pub async fn bulk(&mut self, list: &str, action: &str, ids: &[i64]) -> &TestResponse {
        let mut sent = vec![("action".to_owned(), action.to_owned())];
        sent.extend(ids.iter().map(|id| ("ids[]".to_owned(), id.to_string())));

        self.send(self.app.post(format!("{list}/bulk")).form(sent)).await
    }

    /// Presses a button of a card, as the admin's script does. `body` has `values`, by the names of the card's fields,
    /// and on a card of a list or a record `action`, which button it was.
    pub async fn presses(&mut self, path: &str, body: Value) -> &TestResponse {
        let request = self.app.post(path).header("accept", "application/json");

        self.send(request.json(body)).await
    }

    /// The line that stands above the next page after a change, which is asked for at `path`.
    pub async fn told(&mut self, path: &str) -> String {
        let page = self.page(path).await;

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

impl Form {
    /// The same form as a program sends it, without the mark of what the page showed. The admin and the package can't tell
    /// then whether the record has changed since, so every other check has to hold by itself.
    #[must_use]
    pub fn by_hand(self) -> Self {
        Self { seen: None, ..self }
    }
}

/// What a form was refused with, field by field.
pub fn refused(response: &TestResponse) -> String {
    response
        .session("errors")
        .map(|errors| errors.to_string())
        .unwrap_or_default()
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
