//! A list with all its controls, and a form with most kinds of field.

mod common;

use common::*;
use laravel::db;
use laravel::testing::prelude::*;
use otwdesign_admin::capability::{ADMINISTRATOR, EDITOR, SUBSCRIBER};
use serde_json::json;

const LIST: &str = "/admin/books";

fn create() -> Application {
    with_samples().create()
}

/// The titles of the list at `path`.
async fn titles(browser: &mut Browser<'_>, path: &str) -> Vec<String> {
    let rows = browser.page(path).await["props"]["rows"].clone();

    rows.as_array()
        .into_iter()
        .flatten()
        .map(|row| row["cells"]["title"].as_str().unwrap_or_default().to_owned())
        .collect()
}

/// Adds a shelf with the form beside the list.
async fn put_up(browser: &mut Browser<'_>, name: &str) -> Reply {
    browser.saves("shelves/new", &[("name", name)]).await
}

/// Adds a shelf past its list, inside another one or at the top.
async fn shelf(name: &str, inside: Option<i64>) -> laravel::Result<i64> {
    db::table("shelves")
        .insert_get_id(db::values! { name: name, parent_id: inside }, "id")
        .await
}

/// The tree of shelves on the form of a new book: the name of each, and how deep it stands.
async fn tree(browser: &mut Browser<'_>) -> Vec<(String, usize)> {
    let fields = browser.page(&format!("{LIST}/new")).await["props"]["fields"].clone();
    let shelves = fields
        .as_array()
        .into_iter()
        .flatten()
        .find(|field| field["key"] == "shelves");
    let choices: Vec<(String, String, usize)> =
        serde_json::from_value(shelves.expect("a tree of shelves")["options"].clone()).expect("its choices");

    choices.into_iter().map(|(_, name, depth)| (name, depth)).collect()
}

#[laravel::test(app = create)]
async fn a_list_is_searched_sorted_and_narrowed(app: Application) -> laravel::Result<()> {
    let eve = user_in("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    put_up(&mut browser, "Kitchen").await.assert_redirect();
    let shelf = the_only("shelves").await?;
    let its_number = shelf.to_string();
    let on_it = [
        ("title", "Bread"),
        ("author", "Ada"),
        ("year", "1984"),
        ("shelves", its_number.as_str()),
    ];
    browser.saves(&format!("{LIST}/new"), &on_it).await.assert_redirect();
    let a_file = [
        ("title", "Atlas"),
        ("author", "Bob"),
        ("format", "file"),
        ("address", "/files/atlas.pdf"),
    ];
    browser.saves(&format!("{LIST}/new"), &a_file).await.assert_redirect();

    assert_eq!(titles(&mut browser, LIST).await, ["Atlas", "Bread"]);
    let on_the_shelf = format!("?filter%5Bshelf%5D={shelf}");
    for (question, found) in [
        ("?s=brea", vec!["Bread"]),
        ("?s=bob", vec!["Atlas"]),
        ("?orderby=year&order=desc", vec!["Bread", "Atlas"]),
        ("?view=file", vec!["Atlas"]),
        ("?view=paper", vec!["Bread"]),
        (on_the_shelf.as_str(), vec!["Bread"]),
    ] {
        assert_eq!(
            titles(&mut browser, &format!("{LIST}{question}")).await,
            found,
            "{question}"
        );
    }

    Ok(())
}

#[laravel::test(app = create)]
async fn a_form_judges_what_only_the_package_knows(app: Application) -> laravel::Result<()> {
    let eve = user_in("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    let new = format!("{LIST}/new");
    let book = |more: &[(&'static str, &'static str)]| [&[("title", "Bread"), ("author", "Ada")], more].concat();

    for (sent, field, says) in [
        (
            book(&[("year", "last")]),
            "year",
            "Enter a whole number for Year, in the digits 0 to 9.",
        ),
        (book(&[("year", "10000")]), "year", "Year can't be more than 9999."),
        // It shows when the format is a file, and is asked for then.
        (
            book(&[("format", "file"), ("address", "")]),
            "address",
            "Address of the file is required.",
        ),
        (
            book(&[("owner", "99")]),
            "owner",
            "Choose one of the options for Belongs to.",
        ),
        (book(&[("shelves", "99")]), "shelves", "Shelves"),
    ] {
        let said = browser.saves(&new, &sent).await.problem(field);
        assert!(said.contains(says), "{sent:?}: {said}");
    }
    let owner = eve.id.to_string();
    let good = [
        ("title", "Bread"),
        ("author", "Ada"),
        ("owner", owner.as_str()),
        ("tags", "rye, oven"),
    ];
    browser.saves(&new, &good).await.assert_redirect();
    let form = format!("{LIST}/{}/edit", the_only("books").await?);
    let form = browser.form(&form).await;
    assert_eq!(form.value("tags"), "rye, oven");
    assert_eq!(form.value("owner"), owner);
    let names = browser.get("/admin/book-tags?lookup=tags&s=ry").await;
    assert_eq!(names.json(), json!([["rye", 1]]));
    let sue = user_in("Sue", SUBSCRIBER).await?;
    let mut hers = Browser::of(&app, &sue).await;
    hers.get("/admin/book-tags?lookup=tags&s=ry").await.assert_forbidden();

    Ok(())
}

#[laravel::test(app = create)]
async fn a_lookup_asks_the_database_for_what_was_typed(app: Application) -> laravel::Result<()> {
    let eve = user_in("Eve", EDITOR).await?;
    user_in("Bob", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;

    let found = browser.page(&format!("{LIST}/new?lookup=owner&s=bo")).await["props"]["fields"].to_string();
    assert!(found.contains("Bob") && !found.contains("\"Eve\""), "{found}");

    Ok(())
}

#[laravel::test(app = create)]
async fn a_shelf_is_added_beside_its_list_and_has_a_name_of_its_own(app: Application) -> laravel::Result<()> {
    let eve = user_in("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    browser
        .get("/admin/shelves/new")
        .await
        .assert_redirect_to("/admin/shelves");
    put_up(&mut browser, "Kitchen").await.assert_redirect();
    let again = put_up(&mut browser, "Kitchen").await;
    assert_eq!(again.problem("name"), "There is a shelf with this name already.");

    let shelf = the_only("shelves").await?;
    let said = browser.bulk("shelves", "delete", &[shelf]).await;
    assert_eq!(said.notice(), "Shelves deleted: 1.");
    assert_eq!(db::table("shelves").count().await?, 0);

    // A command takes a shelf down, and the book that stood on it stays.
    put_up(&mut browser, "Hall").await.assert_redirect();
    let shelf = the_only("shelves").await?;
    let on_it = [("title", "Bread"), ("author", "Ada"), ("shelves", &shelf.to_string())];
    browser.saves(&format!("{LIST}/new"), &on_it).await.assert_redirect();
    assert_eq!(db::table("book_shelf").count().await?, 1);
    assert_eq!(handbook_samples::shelves::take_down(vec![shelf]).await?, 1);
    assert_eq!(db::table("book_shelf").count().await?, 0);
    assert_eq!(titles(&mut browser, LIST).await, ["Bread"]);

    Ok(())
}

/// The shelves that stood inside one that is deleted move to the top, where the form of a book has them. What was put on
/// them stays there.
#[laravel::test(app = create)]
async fn a_shelf_inside_a_deleted_one_moves_to_the_top(app: Application) -> laravel::Result<()> {
    let eve = user_in("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    let (kitchen, hall) = (shelf("Kitchen", None).await?, shelf("Hall", None).await?);
    let bread = shelf("Bread", Some(kitchen)).await?;
    let maps = shelf("Maps", Some(hall)).await?;
    for id in [bread, maps] {
        db::table("book_shelf")
            .insert(db::values! { book_id: 1, shelf_id: id })
            .await?;
    }
    let at = |name: &str, depth| (name.to_owned(), depth);
    let whole = [at("Hall", 0), at("Maps", 1), at("Kitchen", 0), at("Bread", 1)];
    assert_eq!(tree(&mut browser).await, whole);

    let said = browser.bulk("shelves", "delete", &[kitchen]).await;
    assert_eq!(said.notice(), "Shelves deleted: 1.");
    assert_eq!(tree(&mut browser).await, [at("Bread", 0), at("Hall", 0), at("Maps", 1)]);
    assert_eq!(handbook_samples::shelves::take_down(vec![hall]).await?, 1);
    assert_eq!(tree(&mut browser).await, [at("Bread", 0), at("Maps", 0)]);
    assert_eq!(db::table("book_shelf").count().await?, 2);

    // One that is deleted together with what it stands in is gone.
    let hall = shelf("Hall", None).await?;
    let coats = shelf("Coats", Some(hall)).await?;
    assert_eq!(handbook_samples::shelves::take_down(vec![hall, coats]).await?, 2);
    assert_eq!(tree(&mut browser).await, [at("Bread", 0), at("Maps", 0)]);

    Ok(())
}

/// Each row of the list of shelves: a dash for each step below the top, and brackets where it is shown again.
async fn listed(browser: &mut Browser<'_>, path: &str) -> Vec<String> {
    let rows = browser.page(path).await["props"]["rows"].clone();
    let shown = |row: &serde_json::Value| {
        let level = row["level"].as_u64().unwrap_or_default();
        let name = format!(
            "{}{}",
            "-".repeat(level as usize),
            row["cells"]["name"].as_str().unwrap_or_default()
        );

        if row["again"] == true {
            format!("({name})")
        } else {
            name
        }
    };

    rows.as_array().into_iter().flatten().map(shown).collect()
}

#[laravel::test(app = create)]
async fn a_shelf_is_listed_after_the_one_it_stands_in(app: Application) -> laravel::Result<()> {
    let eve = user_in("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    assert_eq!(listed(&mut browser, "/admin/shelves").await, Vec::<String>::new());
    let (kitchen, hall) = (shelf("Kitchen", None).await?, shelf("Hall", None).await?);
    for name in ["Bread", "Tea"] {
        shelf(name, Some(kitchen)).await?;
    }
    shelf("Maps", Some(hall)).await?;
    let whole = ["Hall", "-Maps", "Kitchen", "-Bread", "-Tea"];
    assert_eq!(listed(&mut browser, "/admin/shelves").await, whole);

    // The second page begins inside the kitchen, and shows it once more.
    for number in 10..30 {
        shelf(&format!("Jam {number}"), Some(kitchen)).await?;
    }
    let first = listed(&mut browser, "/admin/shelves").await;
    assert_eq!((first.len(), first[19].as_str()), (20, "-Jam 25"));
    assert_eq!(
        listed(&mut browser, "/admin/shelves?paged=2").await,
        ["(Kitchen)", "-Jam 26", "-Jam 27", "-Jam 28", "-Jam 29", "-Tea"]
    );

    Ok(())
}

/// It would be in no tree: the tree begins at the top.
#[laravel::test(app = create)]
async fn a_shelf_does_not_stand_inside_itself(app: Application) -> laravel::Result<()> {
    let eve = user_in("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    let hall = shelf("Hall", None).await?;
    let at = format!("/admin/shelves/{hall}/edit");
    let itself = hall.to_string();
    let fields = [("name", "Hall"), ("parent", itself.as_str())];
    let said = browser.saves(&at, &fields).await;
    assert_eq!(said.problem("parent"), "A shelf can't stand inside itself.");
    assert_eq!(tree(&mut browser).await, [("Hall".to_owned(), 0)]);

    Ok(())
}

/// The tree has the shelves at the top and those right inside them, and none that stands deeper.
#[laravel::test(app = create)]
async fn a_shelf_with_others_inside_stays_at_the_top(app: Application) -> laravel::Result<()> {
    let eve = user_in("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    let (kitchen, hall) = (shelf("Kitchen", None).await?, shelf("Hall", None).await?);
    let bread = shelf("Bread", Some(kitchen)).await?;
    let whole = tree(&mut browser).await;
    let [of_kitchen, of_hall, of_bread] = [kitchen, hall, bread].map(|id| format!("/admin/shelves/{id}/edit"));
    let (in_hall, in_bread) = (hall.to_string(), bread.to_string());

    let fields = [("name", "Kitchen"), ("parent", in_hall.as_str())];
    let said = browser.saves(&of_kitchen, &fields).await;
    assert_eq!(
        said.problem("parent"),
        "There are shelves inside this one, so it can only stand at the top."
    );
    // One that stands inside another isn't offered.
    let fields = [("name", "Hall"), ("parent", in_bread.as_str())];
    let said = browser.saves(&of_hall, &fields).await.problem("parent");
    assert!(said.contains("Stands in"), "{said}");
    assert_eq!(tree(&mut browser).await, whole);

    // One with others inside gets another name, and one without any another place.
    let fields = [("name", "Pantry"), ("parent", "")];
    browser.saves(&of_kitchen, &fields).await.assert_redirect();
    let fields = [("name", "Bread"), ("parent", in_hall.as_str())];
    browser.saves(&of_bread, &fields).await.assert_redirect();
    let at = |name: &str, depth| (name.to_owned(), depth);
    assert_eq!(
        tree(&mut browser).await,
        [at("Hall", 0), at("Bread", 1), at("Pantry", 0)]
    );

    Ok(())
}

#[laravel::test(app = create)]
async fn the_books_of_somebody_who_is_deleted_go_to_whoever_is_chosen_or_are_nobodys(
    app: Application,
) -> laravel::Result<()> {
    let ada = user_in("Ada", ADMINISTRATOR).await?;
    let (ben, eve) = (user_in("Ben", SUBSCRIBER).await?, user_in("Eve", SUBSCRIBER).await?);
    for (title, owner) in [("Emma", ben.id), ("Ulysses", ben.id), ("Dracula", eve.id)] {
        let book =
            db::values! { title: title, author: "Somebody", year: 0, format: "paper", tags: "", owner_id: owner };
        db::table("books").insert(book).await?;
    }
    let owners = async || -> laravel::Result<Vec<Option<i64>>> { db::table("books").pluck("owner_id").await };

    let mut browser = Browser::of(&app, &ada).await;
    let asks = browser.card(&format!("users/delete?ids={}", ben.id)).await;
    assert!(asks.text().contains("2 books"), "{}", asks.text());
    let nothing = browser.presses(&asks, "delete", &[]).await;
    assert!(
        nothing.problem("to").contains("Choose who gets it"),
        "{:?}",
        nothing.problems()
    );
    browser.presses(&asks, "delete", &[("to", &eve.id.to_string())]).await;
    assert_eq!(owners().await?, [Some(eve.id); 3]);

    let asks = browser.card(&format!("users/delete?ids={}", eve.id)).await;
    assert!(asks.text().contains("3 books"), "{}", asks.text());
    browser.presses(&asks, "delete", &[("to", ":nobody")]).await;
    assert_eq!(owners().await?, [None; 3]);

    Ok(())
}
