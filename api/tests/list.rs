//! The list of a user, through the api's routes: generated as their
//! settings say or picked by hand, theirs alone, and rid of the recipes and
//! the plats that are deleted.

mod helpers;

use std::sync::Arc;

use axum::http::{Method, StatusCode};
use helpers::api::{Api, Outbox, invalid, refusal, register, start};
use helpers::{TestCluster, eventually};
use imkitchen_aggregates::list::List;
use serde_json::{Value, json};

const LIST: &str = "/v1/list";
const ENTRIES: &str = "/v1/list/entries";
const GENERATE: &str = "/v1/list/generate";

fn id(thing: &Value) -> &str {
    thing["id"].as_str().unwrap()
}

/// Writes a recipe of the user `token` signs in, titled `title`, and
/// answers it as a list shows it, once the list of the recipes does.
async fn recipe(api: &Api, token: &str, title: &str) -> Value {
    let body = json!({ "title": title, "servings": 4 });
    let (status, body) = api.post("/v1/recipes", Some(token), body).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let id = id(&body).to_owned();
    eventually(&format!("the recipe {title} to be listed"), || async {
        let (_, list) = api.get("/v1/recipes?limit=100", Some(token)).await;
        let listed = list["recipes"].as_array()?;
        listed.iter().find(|recipe| recipe["id"] == id).cloned()
    })
    .await
}

/// Composes a plat of the user `token` signs in and answers it, once the
/// list of the plats shows it.
async fn plat(api: &Api, token: &str, name: &str, recipes: &[&Value]) -> Value {
    let recipe_ids: Vec<&str> = recipes.iter().map(|recipe| id(recipe)).collect();
    let body = json!({ "name": name, "recipe_ids": recipe_ids });
    let (status, body) = api.post("/v1/plats", Some(token), body).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let id = id(&body).to_owned();
    eventually(&format!("the plat {name} to be listed"), || async {
        let (_, list) = api.get("/v1/plats?limit=100", Some(token)).await;
        let listed = list["plats"].as_array()?;
        listed.iter().find(|plat| plat["id"] == id).cloned()
    })
    .await
}

/// The entries of the list of the user `token` signs in, as the api
/// answers them now.
async fn entries(api: &Api, token: &str) -> Vec<Value> {
    let (status, body) = api.get(LIST, Some(token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["entries"].as_array().unwrap().clone()
}

/// Puts a meal on the list and answers its entry.
async fn pick(api: &Api, token: &str, body: Value) -> Value {
    let (status, body) = api.post(ENTRIES, Some(token), body).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body
}

/// Generates the list and answers its entries.
async fn generate(api: &Api, token: &str) -> Vec<Value> {
    let (status, body) = api.post(GENERATE, Some(token), json!({})).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["entries"].as_array().unwrap().clone()
}

async fn set_list(api: &Api, token: &str, settings: Value) {
    let (status, body) = api
        .call(
            Method::PUT,
            "/v1/settings/list",
            Some(token),
            Some(settings),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
}

/// What a meal is, whatever its entry: the id of its recipe or of its
/// plat.
fn meal(entry: &Value) -> (&str, &str) {
    match entry.get("recipe") {
        Some(recipe) => ("recipe", id(recipe)),
        None => ("plat", id(&entry["plat"])),
    }
}

async fn events(api: &Api, user_id: &str) -> usize {
    let stream = evento::read::<List>(user_id)
        .execute(&api.state.executor)
        .await
        .unwrap();
    stream.len()
}

#[tokio::test]
async fn a_user_picks_replaces_and_removes_the_meals_of_their_list() {
    let (api, outbox, _node, _dir) = start().await;
    let (token, user_id) = register(&api, &outbox, "alice@example.com").await;
    let soup = recipe(&api, &token, "Soup").await;
    let chicken = recipe(&api, &token, "Roast chicken").await;
    let roast = plat(&api, &token, "Sunday roast", &[&chicken]).await;

    // There from the start, empty.
    let (status, list) = api.get(LIST, Some(&token)).await;
    assert_eq!((status, list), (StatusCode::OK, json!({ "entries": [] })));

    // A recipe, for as many as the settings say; a plat, for as many as
    // asked; and the recipe once more.
    let first = pick(&api, &token, json!({ "recipe_id": id(&soup) })).await;
    assert_eq!(
        first,
        json!({ "id": id(&first), "servings": 4, "recipe": soup })
    );
    let second = pick(
        &api,
        &token,
        json!({ "plat_id": id(&roast), "servings": 2 }),
    )
    .await;
    assert_eq!(
        second,
        json!({ "id": id(&second), "servings": 2, "plat": roast })
    );
    let third = pick(&api, &token, json!({ "recipe_id": id(&soup) })).await;
    assert_ne!(id(&third), id(&first));
    assert_eq!(
        entries(&api, &token).await,
        [first.clone(), second.clone(), third.clone()],
        "in the order they were planned"
    );

    // Replaced as a whole, in the place it has: without servings, as many
    // as the settings now say.
    set_list(&api, &token, json!({ "servings": 6, "meals": 7 })).await;
    let path = format!("{ENTRIES}/{}", id(&second));
    let replacing = json!({ "recipe_id": id(&chicken) });
    let (status, body) = api
        .call(Method::PUT, &path, Some(&token), Some(replacing.clone()))
        .await;
    assert_eq!((status, body), (StatusCode::NO_CONTENT, Value::Null));
    let replaced = json!({ "id": id(&second), "servings": 6, "recipe": chicken });
    assert_eq!(
        entries(&api, &token).await,
        [first.clone(), replaced.clone(), third.clone()]
    );

    // The same again writes nothing.
    let (status, _) = api
        .call(Method::PUT, &path, Some(&token), Some(replacing))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(events(&api, &user_id).await, 4, "three added, one replaced");

    // Taken off, once.
    let path = format!("{ENTRIES}/{}", id(&first));
    let (status, body) = api.call(Method::DELETE, &path, Some(&token), None).await;
    assert_eq!((status, body), (StatusCode::NO_CONTENT, Value::Null));
    assert_eq!(entries(&api, &token).await, [replaced, third]);
    let (status, body) = api.call(Method::DELETE, &path, Some(&token), None).await;
    assert_eq!(
        (status, body),
        (StatusCode::NOT_FOUND, refusal("list_entry_not_found"))
    );

    api.shutdown().await;
}

#[tokio::test]
async fn a_list_is_generated_as_the_settings_say() {
    let (api, outbox, _node, _dir) = start().await;
    let (token, _) = register(&api, &outbox, "alice@example.com").await;

    // Nothing to draw yet.
    let (status, body) = api.post(GENERATE, Some(&token), json!({})).await;
    assert_eq!(
        (status, body),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            refusal("nothing_to_generate")
        )
    );

    // Recipes alone are nothing to draw: a recipe is anything of a meal.
    let chicken = recipe(&api, &token, "Roast chicken").await;
    let gravy = recipe(&api, &token, "Gravy").await;
    let soup = recipe(&api, &token, "Soup").await;
    let (status, body) = api.post(GENERATE, Some(&token), json!({})).await;
    assert_eq!(
        (status, body),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            refusal("nothing_to_generate")
        )
    );

    let roast = plat(&api, &token, "Sunday roast", &[&chicken, &gravy]).await;
    let supper = plat(&api, &token, "Supper", &[&soup]).await;
    let leftovers = plat(&api, &token, "Leftovers", &[&chicken]).await;
    let plats = [id(&roast), id(&supper), id(&leftovers)];

    // By default: the plats, for four; as many as there are when there
    // are fewer than seven. No recipe alone, part of a plat or not.
    recipe(&api, &token, "Custard").await;
    let generated = generate(&api, &token).await;
    let mut meals: Vec<_> = generated.iter().map(meal).collect();
    meals.sort_unstable();
    let mut all: Vec<_> = plats.iter().map(|id| ("plat", *id)).collect();
    all.sort_unstable();
    assert_eq!(meals, all);
    for entry in &generated {
        assert_eq!(entry["servings"], 4);
        if meal(entry).1 == id(&roast) {
            assert_eq!(entry["plat"], roast, "the plat with its recipes");
        }
    }
    assert_eq!(entries(&api, &token).await, generated, "read back the same");

    // One meal, for two: in place of what the list held, and another plat
    // each time, for as long as there is one.
    set_list(&api, &token, json!({ "servings": 2, "meals": 1 })).await;
    let mut before = None;
    for _ in 0..6 {
        let generated = generate(&api, &token).await;
        assert_eq!(generated.len(), 1, "{generated:?}");
        assert_eq!(generated[0]["servings"], 2);
        let (kind, drawn) = meal(&generated[0]);
        assert_eq!(kind, "plat");
        assert!(plats.contains(&drawn));
        assert_ne!(before.as_deref(), Some(drawn), "not the one it held");
        before = Some(drawn.to_owned());
        assert_eq!(entries(&api, &token).await, generated);
    }

    // What was picked by hand goes with the rest, a recipe as well.
    pick(&api, &token, json!({ "recipe_id": id(&soup) })).await;
    set_list(&api, &token, json!({ "servings": 8, "meals": 5 })).await;
    let generated = generate(&api, &token).await;
    assert_eq!(generated.len(), 3, "{generated:?}");
    assert!(generated.iter().all(|entry| meal(entry).0 == "plat"));
    assert_eq!(generated[0]["servings"], 8);

    // For this once, as the body says: the settings stay as they were.
    let asked = json!({ "meals": 2, "servings": 3 });
    let (status, body) = api.post(GENERATE, Some(&token), asked).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let generated = body["entries"].as_array().unwrap();
    assert_eq!(generated.len(), 2, "{generated:?}");
    assert!(generated.iter().all(|entry| entry["servings"] == 3));
    let (_, settings) = api.get("/v1/settings", Some(&token)).await;
    assert_eq!(settings["list"], json!({ "servings": 8, "meals": 5 }));
    // One of the two: the other as the settings say.
    let (_, body) = api
        .post(GENERATE, Some(&token), json!({ "meals": 1 }))
        .await;
    let generated = body["entries"].as_array().unwrap();
    assert_eq!(generated.len(), 1, "{generated:?}");
    assert_eq!(generated[0]["servings"], 8);
    // Without a body at all, as the settings say.
    let (status, body) = api.call(Method::POST, GENERATE, Some(&token), None).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["entries"].as_array().unwrap().len(), 3, "{body}");
    assert_eq!(body["entries"][0]["servings"], 8);
    // What cannot be a number of meals or of people is refused, the list
    // as it was.
    let held = entries(&api, &token).await;
    for asked in [
        json!({ "meals": 0 }),
        json!({ "meals": 32 }),
        json!({ "servings": 0 }),
    ] {
        let (status, body) = api.post(GENERATE, Some(&token), asked.clone()).await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{asked}: {body}");
        assert_eq!(
            body["error"]["code"], "validation_failed",
            "{asked}: {body}"
        );
    }
    assert_eq!(entries(&api, &token).await, held);

    api.shutdown().await;
}

#[tokio::test]
async fn a_deleted_recipe_or_plat_leaves_the_list() {
    let (api, outbox, _node, _dir) = start().await;
    let (token, user_id) = register(&api, &outbox, "alice@example.com").await;
    let soup = recipe(&api, &token, "Soup").await;
    let chicken = recipe(&api, &token, "Roast chicken").await;
    let roast = plat(&api, &token, "Sunday roast", &[&chicken]).await;

    let first = pick(&api, &token, json!({ "recipe_id": id(&soup) })).await;
    let second = pick(&api, &token, json!({ "plat_id": id(&roast) })).await;
    let third = pick(&api, &token, json!({ "recipe_id": id(&chicken) })).await;
    pick(&api, &token, json!({ "recipe_id": id(&soup) })).await;

    // The recipe leaves the list, wherever it is on it; the rest stays.
    let path = format!("/v1/recipes/{}", id(&soup));
    let (status, _) = api.call(Method::DELETE, &path, Some(&token), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert!(
        entries(&api, &token)
            .await
            .iter()
            .all(|entry| entry["id"] != first["id"]),
        "never answered once deleted"
    );
    eventually("the deleted recipe to be off the list", || async {
        (events(&api, &user_id).await == 6).then_some(())
    })
    .await;
    assert_eq!(entries(&api, &token).await, [second.clone(), third.clone()]);

    // And so does the plat. The recipe it was made of stays.
    let path = format!("/v1/plats/{}", id(&roast));
    let (status, _) = api.call(Method::DELETE, &path, Some(&token), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    eventually("the deleted plat to be off the list", || async {
        (events(&api, &user_id).await == 7).then_some(())
    })
    .await;
    assert_eq!(entries(&api, &token).await, [third]);

    api.shutdown().await;
}

#[tokio::test]
async fn the_meals_are_read_from_the_tables_and_never_behind_their_streams() {
    let (api, outbox, _node, _dir) = start().await;
    let (token, _) = register(&api, &outbox, "alice@example.com").await;
    let soup = recipe(&api, &token, "Soup").await;
    let chicken = recipe(&api, &token, "Roast chicken").await;
    let roast = plat(&api, &token, "Sunday roast", &[&chicken]).await;
    pick(&api, &token, json!({ "recipe_id": id(&soup) })).await;
    pick(&api, &token, json!({ "plat_id": id(&roast) })).await;
    let titles = |entries: &[Value]| {
        let titles = [
            &entries[0]["recipe"]["title"],
            &entries[1]["plat"]["name"],
            &entries[1]["plat"]["recipes"][0]["title"],
        ];
        titles.map(|title| title.as_str().unwrap().to_owned())
    };

    // The rows written over, behind the api's back: the list answers what
    // they hold once their subscriptions are past every event, so it is
    // them it reads, not a stream for each meal.
    let db = &api.state.db;
    let over = "From the row";
    for table in [
        "UPDATE recipes SET title = ?1",
        "UPDATE plats SET name = ?1",
    ] {
        db.execute(table, (over,)).await.unwrap();
    }
    eventually("the list to be read from the rows", || async {
        (titles(&entries(&api, &token).await) == [over, over, over]).then_some(())
    })
    .await;

    // What a command changes is answered at once all the same: its row is
    // behind, and known to be.
    let path = format!("/v1/recipes/{}", id(&chicken));
    let rewritten = json!({ "title": "Roast duck", "servings": 4 });
    let (status, body) = api
        .call(Method::PUT, &path, Some(&token), Some(rewritten))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert_eq!(
        titles(&entries(&api, &token).await),
        [over, over, "Roast duck"]
    );
    let path = format!("/v1/plats/{}", id(&roast));
    let recomposed = json!({ "name": "Sunday duck", "recipe_ids": [id(&chicken)] });
    let (status, body) = api
        .call(Method::PUT, &path, Some(&token), Some(recomposed))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert_eq!(
        titles(&entries(&api, &token).await),
        [over, "Sunday duck", "Roast duck"]
    );
    // And so is the plat alone, and a list generated over them.
    let (_, plat) = api.get(&path, Some(&token)).await;
    assert_eq!(plat["recipes"][0]["title"], "Roast duck", "{plat}");

    api.shutdown().await;
}

#[tokio::test]
async fn a_list_is_its_user_s_alone_and_made_of_what_is_theirs() {
    let (api, outbox, _node, _dir) = start().await;
    let (alice, _) = register(&api, &outbox, "alice@example.com").await;
    let (bob, _) = register(&api, &outbox, "bob@example.com").await;
    let soup = recipe(&api, &alice, "Soup").await;
    let roast = plat(&api, &alice, "Sunday roast", &[&soup]).await;
    let waffles = recipe(&api, &bob, "Waffles").await;
    let hers = pick(&api, &alice, json!({ "recipe_id": id(&soup) })).await;
    let path = format!("{ENTRIES}/{}", id(&hers));

    // Bob reads his own list, and does nothing to hers.
    assert_eq!(entries(&api, &bob).await, [] as [Value; 0]);
    let his = json!({ "recipe_id": id(&waffles) });
    for (method, body) in [(Method::PUT, Some(his)), (Method::DELETE, None)] {
        let (status, body) = api.call(method, &path, Some(&bob), body).await;
        assert_eq!(
            (status, body),
            (StatusCode::NOT_FOUND, refusal("list_entry_not_found"))
        );
    }

    // A meal is a recipe or a plat of the user: one of the two, theirs.
    let not_found = |field: &str, code: &str, message: &str| {
        invalid(json!([{ "field": field, "code": code, "message": message }]))
    };
    let not_a_recipe = not_found(
        "recipe_id",
        "recipe_not_found",
        "This is not one of your recipes.",
    );
    let not_a_plat = not_found(
        "plat_id",
        "plat_not_found",
        "This is not one of your plats.",
    );
    for (body, refused) in [
        (json!({ "recipe_id": id(&soup) }), not_a_recipe.clone()),
        (json!({ "recipe_id": "x".repeat(65) }), not_a_recipe.clone()),
        // A plat is no recipe, and a recipe no plat.
        (json!({ "recipe_id": id(&roast) }), not_a_recipe),
        (json!({ "plat_id": id(&roast) }), not_a_plat.clone()),
        (json!({ "plat_id": id(&waffles) }), not_a_plat),
        (
            json!({ "servings": 2 }),
            not_found("recipe_id", "required", "This field is required."),
        ),
        (
            json!({ "recipe_id": id(&waffles), "plat_id": id(&roast) }),
            not_found(
                "plat_id",
                "exclusive",
                "A meal is a recipe or a plat, not both.",
            ),
        ),
        (
            json!({ "recipe_id": id(&waffles), "servings": 0 }),
            invalid(json!([{
                "field": "servings",
                "code": "range",
                "message": "This must be between 1 and 1000.",
                "params": { "min": 1, "max": 1000 },
            }])),
        ),
    ] {
        let (status, answer) = api.post(ENTRIES, Some(&bob), body.clone()).await;
        assert_eq!(
            (status, answer),
            (StatusCode::UNPROCESSABLE_ENTITY, refused),
            "{body}"
        );
    }
    assert_eq!(entries(&api, &bob).await, [] as [Value; 0]);
    assert_eq!(entries(&api, &alice).await, std::slice::from_ref(&hers));

    // Replacing is refused the same, and leaves the entry as it was.
    let theirs = json!({ "recipe_id": id(&waffles) });
    let (status, _) = api
        .call(Method::PUT, &path, Some(&alice), Some(theirs))
        .await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(entries(&api, &alice).await, [hers]);

    // A list holds 50 meals and no more.
    for _ in 0..50 {
        pick(&api, &bob, json!({ "recipe_id": id(&waffles) })).await;
    }
    let (status, body) = api
        .post(ENTRIES, Some(&bob), json!({ "recipe_id": id(&waffles) }))
        .await;
    assert_eq!(
        (status, body),
        (StatusCode::UNPROCESSABLE_ENTITY, refusal("list_full"))
    );

    // Nobody signed in reads or writes anything.
    let body = json!({ "recipe_id": id(&soup) });
    for (method, path, body) in [
        (Method::GET, LIST, None),
        (Method::POST, GENERATE, None),
        (Method::POST, ENTRIES, Some(body.clone())),
        (Method::PUT, path.as_str(), Some(body)),
        (Method::DELETE, path.as_str(), None),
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

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_command_refuses_what_another_node_wrote_a_moment_before() {
    const ROUNDS: usize = 12;
    let cluster = TestCluster::start(3).await;
    let outbox = Arc::new(Outbox::default());
    let mut apis = Vec::new();
    for (id, node) in cluster.nodes.iter().enumerate() {
        apis.push(Api::over(node, &format!("api-{id}"), outbox.clone(), 3600).await);
    }
    let (token, user_id) = register(&apis[0], &outbox, "alice@example.com").await;
    let soup = recipe(&apis[0], &token, "Soup").await;

    // An entry taken off on a node is gone to the command the next node is
    // handed at once, whether or not that node applied the write yet: a
    // command decides on what the cluster holds, not on its own file.
    for round in 0..ROUNDS {
        let (wrote, asked) = (&apis[round % 3], &apis[(round + 1) % 3]);
        let entry = pick(wrote, &token, json!({ "recipe_id": id(&soup) })).await;
        let path = format!("{ENTRIES}/{}", id(&entry));
        let (status, body) = wrote.call(Method::DELETE, &path, Some(&token), None).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
        let (status, body) = asked.call(Method::DELETE, &path, Some(&token), None).await;
        assert_eq!(
            (status, body),
            (StatusCode::NOT_FOUND, refusal("list_entry_not_found")),
            "round {round}"
        );
    }
    assert_eq!(events(&apis[0], &user_id).await, 2 * ROUNDS);

    for api in apis {
        api.shutdown().await;
    }
    cluster.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_list_filled_on_a_node_is_read_on_the_others() {
    let cluster = TestCluster::start(3).await;
    let outbox = Arc::new(Outbox::default());
    let mut apis = Vec::new();
    for (id, node) in cluster.nodes.iter().enumerate() {
        apis.push(Api::over(node, &format!("api-{id}"), outbox.clone(), 3600).await);
    }
    let (token, user_id) = register(&apis[0], &outbox, "alice@example.com").await;
    let soup = recipe(&apis[0], &token, "Soup").await;
    let stew = recipe(&apis[0], &token, "Stew").await;

    let supper = plat(&apis[0], &token, "Supper", &[&soup]).await;
    let dinner = plat(&apis[0], &token, "Dinner", &[&soup]).await;

    // Picked on a node, of a recipe written on another; generated on a
    // third, once its own list shows the plats.
    let picked = pick(&apis[1], &token, json!({ "recipe_id": id(&soup) })).await;
    for api in &apis {
        eventually("the entry to be read on the node", || async {
            (entries(api, &token).await == [picked.clone()]).then_some(())
        })
        .await;
    }
    eventually("both plats to be listed on the node", || async {
        let (_, list) = apis[2].get("/v1/plats", Some(&token)).await;
        (list["plats"].as_array()?.len() == 2).then_some(())
    })
    .await;
    let generated = generate(&apis[2], &token).await;
    let mut drawn: Vec<_> = generated.iter().map(meal).collect();
    drawn.sort_unstable();
    let mut plats = [("plat", id(&supper)), ("plat", id(&dinner))];
    plats.sort_unstable();
    assert_eq!(drawn, plats, "{generated:?}");
    for api in &apis {
        eventually("the generated list to be read on the node", || async {
            (entries(api, &token).await == generated).then_some(())
        })
        .await;
    }
    let stewed = pick(&apis[1], &token, json!({ "recipe_id": id(&stew) })).await;
    for api in &apis {
        eventually("the recipe picked to be read on the node", || async {
            (entries(api, &token).await.last() == Some(&stewed)).then_some(())
        })
        .await;
    }

    // A recipe deleted on a node leaves the list on all of them, once:
    // every node sees to it, and one of them writes it.
    let path = format!("/v1/recipes/{}", id(&stew));
    let (status, _) = apis[0]
        .call(Method::DELETE, &path, Some(&token), None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    for api in &apis {
        eventually("the deleted recipe to be off the list", || async {
            (entries(api, &token).await == generated).then_some(())
        })
        .await;
    }
    // A list shows no meal that was deleted, taken off or not yet: the
    // entry is off once its event is there, the fourth of the stream.
    eventually("the entry to be taken off", || async {
        (events(&apis[0], &user_id).await == 4).then_some(())
    })
    .await;
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert_eq!(events(&apis[0], &user_id).await, 4, "taken off once");

    for api in apis {
        api.shutdown().await;
    }
    cluster.shutdown().await;
}
