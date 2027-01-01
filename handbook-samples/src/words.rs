//! The texts of the notes, for whoever looks for the same words in every text of a site. And such a command.

use laravel::console::{Console, command};
use laravel::container::Registrar;
use laravel::db::{self, Values, col};
use otwdesign_admin::{Admin, Piece, RegistersAdmin, Text, Texts, stored_as_written, transaction_within};

use crate::TAKES;

pub(crate) fn register(app: &mut Registrar) {
    app.admin().texts(NoteTexts);
}

/// The texts of the notes. This package keeps them, so only it knows where they are.
struct NoteTexts;

/// A column that holds what somebody wrote.
struct Column {
    table: &'static str,
    name: &'static str,
    /// The column with the number of the note.
    note: &'static str,
    /// What a text of it is called, in front of that number.
    called: &'static str,
}

const fn column(table: &'static str, name: &'static str, note: &'static str, called: &'static str) -> Column {
    Column {
        table,
        name,
        note,
        called,
    }
}

/// All of them: what the notes say, what they said before, and what somebody typed and didn't save.
const COLUMNS: [Column; 6] = [
    column("notes", "title", "id", "The title of note"),
    column("notes", "body", "id", "The text of note"),
    column("note_versions", "title", "note_id", "An earlier title of note"),
    column("note_versions", "body", "note_id", "An earlier text of note"),
    column("note_autosaves", "title", "note_id", "An unsaved title of note"),
    column("note_autosaves", "body", "note_id", "An unsaved text of note"),
];

/// How many rows one statement looks through.
const A_LOOK: u64 = 100;

impl Texts for NoteTexts {
    fn id(&self) -> &str {
        "notes"
    }

    async fn holding(&self, words: &str, piece: &Piece) -> laravel::Result<Vec<Text>> {
        let (first, mut behind) = piece.behind().map_or(Ok((0, 0)), place)?;
        for (nth, column) in COLUMNS.iter().enumerate().skip(first) {
            while let Some(last) = a_look_ends_at(column.table, behind).await? {
                let found: Vec<(i64, i64, String)> = db::table(column.table)
                    .filter(col("id").gt(behind) & col("id").le(last) & col(column.name).contains(words))
                    .order_by("id")
                    .limit(piece.at_most() as u64)
                    .use_write_connection()
                    .select(["id", column.note, column.name])
                    .get()
                    .await?;
                if !found.is_empty() {
                    return Ok(found
                        .into_iter()
                        .map(|(id, note, text)| {
                            Text::new(format!("{nth}.{id}"), format!("{} {note}", column.called), text)
                        })
                        .collect());
                }
                behind = last;
            }
            behind = 0;
        }

        Ok(Vec::new())
    }

    async fn rewrite(&self, text: &Text, new: &str) -> laravel::Result<bool> {
        let (nth, id) = place(text.key())?;
        let Column { table, name, .. } = COLUMNS[nth];

        transaction_within(TAKES, async |tx| {
            let row = || db::table(table).filter(col("id").eq(id));
            let says: Option<String> = row().lock_for_update().value(name).await?;
            // Compared here, letter for letter. A database may take `A` for `a`.
            if says.as_deref() != Some(text.text()) {
                return Ok(false);
            }
            row().update(Values::new().set(name, new)).await?;
            if !stored_as_written(tx, table, name, "id", id, new).await? {
                // The error ends the transaction, and the old text stays.
                return Err(laravel::Error::msg("the new text doesn't fit"));
            }

            Ok(true)
        })
        .await
    }
}

/// The column and the row that a key such as `3.12` names.
fn place(key: &str) -> laravel::Result<(usize, i64)> {
    key.split_once('.')
        .and_then(|(nth, id)| Some((nth.parse().ok()?, id.parse().ok()?)))
        .filter(|(nth, _)| *nth < COLUMNS.len())
        .ok_or_else(|| laravel::Error::msg(format!("`{key}` is no text of a note")))
}

/// The id of the last of the next hundred rows. `None` when there are no more.
async fn a_look_ends_at(table: &'static str, behind: i64) -> laravel::Result<Option<i64>> {
    let ids = db::table(table)
        .filter(col("id").gt(behind))
        .order_by("id")
        .limit(A_LOOK)
        .use_write_connection()
        .pluck::<i64>("id")
        .await?;

    Ok(ids.last().copied())
}

/// Replace words in every text of the site, such as its old address.
#[command("words:replace")]
async fn replace(
    console: &mut Console,
    /// The words as they stand there
    old: String,
    /// What takes their place
    new: String,
    /// Write it. Without this, the texts are only listed
    #[arg(long)]
    write: bool,
) -> laravel::Result<u8> {
    // So do all words when the old ones are empty.
    if new.contains(&old) {
        console
            .error("The new words hold the old ones, and a second run would replace them again. Nothing was changed.");

        return Ok(1);
    }
    let mut texts = laravel::resolve::<Admin>().await?.texts_holding(&old);
    let (mut any, mut left) = (false, false);
    loop {
        let found = match texts.next().await {
            Ok(Some(found)) => found,
            Ok(None) => break,
            // One package can't be gone through. The next round begins with the one behind it.
            Err(error) => {
                console.error(format!("{error:#}"));
                left = true;
                continue;
            }
        };
        any = true;
        for text in found {
            let which = format!("{}: {}", text.package(), text.title());
            if !write {
                console.line(which);
                continue;
            }
            let failed = match text.rewrite(&text.text().replace(&old, &new)).await {
                Ok(true) => {
                    console.line(format!("{which}: written"));
                    continue;
                }
                Ok(false) => format!("{which}: somebody changed it just now. Run this again."),
                Err(error) => format!("{error:#}"),
            };
            console.error(failed);
            left = true;
        }
    }
    if !any && !left {
        console.line("Nothing holds these words.");
    }

    Ok(u8::from(left))
}
