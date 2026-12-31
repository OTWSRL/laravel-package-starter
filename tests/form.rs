//! What the form takes and what it refuses, each in the words a person reads.

mod common;

use common::*;
use laravel::testing::prelude::*;
use otwdesign_admin::capability::EDITOR;

#[laravel::test(app = common::create)]
async fn a_form_says_what_is_wrong_beside_the_field(app: Application) -> laravel::Result<()> {
    let eve = user_in("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    let new = format!("{LIST}/new");
    let long = "é".repeat(121);

    for (changes, field, says) in [
        (vec![("message", "Closed.")], "title", "Title is required."),
        (vec![("title", "Closed")], "message", "Message is required."),
        (
            vec![("title", long.as_str()), ("message", "Closed.")],
            "title",
            "Title can be at most 120 characters.",
        ),
        (
            vec![
                ("title", "Closed"),
                ("message", "Closed."),
                ("ends_at", "2020-01-01T10:00"),
            ],
            "ends_at",
            "This time is over already. Choose a later one.",
        ),
    ] {
        assert_eq!(browser.saves(&new, &changes).await.problem(field), says);
    }
    assert!(stored().await?.is_empty());

    Ok(())
}

#[laravel::test(app = common::create)]
async fn what_fits_is_kept_letter_by_letter(app: Application) -> laravel::Result<()> {
    let eve = user_in("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    let (title, message) = ("🌍".repeat(120), "é🌍 <b>\n".repeat(62));

    browser
        .saves(
            &format!("{LIST}/new"),
            &[("title", &title), ("message", message.trim())],
        )
        .await
        .assert_redirect();
    let stored = stored().await?;
    assert_eq!((&*stored[0].title, &*stored[0].message), (&*title, message.trim()));

    Ok(())
}

/// The box holds a time of the site's zone, the admin's, or of this package's own where it has one, and the table the
/// moment.
#[laravel::test]
async fn a_time_is_the_one_on_the_clock_of_the_zone_that_counts() -> laravel::Result<()> {
    for (set, moment) in [
        (vec![], "2099-07-01T18:00:00Z"),
        (vec![("ADMIN_TIMEZONE", "Europe/Rome")], "2099-07-01T16:00:00Z"),
        (
            vec![("ADMIN_TIMEZONE", "Europe/Rome"), ("SITE_NOTICES_TIMEZONE", "")],
            "2099-07-01T16:00:00Z",
        ),
        (
            vec![
                ("ADMIN_TIMEZONE", "Europe/Rome"),
                ("SITE_NOTICES_TIMEZONE", "Asia/Tokyo"),
            ],
            "2099-07-01T09:00:00Z",
        ),
    ] {
        ends_at(&set, moment).await?;
    }

    Ok(())
}

/// Types six in the evening on a site that has `set` in its environment, and looks which `moment` it is.
async fn ends_at(set: &[(&str, &str)], moment: &str) -> laravel::Result<()> {
    let app = set
        .iter()
        .fold(builder(), |app, (name, value)| app.with_env(*name, *value))
        .create();

    app.scope(async || {
        let eve = user_in("Eve", EDITOR).await?;
        let mut browser = Browser::of(&app, &eve).await;
        browser
            .saves(
                &format!("{LIST}/new"),
                &[
                    ("title", "Closed"),
                    ("message", "Closed."),
                    ("ends_at", "2099-07-01T18:00"),
                ],
            )
            .await
            .assert_redirect();
        let id = stored().await?[0].id;

        let ends: Option<laravel::time::Timestamp> = laravel::db::table("site_notices").value("ends_at").await?;
        assert_eq!(ends.expect("a time").to_string(), moment, "{set:?}");
        assert_eq!(browser.form(&form_of(id)).await.value("ends_at"), "2099-07-01T18:00");
        assert_eq!(browser.list(LIST).await.column("ends_at"), ["2099/07/01 at 18:00"]);

        Ok(())
    })
    .await
}

#[laravel::test(app = common::create)]
async fn a_form_somebody_else_saved_meanwhile_is_not_saved_over_it(app: Application) -> laravel::Result<()> {
    let eve = user_in("Eve", EDITOR).await?;
    let id = record(&eve, "First", false).await?;
    let (mut one, mut other) = (Browser::of(&app, &eve).await, Browser::of(&app, &eve).await);
    let (as_one_saw_it, as_the_other_did) = (one.form(&form_of(id)).await, other.form(&form_of(id)).await);

    one.sends(&as_one_saw_it, &[("title", "One")]).await;
    let told = other.sends(&as_the_other_did, &[("title", "The other")]).await;

    assert_eq!(stored().await?[0].title, "One");
    assert_eq!(
        told.notice(),
        "Somebody else saved this site notice after you opened it, so yours isn't saved yet."
    );

    Ok(())
}

/// Its time may be over and the rest of it is changed all the same.
#[laravel::test(app = common::create)]
async fn a_record_whose_time_is_over_can_be_changed_and_not_shown(app: Application) -> laravel::Result<()> {
    let eve = user_in("Eve", EDITOR).await?;
    let id = record(&eve, "Over", false).await?;
    let was: laravel::time::Timestamp = "2026-01-02T03:04:05Z".parse().expect("a moment");
    laravel::db::table("site_notices")
        .update(laravel::db::values! { ends_at: was })
        .await?;
    let mut browser = Browser::of(&app, &eve).await;

    assert_eq!(
        browser.bulk(LIST, "show", &[id]).await.notice(),
        "The time of a site notice you ticked is over, so none was shown. Give it a later one first."
    );
    // The box has whole minutes and this moment has seconds. A time that nobody touched is still the one it was.
    browser.saves(&form_of(id), &[("title", "Over, and changed")]).await;
    assert_eq!(stored().await?[0].title, "Over, and changed");
    let ends: Option<laravel::time::Timestamp> = laravel::db::table("site_notices").value("ends_at").await?;
    assert_eq!(ends, Some(was));

    Ok(())
}

#[laravel::test(app = common::create)]
async fn what_is_no_number_is_no_record(app: Application) -> laravel::Result<()> {
    let eve = user_in("Eve", EDITOR).await?;
    let id = record(&eve, "First", false).await?;
    let mut browser = Browser::of(&app, &eve).await;

    for made_up in [format!("0{id}"), format!("+{id}"), "x".to_owned(), (id + 1).to_string()] {
        browser.get(&format!("{LIST}/{made_up}/edit")).await.assert_not_found();
    }
    let said = browser.bulk(LIST, "delete", &[id + 1]).await;
    assert_eq!(said.notice(), "Those site notices are gone already.");

    Ok(())
}
