//! Cards with buttons, a record that is only looked at, and changes that only people who manage users may make.

use laravel::container::Registrar;
use laravel::model::{create, model, update};
use laravel::prelude::*;
use otwdesign_admin::{
    Access, Action, Answer, Asks, Button, Card, Column, Field, IntegerKey, Invalid, ListQuery, Listing, Press,
    RegistersAdmin, Resource, Row, Values, confirm,
};

const MANAGE: &str = "manage_printers";

pub(crate) fn register(app: &mut Registrar) {
    let admin = app.admin();
    admin.capability(MANAGE, "Manage printers");
    admin.resource(Printers).icon("tools").order(62);
}

#[model(table = "printers")]
pub struct Printer {
    pub id: i64,
    pub name: String,
    pub host: String,
}

pub struct Printers;

impl Resource for Printers {
    fn slug(&self) -> &str {
        "printers"
    }

    fn label(&self) -> &str {
        "Printers"
    }

    fn noun(&self) -> (&str, &str) {
        ("printer", "printers")
    }

    fn capability(&self, _: Action<'_>) -> &str {
        MANAGE
    }

    fn asks(&self) -> Asks {
        Asks::Lately
    }

    fn managers_only(&self) -> bool {
        true
    }

    fn columns(&self) -> Vec<Column> {
        vec![Column::new("name", "Name")]
    }

    async fn list(&self, _: &Request, query: &ListQuery) -> laravel::Result<Listing> {
        let page = Printer::query()
            .order_by(Printer::name.asc())
            .paginate(query.per_page)
            .page(query.page)
            .await?;
        let total = page.total();
        let rows = page
            .into_items()
            .into_iter()
            .map(|printer| Row::new(printer.id).cell("name", printer.name));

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

    /// A record has a page with its card alone, for whoever may see the list and not change it.
    fn viewable(&self) -> bool {
        true
    }

    async fn fields(&self, _: &Request, _: Option<&str>) -> laravel::Result<Vec<Field>> {
        Ok(vec![
            Field::text("name", "Name").required().max(80),
            Field::text("host", "Address").required().max(120),
        ])
    }

    async fn find(&self, _: &Request, id: &str) -> laravel::Result<Option<Values>> {
        Ok(printer(id)
            .await?
            .map(|printer| Values::from([("name".to_owned(), printer.name), ("host".to_owned(), printer.host)])))
    }

    async fn create(&self, request: &Request, values: &Values) -> laravel::Result<Result<String, Invalid>> {
        let Some(access) = Access::of(request) else {
            laravel::abort!(403);
        };
        let (name, host) = (values["name"].clone(), values["host"].clone());
        let what = format!("printer {name}");
        let printer = access
            .manage(MANAGE, what, async move {
                create!(Printer { name: name, host: host }).await
            })
            .await?;

        Ok(Ok(printer.id.to_string()))
    }

    async fn update(
        &self,
        request: &Request,
        id: &str,
        values: &Values,
    ) -> laravel::Result<Option<Result<(), Invalid>>> {
        let Some(access) = Access::of(request) else {
            laravel::abort!(403);
        };
        // Anything slow goes here, before the change begins.
        let (id, name, host) = (id.to_owned(), values["name"].clone(), values["host"].clone());
        let what = format!("printer {id}");

        access
            .manage(MANAGE, what, async move {
                let Some(mut printer) = printer(&id).await? else {
                    return Ok(None);
                };
                update!(printer { name: name, host: host }).await?;

                Ok(Some(Ok(())))
            })
            .await
    }

    async fn card(&self, request: &Request, id: Option<&str>) -> laravel::Result<Option<Card>> {
        let Some(printer) = printer(id.unwrap_or_default()).await? else {
            return Ok(None);
        };
        let card = Card::new()
            .heading("Print a test page")
            .field(Field::text("page", "What it says").required().max(200))
            .buttons([Button::new("test", "Print").primary()]);

        // More for whoever typed their password lately, and a button that asks for it for everybody else.
        Ok(Some(if confirm::is_typed(request) {
            card.row("Address", printer.host, None)
        } else {
            card.buttons([Button::new("show", "Show the address")])
        }))
    }

    fn press_asks(&self, action: &str) -> Asks {
        if action == "test" { Asks::Never } else { Asks::Lately }
    }

    async fn press(&self, _: &Request, press: &Press) -> laravel::Result<Answer> {
        match (press.id(), press.action()) {
            (Some(_), "test") if press.value("page").trim().is_empty() => {
                Ok(Answer::refused(Invalid::field("page", "Say what to print.")))
            }
            (Some(id), "test") => {
                let Some(printer) = printer(id).await? else {
                    laravel::abort!(404);
                };
                print(&printer, press.value("page")).await?;

                Ok(Answer::done(format!("{} prints it now.", printer.name)))
            }
            (Some(_), "show") => Ok(Answer::afresh()),
            // The name of a button is whatever a browser sends.
            _ => laravel::abort!(404),
        }
    }
}

async fn printer(id: &str) -> laravel::Result<Option<Printer>> {
    match i64::spelled(id) {
        Some(id) => Printer::find(id).await,
        None => Ok(None),
    }
}

async fn print(printer: &Printer, page: &str) -> laravel::Result<()> {
    tracing::info!(
        printer = printer.id,
        letters = page.chars().count(),
        "A test page was printed"
    );

    Ok(())
}
