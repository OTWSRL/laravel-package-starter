//! What the package costs: how many statements each page runs, and that it costs nothing where it isn't used.

mod common;

use common::*;
use laravel::testing::prelude::*;
use otwdesign_admin::capability::{ADMINISTRATOR, CONTRIBUTOR, EDITOR};

/// How many statements the page at `path` runs, beside the two that every page of the admin does.
async fn cost(browser: &mut Browser<'_>, queries: &Queries, path: &str) -> usize {
    browser.page(path).await;
    queries.take();
    browser.page(path).await;
    let asked = queries.take();
    // The sign-in page that `page` asks for the script's version runs none.
    println!("{path}\\n{asked:#?}");

    asked.len() - 2
}

#[laravel::test(app = common::create)]
async fn a_page_costs_the_same_however_many_records_and_writers(app: Application) -> laravel::Result<()> {
    let ada = account("Ada", ADMINISTRATOR).await?;
    let id = record(&ada, "First", false).await?;
    let mut browser = Browser::of(&app, &ada).await;
    let queries = Queries::listen();

    for few in [true, false] {
        // The counts of the views, how many there are, the page of them, and who wrote those.
        assert_eq!(cost(&mut browser, &queries, LIST).await, 4, "few: {few}");
        assert_eq!(cost(&mut browser, &queries, &format!("{LIST}/new")).await, 0);
        // The record, for the form and for what the form offers.
        assert_eq!(cost(&mut browser, &queries, &form_of(id)).await, 2);
        assert_eq!(cost(&mut browser, &queries, SETTINGS).await, 1);
        if few {
            for number in 0..19 {
                let writer = account(&format!("Writer{number}"), CONTRIBUTOR).await?;
                record(&writer, "Another", true).await?;
            }
        }
    }
    queries.take();
    laravel_site_notices::showing().await?;
    assert_eq!(queries.take().len(), 1);

    Ok(())
}

/// Every page of the admin's own runs the same statements with the package as without it.
#[laravel::test]
async fn a_page_that_isnt_its_own_costs_nothing() -> laravel::Result<()> {
    let mut costs = Vec::new();
    for app in [without(), create()] {
        costs.push(
            app.scope(async || {
                let eve = account("Eve", EDITOR).await?;
                let mut browser = Browser::of(&app, &eve).await;
                let queries = Queries::listen();
                let mut asked = Vec::new();
                for path in ["/admin", "/admin/profile"] {
                    browser.page(path).await;
                    queries.take();
                    browser.page(path).await;
                    asked.push(queries.take());
                }

                Ok::<_, laravel::Error>(asked)
            })
            .await?,
        );
    }
    assert_eq!(costs[0], costs[1]);

    Ok(())
}
