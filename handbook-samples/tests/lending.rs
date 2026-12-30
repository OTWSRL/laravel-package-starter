//! What follows a change: an event, a job, mails, a command.

mod common;

use common::*;
use handbook_samples::lending::{Letter, lend, send_code, take_back, tell_managers};
use laravel::mail::Message;
use laravel::testing::prelude::*;
use laravel::time::{Timestamp, ToSpan};
use laravel::{db, mail, queue};
use otwdesign_admin::capability::{ADMINISTRATOR, EDITOR};

fn create() -> Application {
    with_samples().create()
}

async fn book(title: &str) -> laravel::Result<i64> {
    db::table("books")
        .insert_get_id(
            db::values! { title: title, author: "Jane Austen", year: 1815, format: "paper", tags: "" },
            "id",
        )
        .await
}

#[laravel::test(app = create)]
async fn a_loan_sends_one_letter_and_a_refused_one_none() -> laravel::Result<()> {
    let emma = book("Emma").await?;
    let letters = mail::fake();
    assert!(lend(emma, "ben@example.test".to_owned()).await?);
    assert!(!lend(emma, "eve@example.test".to_owned()).await?);
    letters.assert_sent_times::<Message>(1);
    assert_eq!(take_back(emma).await?, 1);
    // A job that was made before the book came back finds nothing to write.
    let loan: Option<i64> = db::table("loans").value("id").await?;
    let late = Letter {
        loan: loan.unwrap_or_default(),
    };
    late.dispatch().await?;
    letters.assert_sent_times::<Message>(1);
    assert!(lend(emma, "eve@example.test".to_owned()).await?);

    Ok(())
}

#[laravel::test(app = create)]
async fn a_change_that_is_undone_sends_nothing() -> laravel::Result<()> {
    let jobs = queue::fake();
    let undone = db::transaction(async |_| {
        Letter { loan: 1 }.dispatch().await?;

        Err::<(), _>(laravel::Error::msg("no"))
    });
    assert!(undone.await.is_err());
    jobs.assert_not_pushed::<Letter>();

    Ok(())
}

#[laravel::test(app = create)]
async fn a_change_with_a_time_of_its_own_is_refused_inside_another() -> laravel::Result<()> {
    let emma = book("Emma").await?;
    let inside = db::transaction(async |_| lend(emma, "ben@example.test".to_owned()).await);
    assert!(inside.await.is_err());

    Ok(())
}

#[laravel::test(app = create)]
async fn late_readers_are_written_to(app: Application) -> laravel::Result<()> {
    let (emma, other) = (book("Emma").await?, book("Persuasion").await?);
    let letters = mail::fake();
    lend(emma, "ben@example.test".to_owned()).await?;
    app.travel((24 * 30).hours());
    lend(other, "eve@example.test".to_owned()).await?;
    app.command("lending:remind").await.assert_exit_code(0);
    letters.assert_sent_times::<Message>(3);

    Ok(())
}

/// Seven in the morning is five o'clock UTC there in summer, and six in winter.
#[laravel::test(app = create)]
async fn late_readers_are_written_to_in_their_morning(app: Application) -> laravel::Result<()> {
    let moment = |text: &str| text.parse::<Timestamp>().expect("a moment");
    let letters = mail::fake();
    let emma = book("Emma").await?;
    app.travel_to(moment("2030-06-01T12:00:00Z"));
    lend(emma, "ben@example.test".to_owned()).await?;

    let mut sent = Vec::new();
    for hour in [
        "2030-07-15T04:00:00Z",
        "2030-07-15T05:00:00Z",
        "2030-12-15T05:00:00Z",
        "2030-12-15T06:00:00Z",
    ] {
        app.travel_to(moment(hour));
        app.command("schedule:run").await.assert_successful();
        sent.push(letters.sent::<Message>().len());
    }
    assert_eq!(sent, [1, 2, 2, 3], "one letter was sent when the book was lent");

    Ok(())
}

#[laravel::test(app = create)]
async fn a_code_is_sent_where_mail_reaches_people_and_nowhere_else() -> laravel::Result<()> {
    // The tests' application writes its mail into the log.
    assert!(!send_code("ben@example.test", "123456").await?);

    Ok(())
}

#[laravel::test(app = create)]
async fn whoever_manages_users_is_told(app: Application) -> laravel::Result<()> {
    let letters = mail::fake();
    account("Ada", ADMINISTRATOR).await?;
    account("Eve", EDITOR).await?;
    tell_managers::<Account>("Mail goes out by another service now.").await?;
    letters.assert_queued_times::<Message>(1);
    let queued = letters.queued::<Message>();
    let text = queued[0].text().unwrap_or_default();
    assert!(text.ends_with("https://example.test/admin/settings/weather"), "{text}");
    app.get("/healthy").await.assert_ok();

    Ok(())
}

/// Whoever lends a book waits for somebody who is lending it, and then finds that loan.
#[laravel::test]
async fn a_book_goes_to_one_reader() -> laravel::Result<()> {
    let own = own("handbook_samples_lending").await?;
    own.app
        .scope(async || {
            let emma = book("Emma").await?;
            while_it_waits(
                "books",
                emma,
                async || {
                    let now = laravel::now().timestamp();
                    db::table("loans")
                        .insert(db::values! { book_id: emma, reader: "ben@example.test", lent_at: now })
                        .await
                        .map(drop)
                },
                async { assert!(!lend(emma, "eve@example.test".to_owned()).await.unwrap()) },
            )
            .await?;
            assert_eq!(db::table("loans").count().await?, 1);

            Ok::<_, laravel::Error>(())
        })
        .await?;

    own.drop().await
}
