//! What a deleted account leaves behind, through the api's routes: its
//! recipes, its plats, its list, its groceries, its settings and its
//! tutorial are deleted with it, and its pictures let go of.

mod helpers;

use std::io::Cursor;

use axum::http::{Method, StatusCode};
use evento::AggregateExt;
use helpers::api::{Api, refusal, register, sign_in_root, start};
use helpers::{TestNode, eventually};
use imkitchen_aggregates::plat::{self, Plat, PlatEvent};
use imkitchen_aggregates::recipe::{self, Recipe, RecipeEvent};
use imkitchen_aggregates::tutorial::Tutorial;
use imkitchen_aggregates::{aisles, groceries, list, settings, tutorial};
use imkitchen_api::db::Db;
use serde_json::{Value, json};

/// A PNG of `width` × `height` in one colour.
fn png(width: u32, height: u32, rgb: [u8; 3]) -> Vec<u8> {
    let image = image::RgbImage::from_pixel(width, height, image::Rgb(rgb));
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

fn id(thing: &Value) -> String {
    thing["id"].as_str().unwrap().to_owned()
}

/// Writes a recipe of the user `token` signs in, shown with `picture`; its
/// id.
async fn write(api: &Api, token: &str, title: &str, picture: &[u8]) -> String {
    let recipe = json!({
        "title": title,
        "servings": 2,
        "ingredients": [{ "name": "flour", "quantity": 250, "unit": "g" }],
    });
    let (status, body) = api.post("/v1/recipes", Some(token), recipe).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let id = id(&body);
    let path = format!("/v1/recipes/{id}/image");
    let (status, body) = api.put_bytes(&path, Some(token), picture.to_vec()).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    id
}

/// How many rows of `table` this node's read model holds of `owner_id`.
async fn rows(node: &TestNode, table: &str, owner_id: &str) -> i64 {
    Db::from(node.store.clone())
        .fetch_scalar(
            &format!("SELECT COUNT(*) FROM {table} WHERE owner_id = ?1"),
            (owner_id,),
        )
        .await
        .unwrap()
}

/// Whether the stream of the recipe `id` ends with its deletion.
async fn recipe_deleted(api: &Api, id: &str) -> bool {
    let events = evento::read::<Recipe>(id)
        .decode(&api.state.executor)
        .await
        .unwrap();
    matches!(events.last(), Some(RecipeEvent::Deleted(_)))
}

/// Whether the stream of the plat `id` ends with its deletion.
async fn plat_deleted(api: &Api, id: &str) -> bool {
    let events = evento::read::<Plat>(id)
        .decode(&api.state.executor)
        .await
        .unwrap();
    matches!(events.last(), Some(PlatEvent::Deleted(_)))
}

/// Whether everything under the id of the user `user_id` was deleted.
async fn theirs_deleted(api: &Api, user_id: &str) -> bool {
    let executor = &api.state.executor;
    executor
        .has_event::<tutorial::Deleted>(user_id)
        .await
        .unwrap()
        && executor
            .has_event::<settings::Deleted>(user_id)
            .await
            .unwrap()
        && executor
            .has_event::<groceries::Deleted>(user_id)
            .await
            .unwrap()
        && executor
            .has_event::<aisles::Deleted>(user_id)
            .await
            .unwrap()
        && executor.has_event::<list::Deleted>(user_id).await.unwrap()
}

async fn delete_user(api: &Api, root: &str, user_id: &str) {
    let path = format!("/v1/admin/users/{user_id}");
    let (status, body) = api.call(Method::DELETE, &path, Some(root), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
}

#[tokio::test]
async fn deleting_a_user_deletes_what_they_own() {
    let (api, outbox, node, _dir) = start().await;
    let (alice, alice_id) = register(&api, &outbox, "alice@example.com").await;
    let (bob, bob_id) = register(&api, &outbox, "bob@example.com").await;
    let root = sign_in_root(&api).await;
    let shared = png(800, 600, [200, 120, 40]);
    let hers_alone = png(600, 800, [20, 20, 200]);

    // Something of everything a user keeps.
    let soup = write(&api, &alice, "Soup", &shared).await;
    let toast = write(&api, &alice, "Toast", &hers_alone).await;
    let his = write(&api, &bob, "Soups", &shared).await;
    assert_eq!(node.image_files().len(), 4, "two pictures, a file a size");
    let dinner = json!({ "name": "Dinner", "recipe_ids": [soup, toast] });
    let (status, dinner) = api.post("/v1/plats", Some(&alice), dinner).await;
    assert_eq!(status, StatusCode::CREATED, "{dinner}");
    let dinner = id(&dinner);
    for meal in [json!({ "recipe_id": soup }), json!({ "plat_id": dinner })] {
        let (status, body) = api.post("/v1/list/entries", Some(&alice), meal).await;
        assert_eq!(status, StatusCode::CREATED, "{body}");
    }
    let (_, to_buy) = api.get("/v1/groceries", Some(&alice)).await;
    let check = format!("/v1/groceries/items/{}/check", id(&to_buy["items"][0]));
    let (status, body) = api.call(Method::PUT, &check, Some(&alice), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let language = json!({ "language": "fr" });
    let (status, body) = api
        .call(
            Method::PUT,
            "/v1/settings/language",
            Some(&alice),
            Some(language),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    eventually("her recipes and her plat to be listed", || async {
        let listed = rows(&node, "recipes", &alice_id).await == 2
            && rows(&node, "plats", &alice_id).await == 1;
        listed.then_some(())
    })
    .await;

    delete_user(&api, &root, &alice_id).await;
    let (status, body) = api.get("/v1/recipes", Some(&alice)).await;
    assert_eq!(
        (status, body),
        (StatusCode::UNAUTHORIZED, refusal("signed_out"))
    );

    // Every recipe and the plat, as when she deletes them herself, and
    // what is under her id.
    eventually("what she kept to be deleted", || async {
        let deleted = recipe_deleted(&api, &soup).await
            && recipe_deleted(&api, &toast).await
            && plat_deleted(&api, &dinner).await
            && theirs_deleted(&api, &alice_id).await;
        deleted.then_some(())
    })
    .await;
    eventually("her rows to be gone", || async {
        let gone = rows(&node, "recipes", &alice_id).await == 0
            && rows(&node, "plats", &alice_id).await == 0;
        gone.then_some(())
    })
    .await;

    // The picture she alone showed goes; the one Bob also shows stays.
    eventually("the files of her own picture to be deleted", || async {
        (node.image_files().len() == 2).then_some(())
    })
    .await;
    let (status, recipe) = api.get(&format!("/v1/recipes/{his}"), Some(&bob)).await;
    assert_eq!(status, StatusCode::OK, "{recipe}");
    let small = recipe["image"]["small"]["url"].as_str().unwrap();
    assert_eq!(api.get_bytes(small).await.0, StatusCode::OK);
    assert_eq!(rows(&node, "recipes", &bob_id).await, 1);

    api.shutdown().await;
}

#[tokio::test]
async fn nothing_is_kept_for_a_user_who_is_gone() {
    let (api, outbox, node, _dir) = start().await;
    let (_, alice_id) = register(&api, &outbox, "alice@example.com").await;
    let (bob, _) = register(&api, &outbox, "bob@example.com").await;
    let root = sign_in_root(&api).await;

    // She kept nothing: what is under her id is closed all the same.
    delete_user(&api, &root, &alice_id).await;
    eventually("what is under her id to be deleted", || async {
        theirs_deleted(&api, &alice_id).await.then_some(())
    })
    .await;

    // A recipe and a plat of hers written after the fact, as a command
    // that was on its way would: they are deleted as they come by.
    let late = evento::create()
        .event(&recipe::Created {
            owner_id: alice_id.clone(),
            title: "Late".to_owned(),
            servings: 2,
            ..Default::default()
        })
        .commit(&node.executor)
        .await
        .unwrap();
    let late_plat = evento::create()
        .event(&plat::Created {
            owner_id: alice_id.clone(),
            name: "Late".to_owned(),
            recipe_ids: vec![late.clone()],
        })
        .commit(&node.executor)
        .await
        .unwrap();
    eventually("what was written late to be deleted", || async {
        let deleted = recipe_deleted(&api, &late).await && plat_deleted(&api, &late_plat).await;
        deleted.then_some(())
    })
    .await;
    eventually("the rows of what was written late to be gone", || async {
        let gone = rows(&node, "recipes", &alice_id).await == 0
            && rows(&node, "plats", &alice_id).await == 0;
        gone.then_some(())
    })
    .await;

    // Neither her settings going nor the late recipe is a step of her
    // tutorial: once the tutorials are as far as a later command of Bob,
    // hers holds its deletion and nothing else.
    let recipe = json!({ "title": "Soup", "servings": 2 });
    let (status, body) = api.post("/v1/recipes", Some(&bob), recipe).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    eventually("the step of Bob to be noted", || async {
        let (_, tutorial) = api.get("/v1/tutorial", Some(&bob)).await;
        (tutorial["steps"][0]["completed"] == true).then_some(())
    })
    .await;
    let noted = evento::read::<Tutorial>(&alice_id)
        .execute(&api.state.executor)
        .await
        .unwrap();
    assert_eq!(noted.len(), 1, "her tutorial holds its deletion alone");

    api.shutdown().await;
}
