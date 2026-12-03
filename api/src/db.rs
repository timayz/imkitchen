//! The store: one Turso file per node.
//!
//! It holds the events, the snapshots, the subscription cursors, the cluster
//! journal and the api's own tables, and is opened for several writers at
//! once (Turso's MVCC, `BEGIN CONCURRENT`): the node applies events on one
//! connection, the journal writes on another, and the api's tables are
//! written through [`evento::Turso::transaction`]. Two writes only collide
//! when they change the same rows, and the one that lost is run again.
//!
//! The api's tables are read models ([`Db`]): what a list is read from,
//! derived from the events of this node's file by a subscription every node
//! runs for itself. Nothing else is kept in them, so they can be emptied and
//! filled again ([`reset_read_models`]).
//!
//! The schema is created by migrations alone ([`migrate`], the `migrate`
//! command); `serve` only opens what they left ([`open`]).

use std::path::Path;

use anyhow::{Context, Result};
use evento::Turso;
use evento::turso::migrate::{MIGRATIONS_TABLE, Migration, Migrations};
use evento::turso::{TursoJournal, turso::Connection};
/// The read models' side of the store: the tables next to the events, read
/// by the endpoints and written by the subscriptions.
pub use timada_core::db::Db;

pub type Store = Turso;

/// The api's own tables, next to evento's in the same file. Append only: a
/// migration that was released is never edited.
pub const MIGRATIONS: Migrations<'static> = Migrations::new("imkitchen-api", &APPLIED);

/// Each migration of the api, in the order they are applied.
const APPLIED: [Migration<'static>; 12] = [
    Migration::up(
        "0001_recipes",
        // One row per recipe that is not deleted, for its owner's list.
        // `search` is what a search looks in: the title and the names of
        // the ingredients, lowercased and without accents.
        "CREATE TABLE recipes (
            id TEXT NOT NULL PRIMARY KEY,
            owner_id TEXT NOT NULL,
            title TEXT NOT NULL,
            description TEXT NOT NULL,
            prep_minutes INTEGER NOT NULL,
            cook_minutes INTEGER NOT NULL,
            servings INTEGER NOT NULL,
            search TEXT NOT NULL,
            created_at INTEGER NOT NULL,
            updated_at INTEGER NOT NULL
        );
        CREATE INDEX recipes_listed ON recipes (owner_id, created_at DESC, id DESC);",
    ),
    Migration::up(
        "0002_images",
        // `recipes.image`: the picture a recipe shows, as JSON, when it
        // shows one. `images`: one row per picture that is used, the id
        // its files are named after on the nodes and what they are
        // (JSON), for a node to check the copy it takes from another.
        "ALTER TABLE recipes ADD COLUMN image TEXT;
            CREATE TABLE images (
                file_id TEXT NOT NULL PRIMARY KEY,
                image_id TEXT NOT NULL,
                picture TEXT NOT NULL
            );
            CREATE INDEX images_of ON images (image_id);",
    ),
    Migration::up(
        "0003_plats",
        // One row per plat that is not deleted, for its owner's list.
        // `recipe_ids` is the recipes it is made of, in order, as JSON;
        // `search` its name, lowercased and without accents.
        "CREATE TABLE plats (
                id TEXT NOT NULL PRIMARY KEY,
                owner_id TEXT NOT NULL,
                name TEXT NOT NULL,
                recipe_ids TEXT NOT NULL,
                search TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL
            );
            CREATE INDEX plats_listed ON plats (owner_id, created_at DESC, id DESC);",
    ),
    Migration::up(
        "0004_recipes_shown",
        // `recipes.image_id`: the picture a recipe shows, by the stream
        // it is known under, for an administrator to take a picture off
        // every recipe that shows it. The rows written before are given
        // theirs from the files their `image` names.
        "ALTER TABLE recipes ADD COLUMN image_id TEXT;
            CREATE INDEX recipes_shown ON recipes (image_id);
            UPDATE recipes SET image_id = (
                SELECT images.image_id FROM images
                WHERE instr(recipes.image, images.file_id) > 0
            ) WHERE image IS NOT NULL;",
    ),
    Migration::up(
        "0005_rows_are_snapshots",
        // Each row of `recipes` and `plats` is the snapshot of a
        // projection: what it holds, and how far its stream was folded
        // into it (`cursor`, and the version of the stream there,
        // `aggregate_version`).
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
                prep_minutes INTEGER NOT NULL,
                cook_minutes INTEGER NOT NULL,
                servings INTEGER NOT NULL,
                search TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL,
                image TEXT,
                image_id TEXT,
                cursor TEXT NOT NULL,
                aggregate_version INTEGER NOT NULL
            );
            CREATE INDEX recipes_listed ON recipes (owner_id, created_at DESC, id DESC);
            CREATE INDEX recipes_shown ON recipes (image_id);
            DROP TABLE plats;
            CREATE TABLE plats (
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
            CREATE INDEX plats_listed ON plats (owner_id, created_at DESC, id DESC);
            DELETE FROM subscriber WHERE key IN ('imkitchen-api/recipes', 'imkitchen-api/plats');
            DELETE FROM dead_letter
                WHERE subscriber IN ('imkitchen-api/recipes', 'imkitchen-api/plats');",
    ),
    Migration::up(
        "0006_recipes_taken",
        // `recipes.ingredients`: what a recipe takes, as JSON, for the
        // groceries to be worked out from the rows. `recipes.item_ids`:
        // the ids of the items of the groceries those are part of, a
        // space between them, for a command on one item to read the
        // ingredients of the recipes that take it and of no other.
        //
        // The rows that were there say nothing of either: the table is
        // made again and its subscription starts from the first event.
        "DROP TABLE recipes;
            CREATE TABLE recipes (
                id TEXT NOT NULL PRIMARY KEY,
                owner_id TEXT NOT NULL,
                title TEXT NOT NULL,
                description TEXT NOT NULL,
                prep_minutes INTEGER NOT NULL,
                cook_minutes INTEGER NOT NULL,
                servings INTEGER NOT NULL,
                search TEXT NOT NULL,
                created_at INTEGER NOT NULL,
                updated_at INTEGER NOT NULL,
                image TEXT,
                image_id TEXT,
                ingredients TEXT NOT NULL,
                item_ids TEXT NOT NULL,
                cursor TEXT NOT NULL,
                aggregate_version INTEGER NOT NULL
            );
            CREATE INDEX recipes_listed ON recipes (owner_id, created_at DESC, id DESC);
            CREATE INDEX recipes_shown ON recipes (image_id);
            DELETE FROM subscriber WHERE key = 'imkitchen-api/recipes';
            DELETE FROM dead_letter WHERE subscriber = 'imkitchen-api/recipes';",
    ),
    Migration::up(
        "0007_sessions",
        // One row per session that is neither ended nor expired, for its
        // user's list of the devices they are signed in on: the snapshot
        // of a projection of its stream, as the rows of `recipes` are.
        // `started_at_ms` is what a "sign out everywhere" is compared to.
        "CREATE TABLE sessions (
                id TEXT NOT NULL PRIMARY KEY,
                user_id TEXT NOT NULL,
                user_agent TEXT,
                started_at INTEGER NOT NULL,
                started_at_ms INTEGER NOT NULL,
                expires_at INTEGER NOT NULL,
                last_used_at INTEGER NOT NULL,
                cursor TEXT NOT NULL,
                aggregate_version INTEGER NOT NULL
            );
            CREATE INDEX sessions_of ON sessions (user_id, expires_at);
            CREATE INDEX sessions_over ON sessions (expires_at);",
    ),
    Migration::up(
        "0008_recipes_item_units",
        // An item of the groceries is the same thing across the units of
        // one kind ("g" and "kg"), and its id says the kind, not the unit.
        //
        // `recipes.item_ids` of the rows that were there name the items by
        // their unit: the rows are forgotten and their subscription starts
        // from the first event.
        "DELETE FROM recipes;
            DELETE FROM subscriber WHERE key = 'imkitchen-api/recipes';
            DELETE FROM dead_letter WHERE subscriber = 'imkitchen-api/recipes';",
    ),
    Migration::up(
        "0009_recipes_step_images",
        // `recipes.step_image_ids`: the pictures the steps of a recipe
        // show, by the streams they are known under, a space between
        // them, for an administrator to take a picture off the steps that
        // show it too. No step of the rows that were there shows one.
        "ALTER TABLE recipes ADD COLUMN step_image_ids TEXT NOT NULL DEFAULT '';",
    ),
    Migration::up(
        "0010_recipes_item_names",
        // An item of the groceries is the same thing whatever the plural
        // and the accents of its name, and its id says the name as it is
        // compared.
        //
        // `recipes.item_ids` of the rows that were there name the items by
        // their name as it was written: the rows are forgotten and their
        // subscription starts from the first event.
        "DELETE FROM recipes;
            DELETE FROM subscriber WHERE key = 'imkitchen-api/recipes';
            DELETE FROM dead_letter WHERE subscriber = 'imkitchen-api/recipes';",
    ),
    Migration::up(
        "0011_recipes_without_item_ids",
        // Which item of the groceries an ingredient is part of is no
        // longer its recipe's to say: it depends on the names an
        // administrator says are the same thing. The rows stay, each as
        // far through its stream as it was.
        "ALTER TABLE recipes DROP COLUMN item_ids;",
    ),
    Migration::up(
        "0012_searched_by_index",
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
            UPDATE plats SET search = replace(replace(search, '\"', ''), '\\', '');
            CREATE INDEX plats_fts ON plats
                USING fts(owner_id, search) WITH (tokenizer = 'ngram', min_gram = 3, max_gram = 3);",
    ),
];

/// The tables [`MIGRATIONS`] creates: all of them read models.
const READ_MODELS: &[&str] = &["recipes", "images", "plats", "sessions"];

/// Every list of migrations the store's schema is made of.
const SCHEMA: [&Migrations<'static>; 3] = [
    &evento::turso::MIGRATIONS,
    &evento::turso::CLUSTER_MIGRATIONS,
    &MIGRATIONS,
];

/// Creates the store at `path` if needed, file and directory, and applies
/// the pending migrations: the events', the cluster journal's, then the
/// api's own.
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
    // The node builds its journal over the same database later.
    TursoJournal::new(store.database().clone())
        .await
        .with_context(|| format!("cannot migrate the cluster journal in {}", path.display()))?;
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

/// Empties the read models: the node does it before it copies its store
/// from a peer, and its subscriptions fill them again from the copied
/// events. The tables are dropped and created again by their migrations
/// rather than emptied row by row, which would write every row once more
/// to the log. Nothing else may be using them.
pub async fn reset_read_models(store: &Store) -> Result<()> {
    let mut conn = store.connect()?;
    for table in READ_MODELS {
        conn.execute(&format!("DROP TABLE IF EXISTS {table}"), ())
            .await
            .with_context(|| format!("cannot drop {table}"))?;
    }
    conn.execute(
        &format!("DELETE FROM {MIGRATIONS_TABLE} WHERE app = ?1"),
        [MIGRATIONS.app()],
    )
    .await
    .context("cannot forget the applied migrations")?;
    MIGRATIONS
        .to_latest(&mut conn)
        .await
        .map_err(|(applied, err)| {
            anyhow::anyhow!(
                "cannot create the read models again (after {applied} migrations): {err}"
            )
        })?;
    Ok(())
}

/// Opens the store at `path` as [`migrate`] left it and changes nothing in
/// its schema: a store that is not there, or one with migrations still to
/// apply, is refused. When the schema changes is the operator's to say.
pub async fn open(path: &Path) -> Result<Store> {
    anyhow::ensure!(
        path.is_file(),
        "there is no store at {}: run `imkitchen-api migrate` first",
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
        "the store at {} has migrations to apply ({}): run `imkitchen-api migrate` first",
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
    async fn a_store_whose_rows_were_no_snapshots_follows_them_again_from_the_start() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("imkitchen.db");
        // The store as the api left it before its rows were snapshots: a row
        // in a table, and the subscriptions past the events that wrote it.
        let store = Turso::open_concurrent(&path).await.unwrap();
        let mut conn = store.connect().unwrap();
        let before = Migrations::new("imkitchen-api", &APPLIED[..4]);
        before.to_latest(&mut conn).await.unwrap();
        let db = Db::from(store);
        db.execute(
            "INSERT INTO plats (id, owner_id, name, recipe_ids, search, created_at, updated_at)
             VALUES ('p1', 'u1', 'Sunday', '[]', 'sunday', 1, 1)",
            (),
        )
        .await
        .unwrap();
        for key in [
            crate::recipes::SUBSCRIPTION,
            crate::plats::SUBSCRIPTION,
            "imkitchen-api/other",
        ] {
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
        let plats: i64 = db
            .fetch_scalar("SELECT count(*) FROM plats", ())
            .await
            .unwrap();
        assert_eq!(plats, 0);
        // The read models start again; nobody else's cursor is touched.
        let cursors: Vec<(String,)> = db
            .fetch_all("SELECT key FROM subscriber", ())
            .await
            .unwrap();
        assert_eq!(cursors, [("imkitchen-api/other".to_owned(),)]);
    }
    #[tokio::test]
    async fn a_store_whose_recipes_said_nothing_of_what_they_take_follows_them_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("imkitchen.db");
        // The store as the api left it before the rows of its recipes held
        // their ingredients: a row in each table, and the subscriptions
        // past the events that wrote them.
        let store = Turso::open_concurrent(&path).await.unwrap();
        let mut conn = store.connect().unwrap();
        let before = Migrations::new("imkitchen-api", &APPLIED[..5]);
        before.to_latest(&mut conn).await.unwrap();
        let db = Db::from(store);
        db.execute(
            "INSERT INTO recipes (id, owner_id, title, description, prep_minutes, cook_minutes,
                servings, search, created_at, updated_at, cursor, aggregate_version)
             VALUES ('r1', 'u1', 'Soup', '', 0, 0, 4, 'soup', 1, 1, 'cursor', 1)",
            (),
        )
        .await
        .unwrap();
        db.execute(
            "INSERT INTO plats (id, owner_id, name, recipe_ids, search, created_at, updated_at,
                cursor, aggregate_version)
             VALUES ('p1', 'u1', 'Sunday', '[]', 'sunday', 1, 1, 'cursor', 1)",
            (),
        )
        .await
        .unwrap();
        for key in [crate::recipes::SUBSCRIPTION, crate::plats::SUBSCRIPTION] {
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
        let rows = |table: &'static str| {
            let db = db.clone();
            async move {
                let rows: i64 = db
                    .fetch_scalar(&format!("SELECT count(*) FROM {table}"), ())
                    .await
                    .unwrap();
                rows
            }
        };
        assert_eq!((rows("recipes").await, rows("plats").await), (0, 1));
        // The recipes start again; the plats are where they were.
        let cursors: Vec<(String,)> = db
            .fetch_all("SELECT key FROM subscriber", ())
            .await
            .unwrap();
        assert_eq!(cursors, [(crate::plats::SUBSCRIPTION.to_owned(),)]);
    }

    #[tokio::test]
    async fn a_store_whose_recipes_named_their_items_otherwise_follows_them_again() {
        // The store as the api left it while an item was the same thing
        // in the same unit, then under the same name as it was written: a
        // row whose `item_ids` say so, and the subscriptions past the
        // events that wrote it.
        for applied in [7, 9] {
            a_store_follows_its_recipes_again(applied).await;
        }
    }

    async fn a_store_follows_its_recipes_again(applied: usize) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("imkitchen.db");
        let store = Turso::open_concurrent(&path).await.unwrap();
        let mut conn = store.connect().unwrap();
        let before = Migrations::new("imkitchen-api", &APPLIED[..applied]);
        before.to_latest(&mut conn).await.unwrap();
        let db = Db::from(store);
        db.execute(
            "INSERT INTO recipes (id, owner_id, title, description, prep_minutes, cook_minutes,
                servings, search, created_at, updated_at, ingredients, item_ids, cursor,
                aggregate_version)
             VALUES ('r1', 'u1', 'Soup', '', 0, 0, 4, 'soup', 1, 1, '[]', 'as-before', 'cursor', 1)",
            (),
        )
        .await
        .unwrap();
        for key in [crate::recipes::SUBSCRIPTION, crate::plats::SUBSCRIPTION] {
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
        let recipes: i64 = db
            .fetch_scalar("SELECT count(*) FROM recipes", ())
            .await
            .unwrap();
        assert_eq!(recipes, 0);
        // The recipes start again; the plats are where they were.
        let cursors: Vec<(String,)> = db
            .fetch_all("SELECT key FROM subscriber", ())
            .await
            .unwrap();
        assert_eq!(cursors, [(crate::plats::SUBSCRIPTION.to_owned(),)]);
    }
    #[tokio::test]
    async fn the_rows_that_were_there_are_found_by_the_index() {
        use imkitchen_aggregates::search::Search;

        const COOK: &str = "01JD3N4P5R6S7T8V9W0X1Y2Z3A";
        const OTHER: &str = "01JD3N4P5R6S7T8V9W0X1Y2Z3B";
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("imkitchen.db");
        // The store as the api left it while a search read every row: what a
        // row is found by, as it was written then.
        let store = Turso::open_concurrent(&path).await.unwrap();
        let mut conn = store.connect().unwrap();
        let before = Migrations::new("imkitchen-api", &APPLIED[..11]);
        before.to_latest(&mut conn).await.unwrap();
        let db = Db::from(store);
        for (id, owner_id) in [("r1", COOK), ("r2", OTHER)] {
            db.execute(
                "INSERT INTO recipes (id, owner_id, title, description, prep_minutes, cook_minutes,
                    servings, search, created_at, updated_at, ingredients, cursor,
                    aggregate_version)
                 VALUES (?1, ?2, 'Crème', '', 0, 0, 4, ?3, 1, 1, '[]', 'cursor', 1)",
                (id, owner_id, "creme \"brulee\"\noeuf"),
            )
            .await
            .unwrap();
            db.execute(
                "INSERT INTO plats (id, owner_id, name, recipe_ids, search, created_at,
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
        assert_eq!(found("plats", "MANCH").await, ["r1"]);
        assert_eq!(found("plats", "di").await, ["r1"]);
        assert!(found("recipes", "dimanche").await.is_empty());
        // The owner of a row is no part of what is searched.
        assert!(found("recipes", "z3a").await.is_empty());
        assert!(found("recipes", "3a").await.is_empty());
    }
}
