//! Who may do what.

mod common;

use common::*;
use laravel::testing::prelude::*;
use otwdesign_admin::capability::{ADMINISTRATOR, CONTRIBUTOR, EDITOR, SUBSCRIBER};

#[laravel::test(app = common::create)]
async fn whoever_cant_publish_writes_a_record_that_waits(app: Application) -> laravel::Result<()> {
    let cal = user_in("Cal", CONTRIBUTOR).await?;
    let mut browser = Browser::of(&app, &cal).await;

    let form = browser.page(&format!("{LIST}/new")).await;
    let fields: Vec<&str> = form["props"]["fields"]
        .as_array()
        .expect("fields")
        .iter()
        .filter_map(|field| field["key"].as_str())
        .collect();
    assert_eq!(fields, ["title", "message", "ends_at"], "no box that shows it");

    // The box is sent all the same, as somebody would who writes the request by hand.
    browser
        .saves(
            &format!("{LIST}/new"),
            &[("title", "Closed"), ("message", "Closed on Friday."), ("showing", "1")],
        )
        .await
        .assert_redirect();

    let stored = stored().await?;
    assert_eq!(stored.len(), 1);
    assert_eq!((stored[0].user_id, stored[0].showing), (Some(cal.id), false));
    assert_eq!(laravel_site_notices::showing().await?, []);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn whoever_publishes_shows_one_as_they_write_it(app: Application) -> laravel::Result<()> {
    let eve = user_in("Eve", EDITOR).await?;
    let mut browser = Browser::of(&app, &eve).await;

    browser
        .saves(
            &format!("{LIST}/new"),
            &[("title", "Closed"), ("message", "Closed on Friday."), ("showing", "1")],
        )
        .await
        .assert_redirect();

    let showing = laravel_site_notices::showing().await?;
    assert_eq!(showing.len(), 1);
    assert_eq!(
        (showing[0].title.as_str(), showing[0].message.as_str()),
        ("Closed", "Closed on Friday.")
    );

    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_writer_changes_their_own_while_it_waits_and_no_other(app: Application) -> laravel::Result<()> {
    let (cal, eve) = (user_in("Cal", CONTRIBUTOR).await?, user_in("Eve", EDITOR).await?);
    let own = record(&cal, "Own", false).await?;
    let shown = record(&cal, "Shown", true).await?;
    let others = record(&eve, "Others", false).await?;
    let (mut browser, mut editor) = (Browser::of(&app, &cal).await, Browser::of(&app, &eve).await);

    browser
        .saves(&form_of(own), &[("title", "Own, again")])
        .await
        .assert_redirect();
    for id in [shown, others] {
        browser.get(&form_of(id)).await.assert_forbidden();
        // The form of somebody who has it, sent as one would who knows the address.
        let form = editor.form(&form_of(id)).await;
        browser.sends(&form, &[("title", "Mine now")]).await.assert_forbidden();
    }

    let titles: Vec<String> = stored().await?.into_iter().map(|record| record.title).collect();
    assert_eq!(titles, ["Own, again", "Shown", "Others"]);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_writer_ticks_everything_and_nothing_of_it_is_done(app: Application) -> laravel::Result<()> {
    let (cal, eve) = (user_in("Cal", CONTRIBUTOR).await?, user_in("Eve", EDITOR).await?);
    let own = record(&cal, "Own", false).await?;
    let others = record(&eve, "Others", false).await?;
    let mut browser = Browser::of(&app, &cal).await;

    // Neither is theirs to say, their own included.
    for action in ["show", "hide", "publish"] {
        browser.bulk(LIST, action, &[own]).await.assert_forbidden();
    }
    assert_eq!(
        browser.bulk(LIST, "delete", &[own, others]).await.notice(),
        "1 of the site notices you ticked can't be deleted by you, so none was. You can delete your own while they \
         wait."
    );
    assert_eq!(stored().await?.len(), 2);

    let said = browser.bulk(LIST, "delete", &[own]).await;
    assert_eq!(said.notice(), "1 site notice deleted.");
    assert_eq!(stored().await?.len(), 1);

    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_subscriber_finds_nothing_and_a_guest_is_sent_to_sign_in(app: Application) -> laravel::Result<()> {
    let sue = user_in("Sue", SUBSCRIBER).await?;
    let (mut browser, mut guest) = (Browser::of(&app, &sue).await, Browser::new(&app));

    for path in [LIST.to_owned(), format!("{LIST}/new"), SETTINGS.to_owned()] {
        browser.get(&path).await.assert_forbidden();
        guest.get(&path).await.assert_redirect_to("/admin/login");
    }
    let menu = browser.page("").await["props"]["admin"]["menu"].to_string();
    assert!(!menu.contains("site-notices"), "{menu}");

    Ok(())
}

#[laravel::test(app = common::create)]
async fn the_settings_are_an_administrators(app: Application) -> laravel::Result<()> {
    let (ada, eve) = (user_in("Ada", ADMINISTRATOR).await?, user_in("Eve", EDITOR).await?);

    let form = Browser::of(&app, &ada).await.form(SETTINGS).await;
    let mut browser = Browser::of(&app, &eve).await;
    browser.get(SETTINGS).await.assert_forbidden();
    let hers = [("tells", "1"), ("address", "eve@example.test")];
    browser.sends(&form, &hers).await.assert_forbidden();

    Ok(())
}

/// A database may give a number that was a deleted account's to the next one.
#[laravel::test(app = common::create)]
async fn the_records_of_a_deleted_account_are_nobodys(app: Application) -> laravel::Result<()> {
    let cal = user_in("Cal", CONTRIBUTOR).await?;
    let waits = record(&cal, "Closed", false).await?;
    let number = cal.id;
    cal.delete().await?;
    assert_eq!(stored().await?[0].user_id, None);

    let new = user_in("New", CONTRIBUTOR).await?;
    laravel::db::table("users")
        .filter(laravel::db::col("id").eq(new.id))
        .update(laravel::db::values! { id: number })
        .await?;
    let mut new = User::find(number).await?.expect("the account with the old number");
    spatie_permission::HasRoles::assign_role(&new, CONTRIBUTOR).await?;
    new.refresh().await?;
    let mut browser = Browser::of(&app, &new).await;
    browser.get(&form_of(waits)).await.assert_forbidden();

    Ok(())
}
