//! A site with a database for each customer: what a package keeps outside its tables is kept for each of them.

mod common;

use common::*;
use handbook_samples::lending::Tidy;
use laravel::db;
use laravel::http::{Middleware, Next};
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

const CUSTOMER: &str = "customer";

/// What such a site has: whose request it is, it says itself.
struct ForACustomer;

impl Middleware for ForACustomer {
    async fn handle(&self, request: Request, next: Next) -> laravel::Result<Response> {
        if request.headers().contains_key("x-customer") {
            return Ok(db::using_connection(CUSTOMER, next.run(request)).await);
        }

        Ok(next.run(request).await)
    }
}

/// An application on `own`, with the database of `theirs` as a customer's.
fn with_a_customer(theirs: &Application) -> laravel::foundation::ApplicationBuilder {
    let database = &theirs.config().database;
    let customer = database.connections[&database.default].clone();

    with_samples()
        .with_config(move |config, _| {
            config.database.connections.insert(CUSTOMER.into(), customer);
        })
        .with_middleware(|middleware, _| {
            middleware.append(ForACustomer);
        })
}

async fn wish(sent: laravel::time::Timestamp) -> laravel::Result<()> {
    db::table("wishes")
        .insert(db::values! { title: "Emma", why: "", sent_at: sent })
        .await
        .map(drop)
}

#[laravel::test]
async fn a_customers_wishes_are_counted_and_forgotten_by_themselves() -> laravel::Result<()> {
    let theirs = own("handbook_samples_customer").await?;
    let app = with_a_customer(&theirs.app).create();
    app.scope(async || {
        let long_ago = laravel::now().timestamp() - (24 * 31).hours();
        wish(long_ago).await?;
        wish(long_ago).await?;
        db::using_connection(CUSTOMER, wish(long_ago)).await?;

        let waiting = async |customer: bool| {
            let visit = app.get("/wishes");
            let visit = if customer {
                visit.header("x-customer", "1")
            } else {
                visit
            };

            visit.await.assert_ok().text()
        };
        assert!(waiting(false).await.contains("2 wishes wait"));
        assert!(waiting(true).await.contains("1 wishes wait"));

        let theirs = "wishes:forget --database=customer";
        app.command(theirs).await.assert_successful();
        assert_eq!(db::table("wishes").count().await?, 2);
        let left = db::using_connection(CUSTOMER, async { db::table("wishes").count().await }).await?;
        assert_eq!(left, 0);
        // A query made outside is one of the connection outside, whoever waits for it.
        let outside = db::using_connection(CUSTOMER, db::table("wishes").count()).await?;
        assert_eq!(outside, 2);
        app.command("wishes:forget").await.assert_successful();
        assert_eq!(db::table("wishes").count().await?, 0);

        Ok::<_, laravel::Error>(())
    })
    .await?;
    drop(app);

    theirs.drop().await
}

/// The queue's table is the application's own, as a site has it whose workers are for all customers.
#[laravel::test]
async fn a_job_works_at_the_database_it_was_asked_for_at() -> laravel::Result<()> {
    let theirs = own("handbook_samples_customer_jobs").await?;
    let app = with_a_customer(&theirs.app).create();
    app.scope(async || {
        let back = laravel::now().timestamp() - (24 * 400).hours();
        let loan = async || {
            db::table("loans")
                .insert(db::values! { book_id: 1, reader: "ben@example.test", lent_at: back, back_at: back })
                .await
        };
        loan().await?;
        db::using_connection(CUSTOMER, loan()).await?;
        let left = async || {
            let ours = db::table("loans").count().await?;
            let theirs = db::using_connection(CUSTOMER, async { db::table("loans").count().await }).await?;

            Ok::<_, laravel::Error>((ours, theirs))
        };

        let asked_for = db::using_connection(CUSTOMER, async { Tidy::here() }).await;
        asked_for.dispatch().await?;
        assert_eq!(left().await?, (1, 0));
        Tidy::here().dispatch().await?;
        assert_eq!(left().await?, (0, 0));

        Ok::<_, laravel::Error>(())
    })
    .await?;
    drop(app);

    theirs.drop().await
}
