//! The groceries of a user, through the api's routes: worked out from
//! their list as it stands, the same ingredients merged, and checked or
//! adjusted item by item for as long as the list leaves the item alone.

mod helpers;

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use evento::{Aggregate, Executor};
use helpers::api::{Api, Outbox, invalid, refusal, register, sign_in_root, start};
use helpers::{TestCluster, eventually};
use imkitchen_aggregates::groceries::{
    Checked, Groceries, GroceriesEvent, STREAM_FULL, Unchecked, stream_id,
};
use imkitchen_aggregates::ingredients::{IngredientNames, STREAM};
use serde_json::{Value, json};

const GROCERIES: &str = "/v1/groceries";
const ENTRIES: &str = "/v1/list/entries";

fn id(thing: &Value) -> &str {
    thing["id"].as_str().unwrap()
}

/// Writes a recipe of the user `token` signs in, for `servings`, and
/// answers its id.
async fn recipe(api: &Api, token: &str, title: &str, servings: u32, ingredients: Value) -> String {
    let body = json!({ "title": title, "servings": servings, "ingredients": ingredients });
    let (status, body) = api.post("/v1/recipes", Some(token), body).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    id(&body).to_owned()
}

/// Puts a meal on the list and answers the id of its entry.
async fn pick(api: &Api, token: &str, body: Value) -> String {
    let (status, body) = api.post(ENTRIES, Some(token), body).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    id(&body).to_owned()
}

async fn items(api: &Api, token: &str) -> Vec<Value> {
    let (status, body) = api.get(GROCERIES, Some(token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["items"].as_array().unwrap().clone()
}

/// The groceries of the user `token` signs in, without the ids of the
/// items and of their amounts, nor what they are sorted as. An item of one
/// amount reads as that amount (`unit`, `quantity`, `adjusted_quantity`
/// beside its name), one of several with them all (`amounts`).
async fn shown(api: &Api, token: &str) -> Vec<Value> {
    let mut items = items(api, token).await;
    for item in &mut items {
        let item = item.as_object_mut().unwrap();
        let id = item.remove("id").unwrap();
        assert_eq!(id.as_str().unwrap().len(), 32, "{id}");
        let placed_as = item.remove("placed_as").unwrap();
        assert!(placed_as.is_string(), "{placed_as}");
        let Some(Value::Array(mut amounts)) = item.remove("amounts") else {
            panic!("no amounts in {item:?}");
        };
        assert!(!amounts.is_empty(), "{item:?}");
        for amount in &mut amounts {
            let id = amount.as_object_mut().unwrap().remove("id").unwrap();
            assert_eq!(id.as_str().unwrap().len(), 32, "{id}");
        }
        if amounts.len() > 1 {
            item.insert("amounts".to_owned(), json!(amounts));
        } else if let Some(Value::Object(amount)) = amounts.pop() {
            item.extend(amount);
        }
    }
    items
}

/// Whether `item` has an amount counted in `unit`.
fn counted_in<'a>(item: &'a Value, unit: Option<&str>) -> Option<&'a Value> {
    let amounts = item["amounts"].as_array().unwrap();
    amounts
        .iter()
        .find(|amount| amount.get("unit").and_then(Value::as_str) == unit)
}

/// The id of the item `name`, which the list calls for some of in `unit`.
async fn item_id(api: &Api, token: &str, name: &str, unit: Option<&str>) -> String {
    let items = items(api, token).await;
    let item = items
        .iter()
        .find(|item| item["name"] == name && counted_in(item, unit).is_some());
    id(item.unwrap_or_else(|| panic!("no {name} in {items:?}"))).to_owned()
}

/// The id of the amount of the item `name` counted in `unit`.
async fn amount_id(api: &Api, token: &str, name: &str, unit: Option<&str>) -> String {
    let items = items(api, token).await;
    let amount = items
        .iter()
        .filter(|item| item["name"] == name)
        .find_map(|item| counted_in(item, unit));
    id(amount.unwrap_or_else(|| panic!("no {name} in {items:?}"))).to_owned()
}

async fn call(api: &Api, token: &str, method: Method, path: &str, body: Option<Value>) {
    let (status, body) = api.call(method, path, Some(token), body).await;
    assert_eq!((status, body), (StatusCode::NO_CONTENT, Value::Null));
}

async fn check(api: &Api, token: &str, item_id: &str) {
    let path = format!("{GROCERIES}/items/{item_id}/check");
    call(api, token, Method::PUT, &path, None).await;
}

async fn uncheck(api: &Api, token: &str, item_id: &str) {
    let path = format!("{GROCERIES}/items/{item_id}/check");
    call(api, token, Method::DELETE, &path, None).await;
}

async fn adjust(api: &Api, token: &str, amount_id: &str, quantity: f64) {
    let path = format!("{GROCERIES}/amounts/{amount_id}/quantity");
    let body = json!({ "quantity": quantity });
    call(api, token, Method::PUT, &path, Some(body)).await;
}

async fn events(api: &Api, user_id: &str) -> usize {
    let stream = evento::read::<Groceries>(user_id)
        .execute(&api.state.executor)
        .await
        .unwrap();
    stream.len()
}

/// Writes `count` events after the `from` the groceries of `user_id` hold,
/// as a user who checks an item the list does not call for and unchecks it,
/// over and over: an even `count` leaves the groceries as they were.
async fn tap(api: &Api, user_id: &str, from: u16, count: u16) {
    let item_id = "0".repeat(32);
    let mut written = 0;
    while written < count {
        let mut write = evento::append(user_id);
        write.original_version(from + written);
        for _ in 0..(count - written).min(1000) {
            if written % 2 == 0 {
                write.event(&Checked {
                    item_id: item_id.clone(),
                    needed: None,
                });
            } else {
                write.event(&Unchecked {
                    item_id: item_id.clone(),
                });
            }
            written += 1;
        }
        write.commit(&api.state.executor).await.unwrap();
    }
}

/// The items the user `token` signs in said something of, each as its
/// name, whether it is checked and how much of it they buy instead.
async fn said(api: &Api, token: &str) -> Value {
    let said: Vec<Value> = shown(api, token)
        .await
        .into_iter()
        .filter(|item| item["checked"] == true || item.get("adjusted_quantity").is_some())
        .map(|item| json!([item["name"], item["checked"], item.get("adjusted_quantity")]))
        .collect();
    json!(said)
}

/// Where the snapshot of the groceries of `user_id` stands in their stream,
/// when this node took one.
async fn snapshot_cursor(api: &Api, user_id: &str) -> Option<evento::cursor::Value> {
    let snapshot = api
        .state
        .executor
        .get_snapshot(
            String::new(),
            Groceries::aggregate_type().to_owned(),
            "imkitchen/GroceriesState".to_owned(),
            "1".to_owned(),
            user_id.to_owned(),
        )
        .await
        .unwrap();
    snapshot.map(|(_, cursor)| cursor)
}

fn crepes() -> Value {
    json!([
        { "name": "Flour", "quantity": 250, "unit": "g" },
        { "name": "eggs", "quantity": 3 },
        { "name": "milk", "quantity": 0.5, "unit": "l" },
        { "name": "salt" },
    ])
}

fn gravy() -> Value {
    json!([
        { "name": "flour", "quantity": 20, "unit": "G" },
        { "name": "butter", "quantity": 30, "unit": "g" },
        { "name": "Salt" },
    ])
}

#[tokio::test]
async fn the_groceries_are_what_the_list_takes() {
    let (api, outbox, _node, _dir) = start().await;
    let (token, _) = register(&api, &outbox, "alice@example.com").await;
    let crepes = recipe(&api, &token, "Crêpes", 4, crepes()).await;
    let gravy = recipe(&api, &token, "Gravy", 2, gravy()).await;
    let body = json!({ "name": "Sunday roast", "recipe_ids": [gravy] });
    let (status, roast) = api.post("/v1/plats", Some(&token), body).await;
    assert_eq!(status, StatusCode::CREATED, "{roast}");

    // Nothing to buy for an empty list.
    let (status, body) = api.get(GROCERIES, Some(&token)).await;
    assert_eq!(
        (status, body),
        (StatusCode::OK, json!({ "items": [], "aisles": [] }))
    );

    // A recipe is made as many times as feeds the people it is cooked for:
    // twice what it says.
    let first = pick(&api, &token, json!({ "recipe_id": crepes, "servings": 8 })).await;
    assert_eq!(
        shown(&api, &token).await,
        [
            json!({ "name": "eggs", "quantity": 6.0, "checked": false }),
            json!({ "name": "Flour", "unit": "g", "quantity": 500.0, "checked": false }),
            json!({ "name": "milk", "unit": "l", "quantity": 1.0, "checked": false }),
            json!({ "name": "salt", "checked": false }),
        ],
        "by name"
    );

    // A plat is its recipes; what two meals both take is one item, of the
    // sum, whatever the case it is written in. A recipe is not made by the
    // half: the gravy for two is made twice for three.
    let second = pick(
        &api,
        &token,
        json!({ "plat_id": id(&roast), "servings": 3 }),
    )
    .await;
    let both = [
        json!({ "name": "butter", "unit": "g", "quantity": 60.0, "checked": false }),
        json!({ "name": "eggs", "quantity": 6.0, "checked": false }),
        json!({ "name": "Flour", "unit": "g", "quantity": 540.0, "checked": false }),
        json!({ "name": "milk", "unit": "l", "quantity": 1.0, "checked": false }),
        json!({ "name": "salt", "checked": false }),
    ];
    assert_eq!(shown(&api, &token).await, both);

    // The same meal twice is taken twice.
    let third = pick(&api, &token, json!({ "recipe_id": gravy })).await;
    let flour = &shown(&api, &token).await[2];
    assert_eq!(flour["quantity"], 580.0, "{flour}");
    let path = format!("{ENTRIES}/{third}");
    call(&api, &token, Method::DELETE, &path, None).await;
    assert_eq!(shown(&api, &token).await, both);

    // A recipe that is rewritten is bought as it now stands, at once.
    let rewritten = json!({
        "title": "Gravy",
        "servings": 3,
        "ingredients": [
            { "name": "flour", "quantity": 1, "unit": "tbsp" },
            { "name": "stock", "quantity": 0.25, "unit": "l" },
        ],
    });
    let path = format!("/v1/recipes/{gravy}");
    call(&api, &token, Method::PUT, &path, Some(rewritten)).await;
    assert_eq!(
        shown(&api, &token).await,
        [
            json!({ "name": "eggs", "quantity": 6.0, "checked": false }),
            json!({
                "name": "Flour",
                "amounts": [
                    { "unit": "g", "quantity": 500.0 },
                    { "unit": "tbsp", "quantity": 1.0 },
                ],
                "checked": false,
            }),
            json!({ "name": "milk", "unit": "l", "quantity": 1.0, "checked": false }),
            json!({ "name": "salt", "checked": false }),
            json!({ "name": "stock", "unit": "l", "quantity": 0.3, "checked": false }),
        ],
        "another unit is another amount of the same item, as it is written"
    );

    // A meal replaced or taken off the list is no longer bought for, and
    // neither is a recipe that is deleted, before it is off the list.
    let path = format!("{ENTRIES}/{first}");
    let replacing = json!({ "recipe_id": crepes, "servings": 2 });
    call(&api, &token, Method::PUT, &path, Some(replacing)).await;
    let eggs = &shown(&api, &token).await[0];
    // A meal for two of a recipe for four is the recipe made once, as it
    // is written: never less.
    assert_eq!(eggs["quantity"], 3.0, "{eggs}");
    let path = format!("/v1/recipes/{crepes}");
    call(&api, &token, Method::DELETE, &path, None).await;
    assert_eq!(
        shown(&api, &token).await,
        [
            json!({ "name": "flour", "unit": "tbsp", "quantity": 1.0, "checked": false }),
            json!({ "name": "stock", "unit": "l", "quantity": 0.3, "checked": false }),
        ]
    );
    let path = format!("{ENTRIES}/{second}");
    call(&api, &token, Method::DELETE, &path, None).await;
    assert_eq!(shown(&api, &token).await, [] as [Value; 0]);

    api.shutdown().await;
}

#[tokio::test]
async fn an_item_stays_checked_while_the_list_leaves_it_as_it_was() {
    let (api, outbox, _node, _dir) = start().await;
    let (token, user_id) = register(&api, &outbox, "alice@example.com").await;
    let crepes = recipe(&api, &token, "Crêpes", 4, crepes()).await;
    let gravy = recipe(&api, &token, "Gravy", 2, gravy()).await;
    pick(&api, &token, json!({ "recipe_id": crepes })).await;

    let flour = item_id(&api, &token, "Flour", Some("g")).await;
    let eggs = item_id(&api, &token, "eggs", None).await;
    let milk = amount_id(&api, &token, "milk", Some("l")).await;
    let salt = item_id(&api, &token, "salt", None).await;

    // Checked, once; and bought by the litre.
    for item in [&flour, &eggs, &salt, &eggs] {
        check(&api, &token, item).await;
    }
    adjust(&api, &token, &milk, 1000.0).await;
    adjust(&api, &token, &milk, 1000.0).await;
    assert_eq!(
        events(&api, &user_id).await,
        4,
        "the same again is not written"
    );
    let alone = [
        json!({ "name": "eggs", "quantity": 3.0, "checked": true }),
        json!({ "name": "Flour", "unit": "g", "quantity": 250.0, "checked": true }),
        json!({
            "name": "milk",
            "unit": "l",
            "quantity": 0.5,
            "adjusted_quantity": 1000.0,
            "checked": false,
        }),
        json!({ "name": "salt", "checked": true }),
    ];
    assert_eq!(shown(&api, &token).await, alone);

    // Another meal on the list: what it takes more of is to buy again,
    // what it leaves as it was stays in the basket. The items are the
    // same ones.
    let second = pick(&api, &token, json!({ "recipe_id": gravy, "servings": 2 })).await;
    assert_eq!(
        shown(&api, &token).await,
        [
            json!({ "name": "butter", "unit": "g", "quantity": 30.0, "checked": false }),
            json!({ "name": "eggs", "quantity": 3.0, "checked": true }),
            json!({ "name": "Flour", "unit": "g", "quantity": 270.0, "checked": false }),
            json!({
                "name": "milk",
                "unit": "l",
                "quantity": 0.5,
                "adjusted_quantity": 1000.0,
                "checked": false,
            }),
            json!({ "name": "salt", "checked": true }),
        ]
    );
    assert_eq!(item_id(&api, &token, "Flour", Some("g")).await, flour);

    // Checked as it now is, it is not for what it was: the list back to
    // what it called for has it to buy.
    check(&api, &token, &flour).await;
    let path = format!("{ENTRIES}/{second}");
    call(&api, &token, Method::DELETE, &path, None).await;
    let unchecked = &shown(&api, &token).await[1];
    assert_eq!(
        *unchecked,
        json!({ "name": "Flour", "unit": "g", "quantity": 250.0, "checked": false })
    );
    check(&api, &token, &flour).await;
    assert_eq!(shown(&api, &token).await, alone);

    // Out of the basket, once; and bought as the list calls for again.
    let before = events(&api, &user_id).await;
    uncheck(&api, &token, &eggs).await;
    uncheck(&api, &token, &eggs).await;
    let path = format!("{GROCERIES}/amounts/{milk}/quantity");
    call(&api, &token, Method::DELETE, &path, None).await;
    call(&api, &token, Method::DELETE, &path, None).await;
    assert_eq!(events(&api, &user_id).await, before + 2);
    assert_eq!(
        shown(&api, &token).await,
        [
            json!({ "name": "eggs", "quantity": 3.0, "checked": false }),
            json!({ "name": "Flour", "unit": "g", "quantity": 250.0, "checked": true }),
            json!({ "name": "milk", "unit": "l", "quantity": 0.5, "checked": false }),
            json!({ "name": "salt", "checked": true }),
        ]
    );

    // An adjusted item is checked and unchecked with its amount, and
    // loses it with the amount the list called for.
    let grams = amount_id(&api, &token, "Flour", Some("g")).await;
    assert_ne!(grams, flour, "an amount is not its item");
    adjust(&api, &token, &grams, 1000.0).await;
    let adjusted = &shown(&api, &token).await[1];
    assert_eq!(
        *adjusted,
        json!({
            "name": "Flour",
            "unit": "g",
            "quantity": 250.0,
            "adjusted_quantity": 1000.0,
            "checked": true,
        })
    );
    pick(&api, &token, json!({ "recipe_id": crepes })).await;
    let doubled = &shown(&api, &token).await[1];
    assert_eq!(
        *doubled,
        json!({ "name": "Flour", "unit": "g", "quantity": 500.0, "checked": false })
    );

    api.shutdown().await;
}

#[tokio::test]
async fn the_same_thing_is_one_item_with_an_amount_for_each_unit_as_written() {
    let (api, outbox, _node, _dir) = start().await;
    let (token, user_id) = register(&api, &outbox, "alice@example.com").await;
    let bread = json!([
        { "name": "Flour", "quantity": 500, "unit": "g" },
        { "name": "flour", "quantity": 700, "unit": "Grammes" },
        { "name": "water", "quantity": 30, "unit": "cl" },
        { "name": "thyme", "quantity": 1, "unit": "handful" },
        { "name": "oil", "quantity": 1, "unit": "c. à s." },
    ]);
    let brioche = json!([
        { "name": "flour", "quantity": 0.5, "unit": "kg" },
        { "name": "water", "quantity": 100, "unit": "ml" },
        { "name": "thyme", "quantity": 2, "unit": "Handful" },
        { "name": "thyme", "quantity": 1, "unit": "sprigs" },
        { "name": "oil", "quantity": 2, "unit": "tbsp" },
    ]);
    let bread = recipe(&api, &token, "Bread", 4, bread).await;
    let brioche = recipe(&api, &token, "Brioche", 4, brioche).await;
    pick(&api, &token, json!({ "recipe_id": bread, "servings": 4 })).await;
    pick(&api, &token, json!({ "recipe_id": brioche, "servings": 4 })).await;

    let flour = |grams: Option<f64>, checked: bool| {
        let mut grams_of = json!({ "unit": "g", "quantity": 1200.0 });
        if let Some(bought) = grams {
            grams_of["adjusted_quantity"] = json!(bought);
        }
        json!({
            "name": "flour",
            "amounts": [grams_of, { "unit": "kg", "quantity": 0.5 }],
            "checked": checked,
        })
    };
    let both = [
        flour(None, false),
        json!({ "name": "oil", "unit": "c. à s.", "quantity": 3.0, "checked": false }),
        json!({
            "name": "thyme",
            "amounts": [
                { "unit": "handful", "quantity": 3.0 },
                { "unit": "sprigs", "quantity": 1.0 },
            ],
            "checked": false,
        }),
        json!({
            "name": "water",
            "amounts": [{ "unit": "cl", "quantity": 30.0 }, { "unit": "ml", "quantity": 100.0 }],
            "checked": false,
        }),
    ];
    assert_eq!(
        shown(&api, &token).await,
        both,
        "one item per name, a unit as it is written and none turned into another"
    );

    // An item is checked whole, whatever it is counted in: once.
    let item = item_id(&api, &token, "flour", Some("kg")).await;
    assert_eq!(item_id(&api, &token, "flour", Some("g")).await, item);
    check(&api, &token, &item).await;
    check(&api, &token, &item).await;
    assert_eq!(events(&api, &user_id).await, 2, "an event for each amount");
    // What is bought instead is said of one amount, in its unit.
    let grams = amount_id(&api, &token, "flour", Some("g")).await;
    adjust(&api, &token, &grams, 1500.0).await;
    assert_eq!(shown(&api, &token).await[0], flour(Some(1500.0), true));
    let db = &api.state.db;
    eventually("the recipes to have their rows", || async {
        let rows: i64 = db
            .fetch_scalar("SELECT count(*) FROM recipes", ())
            .await
            .ok()?;
        (rows == 2).then_some(())
    })
    .await;
    uncheck(&api, &token, &item).await;
    assert_eq!(shown(&api, &token).await[0], flour(Some(1500.0), false));
    check(&api, &token, &item).await;
    assert_eq!(shown(&api, &token).await[0], flour(Some(1500.0), true));

    // In one unit less, it is the same item: what is left of it is as it
    // was said, in the basket.
    let path = format!("/v1/recipes/{brioche}");
    call(&api, &token, Method::DELETE, &path, None).await;
    let alone = json!({
        "name": "Flour",
        "unit": "g",
        "quantity": 1200.0,
        "adjusted_quantity": 1500.0,
        "checked": true,
    });
    assert_eq!(shown(&api, &token).await[0], alone);
    assert_eq!(item_id(&api, &token, "Flour", Some("g")).await, item);

    // In one unit more, it is to buy again: not all of it is in the
    // basket.
    let cups = json!([{ "name": "flour", "quantity": 2, "unit": "cups" }]);
    let cake = recipe(&api, &token, "Cake", 4, cups).await;
    pick(&api, &token, json!({ "recipe_id": cake, "servings": 4 })).await;
    let more = &shown(&api, &token).await[0];
    assert_eq!(more["checked"], false);
    assert_eq!(more["amounts"].as_array().unwrap().len(), 2);
    check(&api, &token, &item).await;
    assert_eq!(shown(&api, &token).await[0]["checked"], true);

    api.shutdown().await;
}

#[tokio::test]
async fn the_same_thing_is_one_item_whatever_its_plural_and_its_accents() {
    let (api, outbox, _node, _dir) = start().await;
    let (token, _) = register(&api, &outbox, "alice@example.com").await;
    let salad = json!([
        { "name": "Tomates", "quantity": 4 },
        { "name": "Échalote", "quantity": 1 },
        { "name": "couscous", "quantity": 200, "unit": "g" },
    ]);
    let sauce = json!([
        { "name": "tomate", "quantity": 2 },
        { "name": "echalote", "quantity": 2 },
        { "name": "tomates", "quantity": 1, "unit": "kg" },
    ]);
    let soup = json!([{ "name": "TOMATE", "quantity": 3 }, { "name": "tomate" }]);
    let salad = recipe(&api, &token, "Salad", 4, salad).await;
    for (title, ingredients) in [("Sauce", sauce), ("Soup", soup)] {
        let id = recipe(&api, &token, title, 4, ingredients).await;
        pick(&api, &token, json!({ "recipe_id": id, "servings": 4 })).await;
    }
    pick(&api, &token, json!({ "recipe_id": salad, "servings": 2 })).await;

    // Named as the recipes spell it: as most of them do, the first met
    // when as many spell it another way, never as it is compared.
    let merged = [
        json!({ "name": "couscous", "unit": "g", "quantity": 200.0, "checked": false }),
        json!({ "name": "echalote", "quantity": 3.0, "checked": false }),
        json!({
            "name": "tomate",
            "amounts": [{ "quantity": 9.0 }, { "unit": "kg", "quantity": 1.0 }],
            "checked": false,
        }),
    ];
    assert_eq!(
        shown(&api, &token).await,
        merged,
        "one item, of the sum of what is counted the same"
    );
    let sorted: Vec<Value> = items(&api, &token).await;
    let sorted: Vec<&str> = sorted
        .iter()
        .map(|item| item["placed_as"].as_str().unwrap())
        .collect();
    assert_eq!(sorted, ["couscou", "echalote", "tomate"]);

    // What is said of the item is said of what all its recipes take,
    // however each spells it: read from the streams, then from the rows
    // of the recipes that take it.
    let tomato = item_id(&api, &token, "tomate", None).await;
    check(&api, &token, &tomato).await;
    let db = &api.state.db;
    eventually("the recipes to have their rows", || async {
        let rows: i64 = db
            .fetch_scalar("SELECT count(*) FROM recipes", ())
            .await
            .ok()?;
        (rows == 3).then_some(())
    })
    .await;
    adjust(&api, &token, &tomato, 8.0).await;
    let said = json!({
        "name": "tomate",
        "amounts": [
            { "quantity": 9.0, "adjusted_quantity": 8.0 },
            { "unit": "kg", "quantity": 1.0 },
        ],
        "checked": true,
    });
    assert_eq!(shown(&api, &token).await[2], said);

    api.shutdown().await;
}

#[tokio::test]
async fn ingredients_an_administrator_says_are_the_same_are_one_item_on_every_list() {
    let (api, outbox, _node, _dir) = start().await;
    let (alice, _) = register(&api, &outbox, "alice@example.com").await;
    let (bob, _) = register(&api, &outbox, "bob@example.com").await;
    let root = sign_in_root(&api).await;
    const SAME: &str = "/v1/admin/ingredients/same";
    const APART: &str = "/v1/admin/ingredients/apart";
    const SEEN: &str = "/v1/admin/ingredients/seen";
    let named = |items: Vec<Value>| -> Vec<(String, f64)> {
        let named = |item: &Value| {
            let name = item["name"].as_str().unwrap().to_owned();
            (name, item["quantity"].as_f64().unwrap())
        };
        items.iter().map(named).collect()
    };
    let one = |name: &str, quantity: f64| (name.to_owned(), quantity);

    for (token, ripe, plain) in [
        (&alice, "Tomates bien mûres", "tomate"),
        (&bob, "tomates bien mûres", "Tomates"),
    ] {
        let salad =
            json!([{ "name": ripe, "quantity": 2 }, { "name": "Courgette", "quantity": 1 }]);
        let sauce =
            json!([{ "name": plain, "quantity": 3 }, { "name": "zucchini", "quantity": 1 }]);
        for (title, ingredients) in [("Salad", salad), ("Sauce", sauce)] {
            let id = recipe(&api, token, title, 4, ingredients).await;
            pick(&api, token, json!({ "recipe_id": id, "servings": 4 })).await;
        }
    }
    let apart = [
        one("Courgette", 1.0),
        one("tomate", 3.0),
        one("Tomates bien mûres", 2.0),
        one("zucchini", 1.0),
    ];
    assert_eq!(named(shown(&api, &alice).await), apart);
    let ripe = item_id(&api, &alice, "Tomates bien mûres", None).await;
    check(&api, &alice, &ripe).await;

    // Nobody but an administrator says names the same, apart or seen.
    let body = json!({ "names": ["tomates bien mûres"], "same_as": "tomate" });
    for (path, body) in [
        (SAME, body.clone()),
        (APART, json!({ "name": "tomate" })),
        (SEEN, json!({ "names": ["tomate"] })),
        (
            "/v1/admin/ingredients/refused",
            json!({ "name": "lait de coco", "same_as": "lait" }),
        ),
    ] {
        let (status, _) = api.call(Method::PUT, path, None, Some(body.clone())).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert_eq!(
            api.call(Method::PUT, path, Some(&alice), Some(body)).await,
            (StatusCode::FORBIDDEN, refusal("not_allowed"))
        );
    }
    assert_eq!(named(shown(&api, &alice).await), apart);

    // Said once, however the names are spelled: one item for every user,
    // named as their own recipes spell it, the first of them when they
    // tie. Said again, nothing more is written.
    for _ in 0..2 {
        call(&api, &root, Method::PUT, SAME, Some(body.clone())).await;
    }
    let courgette = json!({ "names": ["Zucchinis"], "same_as": "COURGETTE" });
    call(&api, &root, Method::PUT, SAME, Some(courgette)).await;
    call(
        &api,
        &root,
        Method::PUT,
        SEEN,
        Some(json!({ "names": ["sel"] })),
    )
    .await;
    let written = evento::read::<IngredientNames>(STREAM)
        .execute(&api.state.executor)
        .await
        .unwrap();
    assert_eq!(written.len(), 3, "{written:?}");
    let same = [one("Courgette", 2.0), one("Tomates bien mûres", 5.0)];
    assert_eq!(named(shown(&api, &alice).await), same);
    assert_eq!(
        named(shown(&api, &bob).await),
        [one("Courgette", 2.0), one("tomates bien mûres", 5.0)],
        "who writes it another way reads it their way"
    );
    // The item is known by the name the others are the same as: what was
    // said of the one it was is no longer said, and what is said of it is
    // said of what all its recipes take.
    let merged = &items(&api, &alice).await[1];
    assert_eq!(merged["placed_as"], "tomate");
    assert_eq!(merged["checked"], false);
    assert_ne!(merged["id"], json!(ripe));
    let tomato = id(merged).to_owned();
    check(&api, &alice, &tomato).await;
    adjust(&api, &alice, &tomato, 6.0).await;
    let said = &shown(&api, &alice).await[1];
    assert_eq!(
        (&said["checked"], &said["adjusted_quantity"]),
        (&json!(true), &json!(6.0))
    );

    // Taken out of its group, a name is an item of its own again.
    for _ in 0..2 {
        let body = json!({ "name": "Tomates bien mûres" });
        call(&api, &root, Method::PUT, APART, Some(body)).await;
    }
    assert_eq!(
        named(shown(&api, &alice).await),
        [
            one("Courgette", 2.0),
            one("tomate", 3.0),
            one("Tomates bien mûres", 2.0),
        ]
    );

    // Two names said not to be the same merge nothing, and take nothing
    // apart: it is for admin to propose them no more.
    let refused = json!({ "name": "Courgettes", "same_as": "zucchini" });
    let path = "/v1/admin/ingredients/refused";
    call(&api, &root, Method::PUT, path, Some(refused)).await;
    assert_eq!(items(&api, &alice).await.len(), 3);

    // A body that names nothing is refused.
    let (status, body) = api
        .call(
            Method::PUT,
            SAME,
            Some(&root),
            Some(json!({ "names": [], "same_as": "" })),
        )
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");

    api.shutdown().await;
}

#[tokio::test]
async fn an_item_is_read_from_the_tables_and_never_behind_the_streams() {
    let (api, outbox, _node, _dir) = start().await;
    let (token, _) = register(&api, &outbox, "alice@example.com").await;
    let crepes = recipe(&api, &token, "Crêpes", 4, crepes()).await;
    let gravy = recipe(&api, &token, "Gravy", 2, gravy()).await;
    let body = json!({ "name": "Sunday roast", "recipe_ids": [gravy] });
    let (status, roast) = api.post("/v1/plats", Some(&token), body).await;
    assert_eq!(status, StatusCode::CREATED, "{roast}");
    pick(&api, &token, json!({ "recipe_id": crepes, "servings": 4 })).await;
    pick(
        &api,
        &token,
        json!({ "plat_id": id(&roast), "servings": 2 }),
    )
    .await;
    let flour = item_id(&api, &token, "Flour", Some("g")).await;
    let quantity = |items: Vec<Value>| items[2]["quantity"].as_f64().unwrap();
    assert_eq!(quantity(shown(&api, &token).await), 270.0);

    // The rows written over, behind the api's back: each recipe feeds half
    // as many. The groceries answer what the rows hold once their
    // subscriptions are past every event, so it is them they read, not a
    // stream for each recipe.
    let db = &api.state.db;
    eventually("the recipes to have their rows", || async {
        let rows: i64 = db
            .fetch_scalar("SELECT count(*) FROM recipes", ())
            .await
            .ok()?;
        (rows == 2).then_some(())
    })
    .await;
    db.execute("UPDATE recipes SET servings = servings / 2", ())
        .await
        .unwrap();
    eventually("the groceries to be read from the rows", || async {
        (quantity(shown(&api, &token).await) == 540.0).then_some(())
    })
    .await;

    // A check is said of the item as the rows have it, read of the recipes
    // that take it: said of what the streams hold, it would be of another
    // amount, and nothing.
    check(&api, &token, &flour).await;
    assert_eq!(said(&api, &token).await, json!([["Flour", true, null]]));
    let butter = amount_id(&api, &token, "butter", Some("g")).await;
    adjust(&api, &token, &butter, 250.0).await;
    assert_eq!(
        said(&api, &token).await,
        json!([["butter", false, 250.0], ["Flour", true, null]])
    );

    // What a command changes is bought as it now stands at once all the
    // same: its row is behind, and known to be.
    let rewritten = json!({
        "title": "Gravy",
        "servings": 2,
        "ingredients": [{ "name": "flour", "quantity": 10, "unit": "g" }],
    });
    let path = format!("/v1/recipes/{gravy}");
    call(&api, &token, Method::PUT, &path, Some(rewritten)).await;
    let items = shown(&api, &token).await;
    assert_eq!(items.len(), 4, "{items:?}");
    assert_eq!(items[1]["quantity"], 510.0, "{items:?}");
    assert_eq!(items[1]["checked"], false, "{items:?}");
    check(&api, &token, &flour).await;
    assert_eq!(said(&api, &token).await, json!([["Flour", true, null]]));

    api.shutdown().await;
}

#[tokio::test]
async fn several_items_are_checked_in_one_write() {
    let (api, outbox, _node, _dir) = start().await;
    let (token, user_id) = register(&api, &outbox, "alice@example.com").await;
    let crepes = recipe(&api, &token, "Crêpes", 4, crepes()).await;
    pick(&api, &token, json!({ "recipe_id": crepes })).await;
    let flour = item_id(&api, &token, "Flour", Some("g")).await;
    let eggs = item_id(&api, &token, "eggs", None).await;
    let salt = item_id(&api, &token, "salt", None).await;
    let checks = format!("{GROCERIES}/checks");
    let said = |items: Value| Some(json!({ "items": items }));
    let checked = |items: Vec<Value>| -> Vec<String> {
        let in_basket = items.iter().filter(|item| item["checked"] == true);
        in_basket
            .map(|item| item["name"].as_str().unwrap().to_owned())
            .collect()
    };

    // What was checked in the shop, without a connection: one write, of
    // the items that are not as said yet. One the list does not call for
    // is left out, and of one said twice the last stands.
    check(&api, &token, &eggs).await;
    let body = said(json!([
        { "id": flour, "checked": true },
        { "id": eggs, "checked": true },
        { "id": "0".repeat(32), "checked": true },
        { "id": salt, "checked": false },
        { "id": salt, "checked": true },
    ]));
    call(&api, &token, Method::PUT, &checks, body.clone()).await;
    assert_eq!(events(&api, &user_id).await, 3);
    assert_eq!(
        checked(shown(&api, &token).await),
        ["eggs", "Flour", "salt"]
    );
    let stream = evento::read::<Groceries>(&user_id)
        .execute(&api.state.executor)
        .await
        .unwrap();
    let written: Vec<_> = stream.iter().map(|event| event.timestamp).collect();
    assert_eq!(written[1], written[2], "one write: {written:?}");

    // The same again writes nothing; back among what is to buy as well.
    call(&api, &token, Method::PUT, &checks, body).await;
    assert_eq!(events(&api, &user_id).await, 3);
    let body = said(json!([{ "id": flour, "checked": false }, { "id": eggs, "checked": true }]));
    call(&api, &token, Method::PUT, &checks, body).await;
    assert_eq!(events(&api, &user_id).await, 4);
    assert_eq!(checked(shown(&api, &token).await), ["eggs", "salt"]);

    // Something is said, of no more items than a list holds.
    let (status, body) = api
        .call(Method::PUT, &checks, Some(&token), said(json!([])))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["fields"][0]["field"], "items", "{body}");
    let many: Vec<Value> = (0..201)
        .map(|_| json!({ "id": flour, "checked": true }))
        .collect();
    let (status, body) = api
        .call(Method::PUT, &checks, Some(&token), said(json!(many)))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["fields"][0]["code"], "too_many", "{body}");
    assert_eq!(events(&api, &user_id).await, 4);

    api.shutdown().await;
}

#[tokio::test]
async fn groceries_are_their_user_s_alone() {
    let (api, outbox, _node, _dir) = start().await;
    let (alice, _) = register(&api, &outbox, "alice@example.com").await;
    let (bob, bob_id) = register(&api, &outbox, "bob@example.com").await;
    let crepes = recipe(&api, &alice, "Crêpes", 4, crepes()).await;
    pick(&api, &alice, json!({ "recipe_id": crepes })).await;
    let flour = item_id(&api, &alice, "Flour", Some("g")).await;
    let quantity = json!({ "quantity": 2 });

    // Bob's list calls for nothing: there is no item of his to say
    // anything of, and nothing is said of hers.
    assert_eq!(shown(&api, &bob).await, [] as [Value; 0]);
    let checking = format!("{GROCERIES}/items/{flour}/check");
    let grams = amount_id(&api, &alice, "Flour", Some("g")).await;
    let adjusting = format!("{GROCERIES}/amounts/{grams}/quantity");
    let unknown = format!("{GROCERIES}/items/{}/check", "x".repeat(300));
    for (method, path, body) in [
        (Method::PUT, checking.as_str(), None),
        (Method::DELETE, checking.as_str(), None),
        (Method::PUT, adjusting.as_str(), Some(quantity.clone())),
        (Method::DELETE, adjusting.as_str(), None),
        (Method::PUT, unknown.as_str(), None),
    ] {
        let (status, body) = api.call(method.clone(), path, Some(&bob), body).await;
        assert_eq!(
            (status, body),
            (StatusCode::NOT_FOUND, refusal("grocery_item_not_found")),
            "{method} {path}"
        );
    }
    // Said of several, her item is none of his: left out.
    let checks = format!("{GROCERIES}/checks");
    let several = json!({ "items": [{ "id": flour, "checked": true }] });
    call(&api, &bob, Method::PUT, &checks, Some(several.clone())).await;
    assert_eq!(events(&api, &bob_id).await, 0);
    let hers = shown(&api, &alice).await;
    assert!(hers.iter().all(|item| item["checked"] == false), "{hers:?}");

    // An amount is one a recipe could say.
    let (status, body) = api
        .call(
            Method::PUT,
            &adjusting,
            Some(&alice),
            Some(json!({ "quantity": 0 })),
        )
        .await;
    assert_eq!(
        (status, body),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            invalid(json!([{
                "field": "quantity",
                "code": "range",
                "message": "This must be between 0.001 and 1000000.0.",
                "params": { "min": 0.001, "max": 1000000.0 },
            }]))
        )
    );
    let (status, body) = api
        .call(Method::PUT, &adjusting, Some(&alice), Some(json!({})))
        .await;
    assert_eq!(
        (status, body),
        (StatusCode::UNPROCESSABLE_ENTITY, refusal("invalid_request"))
    );

    // Nobody signed in reads or writes anything.
    for (method, path, body) in [
        (Method::GET, GROCERIES, None),
        (Method::PUT, checks.as_str(), Some(several)),
        (Method::PUT, checking.as_str(), None),
        (Method::DELETE, checking.as_str(), None),
        (Method::PUT, adjusting.as_str(), Some(quantity)),
        (Method::DELETE, adjusting.as_str(), None),
    ] {
        let (status, body) = api.call(method.clone(), path, None, body).await;
        assert_eq!(
            (status, body),
            (StatusCode::UNAUTHORIZED, refusal("sign_in_required")),
            "{method} {path}"
        );
    }

    api.shutdown().await;
}

#[tokio::test]
async fn groceries_checked_thousands_of_times_are_read_from_a_snapshot() {
    const TAPS: u16 = 4000;
    let (api, outbox, _node, _dir) = start().await;
    let (token, user_id) = register(&api, &outbox, "alice@example.com").await;
    let crepes = recipe(&api, &token, "Crêpes", 4, crepes()).await;
    pick(&api, &token, json!({ "recipe_id": crepes })).await;
    let flour = item_id(&api, &token, "Flour", Some("g")).await;
    check(&api, &token, &flour).await;
    tap(&api, &user_id, 1, TAPS).await;

    // A read leaves a snapshot of what it folded, once the node holds the
    // events for good: the next one starts from it.
    let last = evento::read::<Groceries>(&user_id)
        .backward()
        .limit(1)
        .page(&api.state.executor)
        .await
        .unwrap();
    let last = last.edges[0].cursor.clone();
    eventually("the whole stream to be in the snapshot", || async {
        items(&api, &token).await;
        (snapshot_cursor(&api, &user_id).await? == last).then_some(())
    })
    .await;

    // What is said next is said over the snapshot: at the version it holds,
    // of the groceries it holds.
    let eggs = item_id(&api, &token, "eggs", None).await;
    adjust(&api, &token, &eggs, 6.0).await;
    assert_eq!(events(&api, &user_id).await, usize::from(TAPS) + 2);
    check(&api, &token, &flour).await;
    assert_eq!(events(&api, &user_id).await, usize::from(TAPS) + 2);
    assert_eq!(
        said(&api, &token).await,
        json!([["eggs", false, 6.0], ["Flour", true, null]])
    );

    api.shutdown().await;
}

#[tokio::test]
async fn groceries_whose_stream_is_full_go_on_in_the_next_one() {
    let (api, outbox, _node, _dir) = start().await;
    let (token, user_id) = register(&api, &outbox, "alice@example.com").await;
    let crepes = recipe(&api, &token, "Crêpes", 4, crepes()).await;
    pick(&api, &token, json!({ "recipe_id": crepes })).await;
    let flour = item_id(&api, &token, "Flour", Some("g")).await;
    let eggs = item_id(&api, &token, "eggs", None).await;
    let milk = amount_id(&api, &token, "milk", Some("l")).await;
    check(&api, &token, &flour).await;
    adjust(&api, &token, &milk, 2.0).await;
    tap(&api, &user_id, 2, STREAM_FULL - 2).await;

    // The stream is full: what was said holds, and what is said next
    // starts the stream after it, with what the full one left.
    assert_eq!(
        said(&api, &token).await,
        json!([["Flour", true, null], ["milk", false, 2.0]])
    );
    check(&api, &token, &eggs).await;
    let next = stream_id(&user_id, 1);
    assert_eq!(events(&api, &user_id).await, usize::from(STREAM_FULL));
    let continued = evento::read::<Groceries>(&next)
        .decode(&api.state.executor)
        .await
        .unwrap();
    assert_eq!(continued.len(), 2, "{continued:?}");
    let GroceriesEvent::Continued(start) = &continued[0] else {
        panic!("the stream starts with {:?}", continued[0]);
    };
    let carried: Vec<&str> = start
        .marks
        .iter()
        .map(|mark| mark.item_id.as_str())
        .collect();
    // What is said of an item is kept by its amounts.
    let grams = amount_id(&api, &token, "Flour", Some("g")).await;
    let mut expected = [grams.as_str(), milk.as_str()];
    expected.sort_unstable();
    assert_eq!(carried, expected);
    assert_eq!(
        said(&api, &token).await,
        json!([
            ["eggs", true, null],
            ["Flour", true, null],
            ["milk", false, 2.0]
        ])
    );

    // And goes on there, the full one left as it is.
    uncheck(&api, &token, &flour).await;
    check(&api, &token, &eggs).await;
    assert_eq!(events(&api, &user_id).await, usize::from(STREAM_FULL));
    assert_eq!(events(&api, &next).await, 3);
    assert_eq!(
        said(&api, &token).await,
        json!([["eggs", true, null], ["milk", false, 2.0]])
    );

    api.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn groceries_checked_on_a_node_are_read_on_the_others() {
    let cluster = TestCluster::start(3).await;
    let outbox = Arc::new(Outbox::default());
    let mut apis = Vec::new();
    for (id, node) in cluster.nodes.iter().enumerate() {
        apis.push(Api::over(node, &format!("api-{id}"), outbox.clone(), 3600).await);
    }
    let (token, _) = register(&apis[0], &outbox, "alice@example.com").await;
    let crepes = recipe(&apis[0], &token, "Crêpes", 4, crepes()).await;
    pick(&apis[1], &token, json!({ "recipe_id": crepes })).await;

    // Worked out on every node from the list filled on one; checked on
    // one, adjusted on another.
    for api in &apis {
        eventually("the groceries to be read on the node", || async {
            (items(api, &token).await.len() == 4).then_some(())
        })
        .await;
    }
    let flour = item_id(&apis[2], &token, "Flour", Some("g")).await;
    check(&apis[2], &token, &flour).await;
    let grams = amount_id(&apis[2], &token, "Flour", Some("g")).await;
    adjust(&apis[0], &token, &grams, 1000.0).await;
    for api in &apis {
        eventually("the item to be checked on the node", || async {
            let items = items(api, &token).await;
            let flour = items.iter().find(|item| item["id"] == flour.as_str())?;
            let bought = &flour["amounts"][0]["adjusted_quantity"];
            (flour["checked"] == true && *bought == 1000.0).then_some(())
        })
        .await;
    }

    for api in apis {
        api.shutdown().await;
    }
    cluster.shutdown().await;
}
