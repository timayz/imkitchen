//! The aisles a user sorts their groceries into, through the api's
//! routes: made, renamed, removed and put in order by them, an item put in
//! one for every list that calls for it.

mod helpers;

use axum::http::{Method, StatusCode};
use helpers::api::{Api, invalid, refusal, register, start};
use imkitchen_aggregates::aisles::Aisles;
use serde_json::{Value, json};

const GROCERIES: &str = "/v1/groceries";
const AISLES: &str = "/v1/groceries/aisles";
const ENTRIES: &str = "/v1/list/entries";

fn id(thing: &Value) -> &str {
    thing["id"].as_str().unwrap()
}

/// Writes a recipe of the user `token` signs in and answers its id.
async fn recipe(api: &Api, token: &str, title: &str, ingredients: Value) -> String {
    let body = json!({ "title": title, "servings": 4, "ingredients": ingredients });
    let (status, body) = api.post("/v1/recipes", Some(token), body).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    id(&body).to_owned()
}

/// Puts a recipe on the list and answers the id of its entry.
async fn pick(api: &Api, token: &str, recipe_id: &str) -> String {
    let body = json!({ "recipe_id": recipe_id });
    let (status, body) = api.post(ENTRIES, Some(token), body).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    id(&body).to_owned()
}

async fn groceries(api: &Api, token: &str) -> Value {
    let (status, body) = api.get(GROCERIES, Some(token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body
}

/// The names of the aisles of the user `token` signs in, in their order.
async fn aisles(api: &Api, token: &str) -> Value {
    let groceries = groceries(api, token).await;
    let aisles = groceries["aisles"].as_array().unwrap();
    aisles.iter().map(|aisle| aisle["name"].clone()).collect()
}

/// Each item of the groceries of the user `token` signs in, as its name,
/// the units it is counted in and the name of the aisle it is in.
async fn sorted(api: &Api, token: &str) -> Vec<Value> {
    let groceries = groceries(api, token).await;
    let aisles = groceries["aisles"].as_array().unwrap();
    let items = groceries["items"].as_array().unwrap();
    items
        .iter()
        .map(|item| {
            let aisle = aisles
                .iter()
                .find(|aisle| Some(&aisle["id"]) == item.get("aisle_id"));
            assert_eq!(aisle.is_some(), item.get("aisle_id").is_some(), "{item}");
            let units: Vec<&str> = item["amounts"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|amount| amount.get("unit")?.as_str())
                .collect();
            json!([
                item["name"],
                units.join(", "),
                aisle.map(|aisle| &aisle["name"])
            ])
        })
        .collect()
}

/// The id of the item `name`.
async fn item_id(api: &Api, token: &str, name: &str) -> String {
    let groceries = groceries(api, token).await;
    let items = groceries["items"].as_array().unwrap();
    let item = items.iter().find(|item| item["name"] == name);
    id(item.unwrap_or_else(|| panic!("no {name} in {items:?}"))).to_owned()
}

async fn call(api: &Api, token: &str, method: Method, path: &str, body: Option<Value>) {
    let (status, body) = api.call(method, path, Some(token), body).await;
    assert_eq!((status, body), (StatusCode::NO_CONTENT, Value::Null));
}

/// Makes an aisle of the user `token` signs in and answers its id.
async fn make(api: &Api, token: &str, name: &str) -> String {
    let (status, body) = api.post(AISLES, Some(token), json!({ "name": name })).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    id(&body).to_owned()
}

async fn place(api: &Api, token: &str, item_id: &str, aisle_id: &str) {
    let path = format!("{GROCERIES}/items/{item_id}/aisle");
    let body = json!({ "aisle_id": aisle_id });
    call(api, token, Method::PUT, &path, Some(body)).await;
}

async fn order(api: &Api, token: &str, ids: &[&str]) {
    call(api, token, Method::PUT, AISLES, Some(json!({ "ids": ids }))).await;
}

async fn events(api: &Api, user_id: &str) -> usize {
    let stream = evento::read::<Aisles>(user_id)
        .execute(&api.state.executor)
        .await
        .unwrap();
    stream.len()
}

fn crepes() -> Value {
    json!([
        { "name": "Flour", "quantity": 250, "unit": "g" },
        { "name": "eggs", "quantity": 3 },
        { "name": "milk", "quantity": 0.5, "unit": "l" },
    ])
}

#[tokio::test]
async fn aisles_are_made_renamed_ordered_and_removed_by_their_user() {
    let (api, outbox, _node, _dir) = start().await;
    let (alice, alice_id) = register(&api, &outbox, "alice@example.com").await;

    // A user who made none has none, and no stream.
    assert_eq!(aisles(&api, &alice).await, json!([]));
    assert_eq!(events(&api, &alice_id).await, 0);

    // Each comes after those there are, by the name given, trimmed.
    let (status, dairy) = api
        .post(AISLES, Some(&alice), json!({ "name": "  Dairy " }))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{dairy}");
    assert_eq!(dairy["name"], "Dairy");
    let dairy = id(&dairy).to_owned();
    let grocery = make(&api, &alice, "Grocery").await;
    let bakery = make(&api, &alice, "Bakery").await;
    assert_eq!(
        aisles(&api, &alice).await,
        json!(["Dairy", "Grocery", "Bakery"])
    );

    // Renamed; the name it has writes nothing.
    let renaming = format!("{AISLES}/{grocery}");
    let name = json!({ "name": "Épicerie" });
    call(&api, &alice, Method::PUT, &renaming, Some(name.clone())).await;
    let written = events(&api, &alice_id).await;
    call(&api, &alice, Method::PUT, &renaming, Some(name)).await;
    assert_eq!(events(&api, &alice_id).await, written);

    // In the order she walks them: one left out comes after those named,
    // an id that is no aisle's and one said twice count for nothing.
    order(&api, &alice, &[&bakery, "nope", &dairy, &bakery]).await;
    assert_eq!(
        aisles(&api, &alice).await,
        json!(["Bakery", "Dairy", "Épicerie"])
    );
    let written = events(&api, &alice_id).await;
    order(&api, &alice, &[&bakery, &dairy, &grocery]).await;
    order(&api, &alice, &[&bakery]).await;
    order(&api, &alice, &[]).await;
    assert_eq!(events(&api, &alice_id).await, written, "the order it is in");
    order(&api, &alice, &[&grocery]).await;
    assert_eq!(
        aisles(&api, &alice).await,
        json!(["Épicerie", "Bakery", "Dairy"])
    );

    // Removed, and removed again.
    let removing = format!("{AISLES}/{bakery}");
    call(&api, &alice, Method::DELETE, &removing, None).await;
    let written = events(&api, &alice_id).await;
    call(&api, &alice, Method::DELETE, &removing, None).await;
    assert_eq!(events(&api, &alice_id).await, written);
    assert_eq!(aisles(&api, &alice).await, json!(["Épicerie", "Dairy"]));
    let (status, body) = api
        .call(
            Method::PUT,
            &removing,
            Some(&alice),
            Some(json!({ "name": "Bread" })),
        )
        .await;
    assert_eq!(
        (status, body),
        (StatusCode::NOT_FOUND, refusal("aisle_not_found"))
    );

    // A name is a few words.
    for name in ["   ".to_owned(), "x".repeat(41)] {
        for (method, path) in [(Method::POST, AISLES), (Method::PUT, renaming.as_str())] {
            let body = json!({ "name": name });
            let (status, body) = api.call(method, path, Some(&alice), Some(body)).await;
            let fields = json!([{
                "field": "name",
                "code": "length",
                "message": "This must be between 1 and 40 characters.",
                "params": { "min": 1, "max": 40 },
            }]);
            assert_eq!(
                (status, body),
                (StatusCode::UNPROCESSABLE_ENTITY, invalid(fields))
            );
        }
    }

    // Thirty at most.
    for nth in 2..30 {
        make(&api, &alice, &format!("Aisle {nth}")).await;
    }
    let (status, body) = api
        .post(AISLES, Some(&alice), json!({ "name": "One more" }))
        .await;
    assert_eq!(
        (status, body),
        (StatusCode::UNPROCESSABLE_ENTITY, refusal("aisles_full"))
    );
}

#[tokio::test]
async fn an_item_put_in_an_aisle_is_there_on_every_list_that_calls_for_it() {
    let (api, outbox, _node, _dir) = start().await;
    let (alice, alice_id) = register(&api, &outbox, "alice@example.com").await;
    let crepes = recipe(&api, &alice, "Crêpes", crepes()).await;
    let cake = json!([
        { "name": "flour", "quantity": 2, "unit": "cups" },
        { "name": "FLOUR", "quantity": 1, "unit": "kg" },
        { "name": "sugar", "quantity": 100, "unit": "g" },
    ]);
    let cake = recipe(&api, &alice, "Cake", cake).await;
    let entry = pick(&api, &alice, &crepes).await;
    let grocery = make(&api, &alice, "Grocery").await;
    let dairy = make(&api, &alice, "Dairy").await;

    // Nothing is guessed: an item is in no aisle until it is put in one.
    assert_eq!(
        json!(sorted(&api, &alice).await),
        json!([
            ["eggs", "", null],
            ["Flour", "g", null],
            ["milk", "l", null],
        ])
    );
    let flour = item_id(&api, &alice, "Flour").await;
    let milk = item_id(&api, &alice, "milk").await;
    place(&api, &alice, &flour, &grocery).await;
    place(&api, &alice, &milk, &dairy).await;
    let written = events(&api, &alice_id).await;
    place(&api, &alice, &flour, &grocery).await;
    assert_eq!(
        events(&api, &alice_id).await,
        written,
        "where it already is"
    );
    assert_eq!(
        json!(sorted(&api, &alice).await),
        json!([
            ["eggs", "", null],
            ["Flour", "g", "Grocery"],
            ["milk", "l", "Dairy"],
        ])
    );

    // Checked or not is of this list; the aisle is not, nor of an amount
    // or of what the thing is counted in.
    let checking = format!("{GROCERIES}/items/{flour}/check");
    call(&api, &alice, Method::PUT, &checking, None).await;
    let path = format!("{ENTRIES}/{entry}");
    call(&api, &alice, Method::DELETE, &path, None).await;
    assert_eq!(sorted(&api, &alice).await, [] as [Value; 0]);
    pick(&api, &alice, &cake).await;
    pick(&api, &alice, &crepes).await;
    assert_eq!(
        json!(sorted(&api, &alice).await),
        json!([
            ["eggs", "", null],
            ["flour", "cups, g, kg", "Grocery"],
            ["milk", "l", "Dairy"],
            ["sugar", "g", null],
        ])
    );

    // Moved to another aisle: it is the same item, whatever it is
    // counted in.
    let cups = item_id(&api, &alice, "flour").await;
    assert_eq!(cups, flour);
    place(&api, &alice, &cups, &dairy).await;
    assert_eq!(
        sorted(&api, &alice).await[1],
        json!(["flour", "cups, g, kg", "Dairy"])
    );

    // Taken out of any, and taken out again.
    let placing = format!("{GROCERIES}/items/{cups}/aisle");
    call(&api, &alice, Method::DELETE, &placing, None).await;
    let written = events(&api, &alice_id).await;
    call(&api, &alice, Method::DELETE, &placing, None).await;
    assert_eq!(events(&api, &alice_id).await, written);
    assert_eq!(
        sorted(&api, &alice).await[1],
        json!(["flour", "cups, g, kg", null])
    );

    // Removing an aisle leaves what was in it in no aisle, and to buy.
    let removing = format!("{AISLES}/{dairy}");
    call(&api, &alice, Method::DELETE, &removing, None).await;
    let left = sorted(&api, &alice).await;
    assert_eq!(left.len(), 4);
    assert_eq!(left[2], json!(["milk", "l", null]));
    // An aisle made after it does not take what the removed one held.
    make(&api, &alice, "Dairy").await;
    assert_eq!(sorted(&api, &alice).await[2], json!(["milk", "l", null]));
}

#[tokio::test]
async fn aisles_are_their_user_s_alone() {
    let (api, outbox, _node, _dir) = start().await;
    let (alice, _) = register(&api, &outbox, "alice@example.com").await;
    let (bob, bob_id) = register(&api, &outbox, "bob@example.com").await;
    let crepes = recipe(&api, &alice, "Crêpes", crepes()).await;
    pick(&api, &alice, &crepes).await;
    let hers = make(&api, &alice, "Grocery").await;
    let flour = item_id(&api, &alice, "Flour").await;
    place(&api, &alice, &flour, &hers).await;

    // Bob sees none of hers, and says nothing of them.
    assert_eq!(aisles(&api, &bob).await, json!([]));
    let renaming = format!("{AISLES}/{hers}");
    let (status, body) = api
        .call(
            Method::PUT,
            &renaming,
            Some(&bob),
            Some(json!({ "name": "Mine" })),
        )
        .await;
    assert_eq!(
        (status, body),
        (StatusCode::NOT_FOUND, refusal("aisle_not_found"))
    );
    call(&api, &bob, Method::DELETE, &renaming, None).await;
    order(&api, &bob, &[&hers]).await;
    assert_eq!(events(&api, &bob_id).await, 0);

    // Her item is none of his, and her aisle none he can put his in.
    let placing = format!("{GROCERIES}/items/{flour}/aisle");
    let aisle = json!({ "aisle_id": hers });
    for (method, body) in [(Method::PUT, Some(aisle.clone())), (Method::DELETE, None)] {
        let (status, body) = api.call(method, &placing, Some(&bob), body).await;
        assert_eq!(
            (status, body),
            (StatusCode::NOT_FOUND, refusal("grocery_item_not_found"))
        );
    }
    let his = recipe(&api, &bob, "Crêpes", self::crepes()).await;
    pick(&api, &bob, &his).await;
    let (status, body) = api
        .call(Method::PUT, &placing, Some(&bob), Some(aisle))
        .await;
    assert_eq!(
        (status, body),
        (StatusCode::NOT_FOUND, refusal("aisle_not_found"))
    );
    assert_eq!(events(&api, &bob_id).await, 0);

    // Hers are as she left them, and nobody reads any without a session.
    assert_eq!(aisles(&api, &alice).await, json!(["Grocery"]));
    assert_eq!(
        sorted(&api, &alice).await[1],
        json!(["Flour", "g", "Grocery"])
    );
    let (status, body) = api.post(AISLES, None, json!({ "name": "Open" })).await;
    assert_eq!(
        (status, body),
        (StatusCode::UNAUTHORIZED, refusal("sign_in_required"))
    );
}
