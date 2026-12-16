//! The store of app: one Turso file of its own.
//!
//! app owns no aggregate and writes no event. Its file holds what it derives
//! from the api's events: the read models its pages are read from ([`Db`])
//! and, in evento's tables next to them, the cursor of each subscription
//! that fills them. Nothing in it is written anywhere else, so a file that
//! is lost is built again from the api, and each replica of app keeps its
//! own.
//!
//! It is opened for several writers at once (Turso's MVCC): a subscription
//! writes its read model and its cursor while the pages read.
//!
//! The schema is created by migrations alone ([`migrate`], the `migrate`
//! command); `serve` only opens what they left ([`open`]).

use std::path::Path;

use anyhow::{Context, Result};
use evento::Turso;
use evento::turso::migrate::{Migration, Migrations};
use evento::turso::turso::Connection;
/// The read models' side of the store: the tables next to evento's, read by
/// the pages and written by the subscriptions.
pub use timada_core::db::Db;

pub type Store = Turso;

/// The tables of app, next to evento's in the same file. Append only: a
/// migration that was released is never edited.
pub const MIGRATIONS: Migrations<'static> = Migrations::new("imkitchen-app", &APPLIED);

/// Each migration of app, in the order they are applied.
const APPLIED: [Migration<'static>; 13] = [
    Migration::up(
        "0001_recipes",
        // One row per recipe that is not deleted, and nothing of what it
        // says: how many there are is all app showed of them.
        "CREATE TABLE recipes (id TEXT NOT NULL PRIMARY KEY);",
    ),
    Migration::up(
        "0002_recipes_of_their_owners",
        // One row per recipe that is not deleted, with whose it is, all
        // it says (`ingredients` and `instructions` as JSON) and the
        // picture it shows: the name of its files and the size of the
        // larger one. `search` is its title and its ingredients,
        // lowercased and without accents.
        //
        // The rows that were there held an id and nothing else: the
        // subscription that fills the table starts again from the first
        // event, its cursor forgotten.
        "DROP TABLE recipes;
            CREATE TABLE recipes (
                id TEXT NOT NULL PRIMARY KEY,
                owner_id TEXT NOT NULL,
                title TEXT NOT NULL,
                description TEXT NOT NULL,
                ingredients TEXT NOT NULL,
                instructions TEXT NOT NULL,
                prep_minutes INTEGER NOT NULL,
                cook_minutes INTEGER NOT NULL,
                servings INTEGER NOT NULL,
                file_id TEXT,
                image_width INTEGER,
                image_height INTEGER,
                search TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE INDEX recipes_owned ON recipes (owner_id, created_at DESC, id DESC);
            DELETE FROM subscriber WHERE key = 'imkitchen-app/recipes';
            DELETE FROM dead_letter WHERE subscriber = 'imkitchen-app/recipes';",
    ),
    Migration::up(
        "0003_dishes",
        // One row per dish (a plat of the api) that is not deleted, with
        // whose it is, its name and the ids of the recipes it is made
        // of, in the order they are served (`recipe_ids` as JSON).
        // `search` is its name, lowercased and without accents.
        "CREATE TABLE dishes (
                id TEXT NOT NULL PRIMARY KEY,
                owner_id TEXT NOT NULL,
                name TEXT NOT NULL,
                recipe_ids TEXT NOT NULL,
                search TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE INDEX dishes_owned ON dishes (owner_id, created_at DESC, id DESC);",
    ),
    Migration::up(
        "0004_settings",
        // One row per user who changed a setting: how their list is
        // generated (`sources` as the api words it) and the tag of the
        // language they read, when they chose one.
        "CREATE TABLE settings (
                user_id TEXT NOT NULL PRIMARY KEY,
                servings INTEGER NOT NULL,
                meals INTEGER NOT NULL,
                sources TEXT NOT NULL,
                language TEXT
            );",
    ),
    Migration::up(
        "0005_lists",
        // One row per user whose list was ever filled: its meals in the
        // order they were planned (`entries` as JSON), each naming a
        // recipe or a dish and how many it is cooked for.
        "CREATE TABLE lists (
                owner_id TEXT NOT NULL PRIMARY KEY,
                entries TEXT NOT NULL
            );",
    ),
    Migration::up(
        "0006_grocery_marks",
        // One row per item of the groceries its user says something
        // of: that it is in the basket (`checked`), or how much of it
        // they buy (`quantity`). `needed` is how much the list called
        // for when it was said, which it holds for.
        "CREATE TABLE grocery_marks (
                owner_id TEXT NOT NULL,
                item_id TEXT NOT NULL,
                needed REAL,
                checked INTEGER NOT NULL,
                quantity REAL,
                PRIMARY KEY (owner_id, item_id)
            );",
    ),
    Migration::up(
        "0007_tutorials",
        // One row per user who did a step of the tutorial or skipped
        // it: the steps they did, in the order they did them (`done` as
        // JSON, each named as the api names it), and whether they
        // skipped it.
        "CREATE TABLE tutorials (
                user_id TEXT NOT NULL PRIMARY KEY,
                done TEXT NOT NULL,
                skipped INTEGER NOT NULL
            );",
    ),
    Migration::up(
        "0008_rows_are_snapshots",
        // Each row is the snapshot of a projection: what it holds, and
        // how far its stream was folded into it (`cursor`, and the
        // version of the stream there, `aggregate_version`). A page
        // loads one aggregate from its row and the events after it.
        // What a user says of their groceries is one row per user, the
        // items in it (`marks` as JSON, by item id), in place of a row
        // per item.
        //
        // The rows that were there say nothing of where their streams
        // stood: the tables are made again and their subscriptions start
        // from the first event, their cursors forgotten.
        "DROP TABLE recipes;
            CREATE TABLE recipes (
                id TEXT NOT NULL PRIMARY KEY,
                owner_id TEXT NOT NULL,
                title TEXT NOT NULL,
                description TEXT NOT NULL,
                ingredients TEXT NOT NULL,
                instructions TEXT NOT NULL,
                prep_minutes INTEGER NOT NULL,
                cook_minutes INTEGER NOT NULL,
                servings INTEGER NOT NULL,
                file_id TEXT,
                image_width INTEGER,
                image_height INTEGER,
                search TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL,
                cursor TEXT NOT NULL,
                aggregate_version INTEGER NOT NULL
            );
            CREATE INDEX recipes_owned ON recipes (owner_id, created_at DESC, id DESC);
            DROP TABLE dishes;
            CREATE TABLE dishes (
                id TEXT NOT NULL PRIMARY KEY,
                owner_id TEXT NOT NULL,
                name TEXT NOT NULL,
                recipe_ids TEXT NOT NULL,
                search TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL,
                cursor TEXT NOT NULL,
                aggregate_version INTEGER NOT NULL
            );
            CREATE INDEX dishes_owned ON dishes (owner_id, created_at DESC, id DESC);
            DROP TABLE settings;
            CREATE TABLE settings (
                user_id TEXT NOT NULL PRIMARY KEY,
                servings INTEGER NOT NULL,
                meals INTEGER NOT NULL,
                sources TEXT NOT NULL,
                language TEXT,
                cursor TEXT NOT NULL,
                aggregate_version INTEGER NOT NULL
            );
            DROP TABLE lists;
            CREATE TABLE lists (
                owner_id TEXT NOT NULL PRIMARY KEY,
                entries TEXT NOT NULL,
                cursor TEXT NOT NULL,
                aggregate_version INTEGER NOT NULL
            );
            DROP TABLE grocery_marks;
            CREATE TABLE groceries (
                owner_id TEXT NOT NULL PRIMARY KEY,
                marks TEXT NOT NULL,
                cursor TEXT NOT NULL,
                aggregate_version INTEGER NOT NULL
            );
            DROP TABLE tutorials;
            CREATE TABLE tutorials (
                user_id TEXT NOT NULL PRIMARY KEY,
                done TEXT NOT NULL,
                skipped INTEGER NOT NULL,
                cursor TEXT NOT NULL,
                aggregate_version INTEGER NOT NULL
            );
            DELETE FROM subscriber WHERE key IN (
                'imkitchen-app/recipes', 'imkitchen-app/dishes', 'imkitchen-app/settings',
                'imkitchen-app/list', 'imkitchen-app/groceries', 'imkitchen-app/tutorial'
            );
            DELETE FROM dead_letter WHERE subscriber IN (
                'imkitchen-app/recipes', 'imkitchen-app/dishes', 'imkitchen-app/settings',
                'imkitchen-app/list', 'imkitchen-app/groceries', 'imkitchen-app/tutorial'
            );",
    ),
    Migration::up(
        "0009_lists_drawn_from_dishes",
        // A generated list is drawn from the dishes of its user, and
        // nothing else: the settings no longer say what from. The rows
        // stay, each as far through its stream as it was.
        "ALTER TABLE settings DROP COLUMN sources;",
    ),
    Migration::up(
        "0010_aisles",
        // One row per user who made an aisle to sort their groceries
        // into: their aisles in the order they walk them (`aisles` as
        // JSON, each its id and its name) and the id of the aisle of what
        // they put in one, by the name it goes by (`placed` as JSON). The
        // snapshot of a projection, like the others.
        "CREATE TABLE aisles (
                owner_id TEXT NOT NULL PRIMARY KEY,
                aisles TEXT NOT NULL,
                placed TEXT NOT NULL,
                cursor TEXT NOT NULL,
                aggregate_version INTEGER NOT NULL
            );",
    ),
    Migration::up(
        "0011_sessions",
        // Who reads app. One row per session that has not expired, under
        // the id of its stream (a hash of its token, which is kept
        // nowhere): whose it is, what its device named itself, when it
        // signed in, when it was last used and when it expires, and
        // whether it ended. And one row per user: the address and the
        // name app shows of them, and the last time they signed out
        // everywhere (`revoked_at_ms`, but on the session
        // `revoked_except`). The snapshots of two projections, like the
        // others.
        "CREATE TABLE sessions (
                id TEXT NOT NULL PRIMARY KEY,
                user_id TEXT NOT NULL,
                user_agent TEXT,
                started_at INTEGER NOT NULL,
                started_at_ms INTEGER NOT NULL,
                expires_at INTEGER NOT NULL,
                last_used_at INTEGER NOT NULL,
                ended INTEGER NOT NULL,
                cursor TEXT NOT NULL,
                aggregate_version INTEGER NOT NULL
            );
            CREATE INDEX sessions_of ON sessions (user_id);
            CREATE TABLE users (
                id TEXT NOT NULL PRIMARY KEY,
                email TEXT NOT NULL,
                name TEXT NOT NULL,
                revoked_at_ms INTEGER,
                revoked_except TEXT,
                cursor TEXT NOT NULL,
                aggregate_version INTEGER NOT NULL
            );",
    ),
    Migration::up(
        "0012_ingredient_names",
        // The names of ingredients an administrator said are the same
        // thing, which the groceries of every user merge by: one row,
        // under the id of their one stream, each name with the one it is
        // the same as (`same` as JSON). The snapshot of a projection, like
        // the others.
        "CREATE TABLE ingredient_names (
                id TEXT NOT NULL PRIMARY KEY,
                same TEXT NOT NULL,
                cursor TEXT NOT NULL,
                aggregate_version INTEGER NOT NULL
            );",
    ),
    Migration::up(
        "0013_searched_by_index",
        // The searches are answered by Turso's full-text index, cut in
        // runs of three characters so that a search is found anywhere in
        // a word (`imkitchen_aggregates::search`). It holds the owner of
        // each row, which their searches ask for too: it answers with
        // their rows only. `search` loses the characters a phrase cannot
        // hold: the rows that were there are rewritten so, and indexed as
        // they stand.
        "UPDATE recipes SET search = replace(replace(search, '\"', ''), '\\', '');
            CREATE INDEX recipes_fts ON recipes
                USING fts(owner_id, search) WITH (tokenizer = 'ngram', min_gram = 3, max_gram = 3);
            UPDATE dishes SET search = replace(replace(search, '\"', ''), '\\', '');
            CREATE INDEX dishes_fts ON dishes
                USING fts(owner_id, search) WITH (tokenizer = 'ngram', min_gram = 3, max_gram = 3);",
    ),
];

/// Every list of migrations the store's schema is made of.
const SCHEMA: [&Migrations<'static>; 2] = [&evento::turso::MIGRATIONS, &MIGRATIONS];

/// Creates the store at `path` if needed, file and directory, and applies
/// the pending migrations: evento's, then app's own.
pub async fn migrate(path: &Path) -> Result<Store> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("cannot create {}", parent.display()))?;
    }
    let store = Turso::open_concurrent(path)
        .await
        .with_context(|| format!("cannot open {}", path.display()))?;
    let mut conn = store.connect()?;
    MIGRATIONS
        .to_latest(&mut conn)
        .await
        .map_err(|(applied, err)| {
            anyhow::anyhow!(
                "cannot migrate {} (after {applied} migrations): {err}",
                path.display()
            )
        })?;
    tracing::info!(path = %path.display(), "store ready");
    Ok(store)
}

/// Opens the store at `path` as [`migrate`] left it and changes nothing in
/// its schema: a store that is not there, or one with migrations still to
/// apply, is refused. When the schema changes is the operator's to say.
pub async fn open(path: &Path) -> Result<Store> {
    anyhow::ensure!(
        path.is_file(),
        "there is no store at {}: run `imkitchen-app migrate` first",
        path.display()
    );
    let database = Turso::builder(
        path.to_str()
            .with_context(|| format!("{} is not valid UTF-8", path.display()))?,
    )
    .build()
    .await
    .with_context(|| format!("cannot open {}", path.display()))?;
    let conn = database
        .connect()
        .with_context(|| format!("cannot open {}", path.display()))?;
    let pending = pending_migrations(&conn)
        .await
        .with_context(|| format!("cannot read the migrations of {}", path.display()))?;
    drop(conn);
    anyhow::ensure!(
        pending.is_empty(),
        "the store at {} has migrations to apply ({}): run `imkitchen-app migrate` first",
        path.display(),
        pending.join(", ")
    );
    let store = Turso::from_database(database)
        .await
        .with_context(|| format!("cannot open {}", path.display()))?;
    tracing::info!(path = %path.display(), "store ready");
    Ok(store)
}

/// The lists with migrations the store has not recorded, each as "name: how
/// many". A store that records more than this version knows was migrated by
/// a newer one, which this one must not run on.
async fn pending_migrations(conn: &Connection) -> Result<Vec<String>> {
    let mut pending = Vec::new();
    for migrations in SCHEMA {
        let app = migrations.app();
        let applied = migrations
            .applied(conn)
            .await
            .with_context(|| format!("{app}: cannot read what was applied"))?
            .len();
        anyhow::ensure!(
            applied <= migrations.len(),
            "{app}: the store records {applied} migrations and this version knows {}: \
             it was migrated by a newer version",
            migrations.len()
        );
        if applied < migrations.len() {
            pending.push(format!("{app}: {}", migrations.len() - applied));
        }
    }
    Ok(pending)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_store_is_opened_as_migrate_left_it() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("app.db");

        let Err(err) = open(&path).await else {
            panic!("opened a missing store");
        };
        assert!(err.to_string().contains("migrate"), "{err}");

        drop(migrate(&path).await.unwrap());
        // Again: nothing is pending.
        drop(migrate(&path).await.unwrap());
        let db = Db::from(open(&path).await.unwrap());
        assert_eq!(recipes(&db).await, 0);
    }

    #[tokio::test]
    async fn a_store_that_counted_the_recipes_follows_them_again_from_the_start() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.db");
        // The store as the first version of app left it: an id per recipe,
        // and the subscription past the events that wrote them.
        let store = Turso::open_concurrent(&path).await.unwrap();
        let mut conn = store.connect().unwrap();
        let first = Migrations::new("imkitchen-app", &MIGRATIONS_UNTIL_0001);
        first.to_latest(&mut conn).await.unwrap();
        let db = Db::from(store);
        db.execute("INSERT INTO recipes (id) VALUES ('soup')", ())
            .await
            .unwrap();
        for key in [crate::recipes::SUBSCRIPTION, "imkitchen-app/other"] {
            db.execute(
                "INSERT INTO subscriber (key, worker_id, cursor, lag, created_at)
                 VALUES (?1, 'worker', 'cursor', 0, 0)",
                (key,),
            )
            .await
            .unwrap();
        }
        drop((conn, db));

        let db = Db::from(migrate(&path).await.unwrap());
        assert_eq!(recipes(&db).await, 0);
        let cursors: i64 = db
            .fetch_scalar(
                "SELECT count(*) FROM subscriber WHERE key = ?1",
                (crate::recipes::SUBSCRIPTION,),
            )
            .await
            .unwrap();
        assert_eq!(cursors, 0);
        // Nobody else's cursor is touched.
        let cursors: i64 = db
            .fetch_scalar("SELECT count(*) FROM subscriber", ())
            .await
            .unwrap();
        assert_eq!(cursors, 1);
    }

    #[tokio::test]
    async fn a_store_whose_rows_were_no_snapshots_follows_them_again_from_the_start() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.db");
        // The store as app left it before its rows were snapshots: a row in
        // a table, and every subscription past the events that wrote them.
        let store = Turso::open_concurrent(&path).await.unwrap();
        let mut conn = store.connect().unwrap();
        let before = Migrations::new("imkitchen-app", &APPLIED[..7]);
        before.to_latest(&mut conn).await.unwrap();
        let db = Db::from(store);
        db.execute(
            "INSERT INTO grocery_marks (owner_id, item_id, needed, checked, quantity)
             VALUES ('cook', 'flour-g', 250, 1, NULL)",
            (),
        )
        .await
        .unwrap();
        let followed = [
            crate::recipes::SUBSCRIPTION,
            crate::dishes::SUBSCRIPTION,
            crate::settings::SUBSCRIPTION,
            crate::list::SUBSCRIPTION,
            crate::groceries::SUBSCRIPTION,
            crate::tutorial::SUBSCRIPTION,
        ];
        for key in followed.iter().chain(&["imkitchen-app/other"]) {
            db.execute(
                "INSERT INTO subscriber (key, worker_id, cursor, lag, created_at)
                 VALUES (?1, 'worker', 'cursor', 0, 0)",
                (*key,),
            )
            .await
            .unwrap();
        }
        drop((conn, db));

        let db = Db::from(migrate(&path).await.unwrap());
        let marks: i64 = db
            .fetch_scalar("SELECT count(*) FROM groceries", ())
            .await
            .unwrap();
        assert_eq!(marks, 0);
        // Every subscription of a read model starts again; nobody else's
        // cursor is touched.
        let cursors: Vec<(String,)> = db
            .fetch_all("SELECT key FROM subscriber", ())
            .await
            .unwrap();
        assert_eq!(cursors, [("imkitchen-app/other".to_owned(),)]);
    }

    #[tokio::test]
    async fn settings_that_said_what_a_list_is_drawn_from_keep_the_rest() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.db");
        let store = Turso::open_concurrent(&path).await.unwrap();
        let mut conn = store.connect().unwrap();
        let before = Migrations::new("imkitchen-app", &APPLIED[..8]);
        before.to_latest(&mut conn).await.unwrap();
        let db = Db::from(store);
        db.execute(
            "INSERT INTO settings (user_id, servings, meals, sources, language, cursor,
                aggregate_version)
             VALUES ('cook', 2, 5, 'recipes', 'fr', 'cursor', 3)",
            (),
        )
        .await
        .unwrap();
        drop((conn, db));

        let db = Db::from(migrate(&path).await.unwrap());
        assert_eq!(
            crate::settings::row_of(&db, "cook").await.unwrap(),
            crate::settings::Settings {
                servings: 2,
                meals: 5,
                language: Some("fr".to_owned()),
            }
        );
        let through: (String, i64) = db
            .fetch_one(
                "SELECT cursor, aggregate_version FROM settings WHERE user_id = 'cook'",
                (),
            )
            .await
            .unwrap();
        assert_eq!(through, ("cursor".to_owned(), 3));
    }

    /// How many recipes the store holds.
    async fn recipes(db: &Db) -> i64 {
        db.fetch_scalar("SELECT count(*) FROM recipes", ())
            .await
            .unwrap()
    }

    /// The migrations of app before its recipes had owners.
    const MIGRATIONS_UNTIL_0001: [Migration<'static>; 1] = [Migration::up(
        "0001_recipes",
        "CREATE TABLE recipes (id TEXT NOT NULL PRIMARY KEY);",
    )];
    #[tokio::test]
    async fn the_rows_that_were_there_are_found_by_the_index() {
        use imkitchen_aggregates::search::Search;

        const COOK: &str = "01JD3N4P5R6S7T8V9W0X1Y2Z3A";
        const OTHER: &str = "01JD3N4P5R6S7T8V9W0X1Y2Z3B";
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.db");
        // The store as app left it while a search read every row: what a
        // row is found by, as it was written then.
        let store = Turso::open_concurrent(&path).await.unwrap();
        let mut conn = store.connect().unwrap();
        let before = Migrations::new("imkitchen-app", &APPLIED[..12]);
        before.to_latest(&mut conn).await.unwrap();
        let db = Db::from(store);
        for (id, owner_id) in [("r1", COOK), ("r2", OTHER)] {
            db.execute(
                "INSERT INTO recipes (id, owner_id, title, description, ingredients, instructions,
                    prep_minutes, cook_minutes, servings, search, created_at, updated_at, cursor,
                    aggregate_version)
                 VALUES (?1, ?2, 'Crème', '', '[]', '[]', 0, 0, 4, ?3, 1, 1, 'cursor', 1)",
                (id, owner_id, "creme \"brulee\"\noeuf"),
            )
            .await
            .unwrap();
            db.execute(
                "INSERT INTO dishes (id, owner_id, name, recipe_ids, search, created_at,
                    updated_at, cursor, aggregate_version)
                 VALUES (?1, ?2, 'Dimanche', '[]', 'dimanche', 1, 1, 'cursor', 1)",
                (id, owner_id),
            )
            .await
            .unwrap();
        }
        drop((conn, db));

        let db = Db::from(migrate(&path).await.unwrap());
        let found = |table: &'static str, q: &'static str| {
            let db = db.clone();
            async move {
                let search = Search::of(COOK, Some(q));
                let rows: Vec<(String,)> = db
                    .fetch_all(
                        &format!(
                            "SELECT id FROM {table} WHERE owner_id = ?1 AND {}",
                            search.condition(2)
                        ),
                        (COOK, search.param()),
                    )
                    .await
                    .unwrap();
                rows.into_iter().map(|(id,)| id).collect::<Vec<_>>()
            }
        };
        // By the index, whatever the case and the accents, and by what a
        // phrase cannot hold; a short search reads the rows.
        for q in ["Crème", "\"brulee\"", "oeu", "br"] {
            assert_eq!(found("recipes", q).await, ["r1"], "{q}");
        }
        assert_eq!(found("dishes", "MANCH").await, ["r1"]);
        assert_eq!(found("dishes", "di").await, ["r1"]);
        assert!(found("recipes", "dimanche").await.is_empty());
        // The owner of a row is no part of what is searched.
        assert!(found("recipes", "z3a").await.is_empty());
        assert!(found("recipes", "3a").await.is_empty());
    }
}
