//! What the form takes and what it refuses, each in the words a person reads.

mod common;

use common::*;
use laravel::testing::prelude::*;
use otwdesign_admin::capability::EDITOR;

#[laravel::test(app = common::create)]
async fn a_form_says_what_is_wrong_beside_the_field(app: Application) -> laravel::Result<()> {
    let eve = account("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;
    let new = format!("{LIST}/new");
    let long = "é".repeat(121);

    for (changes, says) in [
        (vec![("message", "Closed.")], r#""title":["Title is required."]"#),
        (vec![("title", "Closed")], r#""message":["Message is required."]"#),
        (
            vec![("title", long.as_str()), ("message", "Closed.")],
            r#""title":["Title can be at most 120 characters."]"#,
        ),
        (
            vec![
                ("title", "Closed"),
                ("message", "Closed."),
                ("ends_at", "2020-01-01T10:00"),
            ],
            r#""ends_at":["This time is over already. Choose a later one."]"#,
        ),
    ] {
        let said = refused(browser.saves(&new, &changes).await);
        assert!(said.contains(says), "{said}");
    }
    assert!(stored().await?.is_empty());

    Ok(())
}

#[laravel::test(app = common::create)]
async fn what_fits_is_kept_letter_by_letter(app: Application) -> laravel::Result<()> {
    let eve = account("Eve", EDITOR).await?;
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

/// The box holds a time of the zone that is set, and the table the moment.
#[laravel::test]
async fn a_time_is_the_one_on_the_clock_of_the_zone_that_is_set() -> laravel::Result<()> {
    let app = builder().with_env("SITE_NOTICES_TIMEZONE", "Europe/Rome").create();

    app.scope(async || {
        let eve = account("Eve", EDITOR).await?;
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
        assert_eq!(ends.expect("a time").to_string(), "2099-07-01T16:00:00Z");
        let form = browser.page(&form_of(id)).await;
        assert_eq!(form["props"]["values"]["ends_at"], "2099-07-01T18:00");
        let list = browser.page(LIST).await;
        assert_eq!(
            list["props"]["rows"][0]["cells"]["ends_at"], "2099/07/01 at 18:00",
            "{list}"
        );

        Ok(())
    })
    .await
}

#[laravel::test(app = common::create)]
async fn a_form_somebody_else_saved_meanwhile_is_not_saved_over_it(app: Application) -> laravel::Result<()> {
    let eve = account("Eve", EDITOR).await?;
    let id = record(&eve, "First", false).await?;
    let (mut one, mut other) = (Browser::of(&app, &eve).await, Browser::of(&app, &eve).await);
    let (as_one_saw_it, as_the_other_did) = (one.form(&form_of(id)).await, other.form(&form_of(id)).await);

    one.sends(&form_of(id), &as_one_saw_it, &[("title", "One")]).await;
    other
        .sends(&form_of(id), &as_the_other_did, &[("title", "The other")])
        .await
        .assert_redirect_to(form_of(id));

    assert_eq!(stored().await?[0].title, "One");
    assert_eq!(
        other.told(LIST).await,
        "Site notice was changed after this form was opened, so nothing was saved. The form shows it as it is now: \
         make your change again."
    );

    Ok(())
}

/// Its time may be over and the rest of it is changed all the same.
#[laravel::test(app = common::create)]
async fn a_record_whose_time_is_over_can_be_changed_and_not_shown(app: Application) -> laravel::Result<()> {
    let eve = account("Eve", EDITOR).await?;
    let id = record(&eve, "Over", false).await?;
    let was: laravel::time::Timestamp = "2026-01-02T03:04:05Z".parse().expect("a moment");
    laravel::db::table("site_notices")
        .update(laravel::db::values! { ends_at: was })
        .await?;
    let mut browser = Browser::of(&app, &eve).await;

    browser.bulk(LIST, "show", &[id]).await.assert_redirect();
    assert_eq!(
        browser.told(LIST).await,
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
    let eve = account("Eve", EDITOR).await?;
    let id = record(&eve, "First", false).await?;
    let mut browser = Browser::of(&app, &eve).await;

    for made_up in [format!("0{id}"), format!("+{id}"), "x".to_owned(), (id + 1).to_string()] {
        browser.get(&format!("{LIST}/{made_up}/edit")).await.assert_not_found();
    }
    browser.bulk(LIST, "delete", &[id + 1]).await.assert_redirect();
    assert_eq!(browser.told(LIST).await, "Those site notices are gone already.");

    Ok(())
}
