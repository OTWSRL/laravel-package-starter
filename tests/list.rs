//! The list: its views, its search, its order, and what stands in each row.

mod common;

use common::*;
use laravel::testing::prelude::*;
use otwdesign_admin::capability::{CONTRIBUTOR, EDITOR};
use serde_json::Value;

/// The titles the list at `path` shows, from top to bottom.
async fn titles(browser: &mut Browser<'_>, path: &str) -> Vec<String> {
    let page = browser.page(path).await;

    page["props"]["rows"]
        .as_array()
        .expect("rows")
        .iter()
        .map(|row| row["cells"]["title"].as_str().unwrap_or_default().to_owned())
        .collect()
}

#[laravel::test(app = common::create)]
async fn views_search_and_order(app: Application) -> laravel::Result<()> {
    let eve = account("Eve", EDITOR).await?;
    for (title, showing) in [("Beta", false), ("alpha 100%", true), ("Gamma", true)] {
        record(&eve, title, showing).await?;
    }
    let mut browser = Browser::of(&app, &eve).await;

    assert_eq!(titles(&mut browser, LIST).await, ["Gamma", "alpha 100%", "Beta"]);
    let at = |query: &str| format!("{LIST}?{query}");
    assert_eq!(titles(&mut browser, &at("view=waiting")).await, ["Beta"]);
    assert_eq!(titles(&mut browser, &at("view=showing")).await, ["Gamma", "alpha 100%"]);
    assert_eq!(titles(&mut browser, &at("s=ALPHA")).await, ["alpha 100%"]);
    assert_eq!(titles(&mut browser, &at("s=100%25")).await, ["alpha 100%"]);
    // A sign that stands for any text in the database is itself here.
    assert_eq!(titles(&mut browser, &at("s=a%25a")).await, Vec::<String>::new());
    // Small letters stand among the others on a server, and after them on SQLite.
    let sorted = titles(&mut browser, &at("orderby=title&order=desc")).await;
    let gamma_is_first = sorted == ["Gamma", "Beta", "alpha 100%"];
    assert!(
        gamma_is_first || sorted == ["alpha 100%", "Gamma", "Beta"],
        "{sorted:?}"
    );

    let page = browser.page(LIST).await;
    let counts: Vec<(&str, u64)> = page["props"]["resource"]["views"]
        .as_array()
        .expect("views")
        .iter()
        .map(|view| {
            (
                view["key"].as_str().unwrap_or_default(),
                view["count"].as_u64().unwrap_or(99),
            )
        })
        .collect();
    assert_eq!(counts, [("waiting", 1), ("showing", 2)]);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_row_offers_what_its_reader_may_do_with_it(app: Application) -> laravel::Result<()> {
    let (cal, eve) = (account("Cal", CONTRIBUTOR).await?, account("Eve", EDITOR).await?);
    record(&cal, "Cal's", false).await?;
    record(&eve, "Eve's", true).await?;
    let row = |page: &Value, at: usize| {
        let row = &page["props"]["rows"][at];

        (
            row["locked"].as_bool().unwrap_or(false),
            row["cells"]["stands"].as_str().unwrap_or_default().to_owned(),
            row["cells"]["by"].as_str().unwrap_or_default().to_owned(),
            row["without"][0].as_str().unwrap_or_default().to_owned(),
        )
    };
    // What stands in the box of actions above the list.
    let actions = |page: &Value| {
        let actions = page["props"]["resource"]["bulk_actions"].as_array().cloned();

        actions
            .unwrap_or_default()
            .iter()
            .filter_map(|action| action["key"].as_str().map(str::to_owned))
            .collect::<Vec<_>>()
    };
    let text = str::to_owned;

    let page = Browser::of(&app, &cal).await.page(LIST).await;
    assert_eq!(actions(&page), ["delete"]);
    assert_eq!(row(&page, 0), (true, text("On the site"), text("Eve"), text("show")));
    assert_eq!(row(&page, 1), (false, text("Waiting"), text("Cal"), text("hide")));
    let page = Browser::of(&app, &eve).await.page(LIST).await;
    assert_eq!(actions(&page), ["show", "hide", "delete"]);
    assert_eq!(row(&page, 0), (false, text("On the site"), text("Eve"), text("show")));
    assert_eq!(row(&page, 1), (false, text("Waiting"), text("Cal"), text("hide")));

    Ok(())
}

#[laravel::test(app = common::create)]
async fn an_editor_shows_takes_down_and_deletes_several(app: Application) -> laravel::Result<()> {
    let (cal, eve) = (account("Cal", CONTRIBUTOR).await?, account("Eve", EDITOR).await?);
    let ids = [record(&cal, "One", false).await?, record(&cal, "Two", false).await?];
    let left = record(&eve, "Three", false).await?;
    let mut browser = Browser::of(&app, &eve).await;

    for (action, said, shown) in [
        ("show", "2 site notices on the site now.", 2),
        ("hide", "2 site notices taken down.", 0),
        ("delete", "2 site notices deleted.", 0),
    ] {
        browser.bulk(LIST, action, &ids).await.assert_redirect();
        assert_eq!(browser.told(LIST).await, said);
        assert_eq!(stored().await?.iter().filter(|record| record.showing).count(), shown);
    }
    let kept: Vec<i64> = stored().await?.iter().map(|record| record.id).collect();
    assert_eq!(kept, [left]);

    Ok(())
}
