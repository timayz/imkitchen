//! The pictures of the recipes and of their steps, through the api's
//! routes: uploaded by the owner of a recipe or imported with it, stored
//! once however many recipes show them, kept as long as one does, and
//! served by every node, from its disk or from the bucket the nodes share.

mod helpers;

use std::io::Cursor;
use std::sync::Arc;

use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::http::{Method, StatusCode};
use futures_util::TryStreamExt;
use helpers::api::{Api, Outbox, refusal, register, start};
use helpers::{Authority, TestCluster, TestNode, eventually};
use imkitchen_aggregates::image::Image;
use imkitchen_api::config::{BucketConfig, ImagesConfig, Secret};
use imkitchen_api::db::Db;
use imkitchen_api::images::{self, Peers, attach, release};
use object_store::ObjectStore;
use object_store::memory::InMemory;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

const PAGE: &str = "https://recipes.example.com/toast";
const PICTURE: &str = "https://cdn.example.com/img/toast.png";

/// A PNG of `width` × `height` in one colour, as a camera or a site gives
/// a picture.
fn png(width: u32, height: u32, rgb: [u8; 3]) -> Vec<u8> {
    let image = image::RgbImage::from_pixel(width, height, image::Rgb(rgb));
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

/// A page that describes a recipe and says where its picture is.
fn page(image: &str) -> String {
    let recipe = json!({
        "@context": "https://schema.org",
        "@type": "Recipe",
        "name": "Toast",
        "image": image,
        "recipeIngredient": ["2 slices of bread"],
        "recipeInstructions": "Toast the bread.",
    });
    format!(r#"<html><head><script type="application/ld+json">{recipe}</script></head></html>"#)
}

async fn write(api: &Api, token: &str, title: &str) -> String {
    let recipe = json!({ "title": title, "servings": 2 });
    let (status, body) = api.post("/v1/recipes", Some(token), recipe).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["id"].as_str().unwrap().to_owned()
}

async fn import(api: &Api, token: &str, url: &str) -> Value {
    let (status, body) = api
        .post("/v1/recipes/import", Some(token), json!({ "url": url }))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body
}

async fn upload(api: &Api, token: &str, id: &str, bytes: Vec<u8>) {
    let path = format!("/v1/recipes/{id}/image");
    let (status, body) = api.put_bytes(&path, Some(token), bytes).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
}

async fn delete(api: &Api, token: &str, path: &str) {
    let (status, body) = api.call(Method::DELETE, path, Some(token), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
}

/// What the recipe `id` answers under `image`.
async fn image_of(api: &Api, token: &str, id: &str) -> Value {
    let (status, recipe) = api.get(&format!("/v1/recipes/{id}"), Some(token)).await;
    assert_eq!(status, StatusCode::OK, "{recipe}");
    recipe["image"].clone()
}

/// The picture at `url` as the api serves it, checked to be what its recipe
/// says of it: a WebP of `size`, which a cache may keep for good.
async fn served(api: &Api, file: &Value) {
    let url = file["url"].as_str().unwrap();
    let (status, headers, bytes) = api.get_bytes(url).await;
    assert_eq!(status, StatusCode::OK, "{url}");
    assert_eq!(headers[CONTENT_TYPE], "image/webp");
    assert_eq!(
        headers[CACHE_CONTROL],
        "public, max-age=31536000, immutable"
    );
    let picture = image::load_from_memory(&bytes).unwrap();
    assert_eq!(
        json!({ "url": url, "width": picture.width(), "height": picture.height() }),
        *file
    );
}

/// Waits until nothing answers at `url` any more, and checks no cache keeps
/// that.
async fn gone(api: &Api, url: &str) {
    eventually(&format!("{url} to be gone"), || async {
        let (status, headers, _) = api.get_bytes(url).await;
        (status == StatusCode::NOT_FOUND).then(|| assert_eq!(headers[CACHE_CONTROL], "no-store"))
    })
    .await;
}

/// How many events the stream of the picture `bytes` are holds on `node`,
/// once it holds `count`.
async fn image_events(node: &TestNode, bytes: &[u8], count: usize) {
    let digest: String = Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    eventually(&format!("the picture to have {count} events"), || async {
        let events = evento::read::<Image>(&digest).execute(&node.store).await;
        (events.unwrap().len() == count).then_some(())
    })
    .await;
}

/// Waits for the node to be through with the events of its pictures: it
/// knows a picture before it looks for the files it lacks, and would take
/// again one this test deletes meanwhile.
async fn settled(node: &TestNode) {
    eventually("the node to be through with its pictures", || async {
        let db = Db::from(node.store.clone());
        let mut following = imkitchen_api::images::subscription(db, node.images.clone());
        let lag = following.lag(&node.executor.local_reads()).await.unwrap();
        lag.pending_since.is_none().then_some(())
    })
    .await;
}

#[tokio::test]
async fn the_owner_of_a_recipe_gives_it_a_picture_and_takes_it_off() {
    let (api, outbox, node, _dir) = start().await;
    let (token, _) = register(&api, &outbox, "alice@example.com").await;
    let id = write(&api, &token, "Toast").await;
    assert_eq!(image_of(&api, &token, &id).await, Value::Null);

    upload(&api, &token, &id, png(3000, 2000, [200, 120, 40])).await;

    // Kept in two sizes, neither as heavy as what was sent.
    let image = image_of(&api, &token, &id).await;
    let name = image["small"]["url"]
        .as_str()
        .unwrap()
        .strip_prefix("/v1/images/400/")
        .unwrap()
        .to_owned();
    assert_eq!(
        image,
        json!({
            "small": { "url": format!("/v1/images/400/{name}"), "width": 400, "height": 267 },
            "large": { "url": format!("/v1/images/1200/{name}"), "width": 1200, "height": 800 },
        })
    );
    served(&api, &image["small"]).await;
    served(&api, &image["large"]).await;
    assert_eq!(
        node.image_files(),
        [format!("1200/{name}"), format!("400/{name}")]
    );
    // The list shows it too, a moment later.
    eventually("the list to show the picture", || async {
        let (_, list) = api.get("/v1/recipes", Some(&token)).await;
        (list["recipes"][0]["image"] == image).then_some(())
    })
    .await;

    // Rewriting the recipe leaves its picture where it is.
    let rewritten = json!({ "title": "Toasts", "servings": 4 });
    let path = format!("/v1/recipes/{id}");
    let (status, _) = api
        .call(Method::PUT, &path, Some(&token), Some(rewritten))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(image_of(&api, &token, &id).await, image);

    // Another picture is another address, and the first one goes.
    upload(&api, &token, &id, png(300, 600, [20, 20, 200])).await;
    let other = image_of(&api, &token, &id).await;
    assert_ne!(other["small"]["url"], image["small"]["url"]);
    assert_eq!(
        (&other["small"]["width"], &other["small"]["height"]),
        (&json!(200), &json!(400))
    );
    assert_eq!(
        (&other["large"]["width"], &other["large"]["height"]),
        (&json!(300), &json!(600))
    );
    served(&api, &other["large"]).await;
    gone(&api, image["small"]["url"].as_str().unwrap()).await;
    gone(&api, image["large"]["url"].as_str().unwrap()).await;

    // Taken off, as often as asked.
    delete(&api, &token, &format!("{path}/image")).await;
    delete(&api, &token, &format!("{path}/image")).await;
    assert_eq!(image_of(&api, &token, &id).await, Value::Null);
    gone(&api, other["large"]["url"].as_str().unwrap()).await;
    eventually("the list to show no picture", || async {
        let (_, list) = api.get("/v1/recipes", Some(&token)).await;
        list["recipes"][0].get("image").is_none().then_some(())
    })
    .await;
    eventually("the files to be deleted", || async {
        node.image_files().is_empty().then_some(())
    })
    .await;

    api.shutdown().await;
}

/// What the steps of the recipe `id` answer: each its text, what its
/// picture is kept by and the picture itself.
async fn steps_of(api: &Api, token: &str, id: &str) -> Vec<(String, Value, Value)> {
    let (status, recipe) = api.get(&format!("/v1/recipes/{id}"), Some(token)).await;
    assert_eq!(status, StatusCode::OK, "{recipe}");
    let steps = recipe["instructions"].as_array().unwrap().iter();
    steps
        .map(|step| {
            let text = step["text"].as_str().unwrap().to_owned();
            (text, step["image_id"].clone(), step["image"].clone())
        })
        .collect()
}

#[tokio::test]
async fn the_owner_of_a_recipe_gives_a_step_a_picture_that_follows_the_step() {
    let (api, outbox, node, _dir) = start().await;
    let (alice, _) = register(&api, &outbox, "alice@example.com").await;
    let (bob, _) = register(&api, &outbox, "bob@example.com").await;
    let recipe = json!({
        "title": "Toast",
        "servings": 2,
        // Nothing is kept by a name the recipe does not know.
        "instructions": [{ "text": "Slice.", "image_id": "nothing" }, { "text": "Toast." }],
    });
    let (status, written) = api.post("/v1/recipes", Some(&alice), recipe).await;
    assert_eq!(status, StatusCode::CREATED, "{written}");
    assert_eq!(
        written["instructions"],
        json!([{ "text": "Slice." }, { "text": "Toast." }])
    );
    let id = written["id"].as_str().unwrap().to_owned();
    let path = format!("/v1/recipes/{id}");
    let picture = png(1500, 1000, [200, 120, 40]);

    // Only a step the recipe has, of one's own recipe, takes a picture.
    let no_step = (StatusCode::NOT_FOUND, refusal("instruction_not_found"));
    for place in ["2", "-1", "first"] {
        let at = format!("{path}/instructions/{place}/image");
        assert_eq!(
            api.put_bytes(&at, Some(&alice), picture.clone()).await,
            no_step,
            "{place}"
        );
        assert_eq!(
            api.call(Method::DELETE, &at, Some(&alice), None).await,
            no_step,
            "{place}"
        );
    }
    let second = format!("{path}/instructions/1/image");
    let not_found = (StatusCode::NOT_FOUND, refusal("recipe_not_found"));
    assert_eq!(
        api.put_bytes(&second, Some(&bob), picture.clone()).await,
        not_found
    );
    for at in [&second, &format!("{path}/instructions/first/image")] {
        assert_eq!(
            api.call(Method::DELETE, at, Some(&bob), None).await,
            not_found
        );
    }
    assert_eq!(
        api.put_bytes(&second, Some(&alice), b"not a picture".to_vec())
            .await,
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            refusal("unsupported_image")
        )
    );
    assert!(node.image_files().is_empty(), "nothing was kept");

    // The second step shows it, in the two sizes the recipe's is kept in.
    let (status, body) = api.put_bytes(&second, Some(&alice), picture.clone()).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let steps = steps_of(&api, &alice, &id).await;
    assert_eq!(steps[0], ("Slice.".to_owned(), Value::Null, Value::Null));
    let (_, kept_by, image) = steps[1].clone();
    assert!(kept_by.is_string(), "{kept_by}");
    assert_eq!(
        (&image["small"]["width"], &image["large"]["width"]),
        (&json!(400), &json!(1200))
    );
    served(&api, &image["small"]).await;
    served(&api, &image["large"]).await;
    assert_eq!(node.image_files().len(), 2);
    // The recipe itself shows none.
    assert_eq!(image_of(&api, &alice, &id).await, Value::Null);

    // Rewritten, the step that names the picture keeps it wherever it
    // stands; a second step that names it too has none.
    let rewrite = |instructions: Value| {
        let recipe = json!({ "title": "Toast", "servings": 2, "instructions": instructions });
        api.call(Method::PUT, &path, Some(&alice), Some(recipe))
    };
    let (status, body) = rewrite(json!([
        { "text": "Toast well.", "image_id": kept_by },
        { "text": "Slice." },
        { "text": "Eat.", "image_id": kept_by },
    ]))
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    assert_eq!(
        steps_of(&api, &alice, &id).await,
        [
            ("Toast well.".to_owned(), kept_by.clone(), image.clone()),
            ("Slice.".to_owned(), Value::Null, Value::Null),
            ("Eat.".to_owned(), Value::Null, Value::Null),
        ]
    );
    image_events(&node, &picture, 1).await;

    // The same picture on another step is used once more, stored once;
    // another picture takes the place of a step's.
    let third = format!("{path}/instructions/2/image");
    let (status, _) = api.put_bytes(&third, Some(&alice), picture.clone()).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let steps = steps_of(&api, &alice, &id).await;
    assert_eq!(steps[2].2, image);
    assert_ne!(steps[2].1, kept_by);
    assert_eq!(node.image_files().len(), 2);
    let other = png(300, 600, [20, 20, 200]);
    let (status, _) = api.put_bytes(&third, Some(&alice), other.clone()).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let third_image = steps_of(&api, &alice, &id).await[2].2.clone();
    assert_eq!(third_image["large"]["height"], 600);
    // Used twice, released once.
    image_events(&node, &picture, 3).await;

    // A step rewritten without naming its picture has none, and the
    // picture goes with its last use.
    let third_kept_by = steps_of(&api, &alice, &id).await[2].1.clone();
    let (status, _) = rewrite(json!([
        { "text": "Toast well." },
        { "text": "Eat.", "image_id": third_kept_by },
    ]))
    .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        steps_of(&api, &alice, &id).await,
        [
            ("Toast well.".to_owned(), Value::Null, Value::Null),
            ("Eat.".to_owned(), third_kept_by, third_image.clone()),
        ]
    );
    gone(&api, image["large"]["url"].as_str().unwrap()).await;
    served(&api, &third_image["small"]).await;

    // Taken off, as often as asked.
    let second = format!("{path}/instructions/1/image");
    delete(&api, &alice, &second).await;
    delete(&api, &alice, &second).await;
    assert_eq!(steps_of(&api, &alice, &id).await[1].2, Value::Null);
    gone(&api, third_image["small"]["url"].as_str().unwrap()).await;

    // A recipe that is deleted lets go of the pictures of its steps.
    let first = format!("{path}/instructions/0/image");
    let (status, _) = api.put_bytes(&first, Some(&alice), other).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(node.image_files().len(), 2);
    delete(&api, &alice, &path).await;
    eventually("the files to be deleted", || async {
        node.image_files().is_empty().then_some(())
    })
    .await;

    api.shutdown().await;
}

const ARTICLE: &str = "https://www.tatiemaryse.com/dombres-au-poulet/";
/// A blog that shows a picture before the text of each of its six steps.
const ARTICLE_PAGE: &str = include_str!("fixtures/tatiemaryse-dombres.html");

#[tokio::test]
async fn the_pictures_a_page_shows_with_its_steps_are_imported_with_them() {
    let (api, outbox, node, _dir) = start().await;
    let (token, _) = register(&api, &outbox, "alice@example.com").await;
    node.web.put(ARTICLE, ARTICLE_PAGE);
    let uploads = "https://www.tatiemaryse.com/wp-content/uploads/2020/10";
    // The first picture is there whole, and cut to a size as the page
    // shows it; the second only as the page shows it; what answers for the
    // third whole is no picture. Nothing answers for the others.
    let whole = png(1024, 700, [200, 120, 40]);
    let cut = png(300, 205, [200, 120, 40]);
    let first = "403682DC-207F-4696-A211-DC33B6294362";
    let second = "49373002-7527-46FE-8A0A-63146BD9C268";
    let third = "A7F34E25-4C8A-446D-98D9-F1F0E51A60DD";
    node.web
        .put_image(&format!("{uploads}/{first}.jpeg"), &whole);
    node.web
        .put_image(&format!("{uploads}/{first}-300x205.jpeg"), &cut);
    node.web
        .put_image(&format!("{uploads}/{second}-300x205.jpeg"), &cut);
    node.web
        .put_image(&format!("{uploads}/{third}.jpeg"), b"<html>Gone</html>");
    node.web
        .put_image(&format!("{uploads}/{third}-300x205.jpeg"), &cut);

    let imported = import(&api, &token, ARTICLE).await;
    let steps = imported["instructions"].as_array().unwrap();
    assert_eq!(steps.len(), 12);
    let widths: Vec<Option<u64>> = steps
        .iter()
        .map(|step| step["image"]["large"]["width"].as_u64())
        .collect();
    // The first line of each block of the page has the picture of the
    // block: whole when it is there, as the page shows it otherwise.
    let mut expected = vec![None; 12];
    expected[0] = Some(1024);
    expected[3] = Some(300);
    expected[6] = Some(300);
    assert_eq!(widths, expected);
    served(&api, &steps[0]["image"]["large"]).await;
    served(&api, &steps[3]["image"]["small"]).await;
    // Two pictures, the second one used by two steps under two names.
    assert_eq!(node.image_files().len(), 4);
    assert_eq!(steps[3]["image"], steps[6]["image"]);
    assert_ne!(steps[3]["image_id"], steps[6]["image_id"]);
    image_events(&node, &cut, 2).await;
    assert_eq!(imported["updated_at"], imported["created_at"]);
    // The pictures that were not had are named with their steps, as the
    // page writes them: the client that has the page may fetch them.
    let left: Vec<(u64, &str)> = imported["pictures_left"]
        .as_array()
        .unwrap()
        .iter()
        .map(|left| {
            let place = left["instruction"].as_u64().unwrap();
            (place, left["url"].as_str().unwrap())
        })
        .collect();
    assert_eq!(left.len(), 3, "{left:?}");
    assert!(left.iter().all(|(place, url)| {
        widths[*place as usize].is_none() && url.starts_with(uploads) && url.ends_with(".jpeg")
    }));

    // Deleted, the recipe lets go of them all.
    let id = imported["id"].as_str().unwrap();
    delete(&api, &token, &format!("/v1/recipes/{id}")).await;
    eventually("the files to be deleted", || async {
        node.image_files().is_empty().then_some(())
    })
    .await;

    api.shutdown().await;
}

#[tokio::test]
async fn what_is_not_a_picture_of_ones_own_recipe_is_refused() {
    let (api, outbox, node, _dir) = start().await;
    let (alice, _) = register(&api, &outbox, "alice@example.com").await;
    let (bob, _) = register(&api, &outbox, "bob@example.com").await;
    let id = write(&api, &alice, "Toast").await;
    let path = format!("/v1/recipes/{id}/image");
    let unprocessable = |code| (StatusCode::UNPROCESSABLE_ENTITY, refusal(code));

    for not_a_picture in [
        Vec::new(),
        b"not a picture".to_vec(),
        br#"<svg xmlns="http://www.w3.org/2000/svg"/>"#.to_vec(),
    ] {
        assert_eq!(
            api.put_bytes(&path, Some(&alice), not_a_picture).await,
            unprocessable("unsupported_image")
        );
    }
    // A header that claims more pixels than a picture may have.
    let mut huge = png(1, 1, [0; 3]);
    huge[16..20].copy_from_slice(&6000u32.to_be_bytes());
    huge[20..24].copy_from_slice(&6000u32.to_be_bytes());
    assert_eq!(
        api.put_bytes(&path, Some(&alice), huge).await,
        unprocessable("image_too_many_pixels")
    );
    assert_eq!(
        api.put_bytes(&path, Some(&alice), vec![0; 8 * 1024 * 1024 + 1])
            .await,
        unprocessable("image_too_large")
    );

    // Someone else's recipe is one that does not exist, whatever is sent.
    let picture = png(40, 40, [1, 2, 3]);
    let not_found = (StatusCode::NOT_FOUND, refusal("recipe_not_found"));
    assert_eq!(
        api.put_bytes(&path, Some(&bob), picture.clone()).await,
        not_found
    );
    assert_eq!(
        api.put_bytes(&path, Some(&bob), b"x".to_vec()).await,
        not_found
    );
    assert_eq!(
        api.call(Method::DELETE, &path, Some(&bob), None).await,
        not_found
    );
    let (status, _) = api.put_bytes(&path, None, picture).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    assert_eq!(image_of(&api, &alice, &id).await, Value::Null);
    assert!(node.image_files().is_empty(), "nothing was kept");

    // An address that names no picture is not found, and not for long.
    for path in [
        "/v1/images/400/01JDQ0B6V5K1X5C3E8W4T9Z2YH.webp",
        "/v1/images/800/01JDQ0B6V5K1X5C3E8W4T9Z2YH.webp",
        "/v1/images/400/01JDQ0B6V5K1X5C3E8W4T9Z2YH.png",
        "/v1/images/400/..%2F..%2Fimkitchen.db",
    ] {
        let (status, headers, body) = api.get_bytes(path).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
        assert_eq!(headers[CACHE_CONTROL], "no-store", "{path}");
        let body: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(body, refusal("not_found"), "{path}");
    }

    api.shutdown().await;
}

#[tokio::test]
async fn two_users_who_import_the_same_recipe_share_one_picture() {
    let (api, outbox, node, _dir) = start().await;
    let (alice, _) = register(&api, &outbox, "alice@example.com").await;
    let (bob, _) = register(&api, &outbox, "bob@example.com").await;
    let picture = png(1600, 1200, [180, 140, 90]);
    node.web.put(PAGE, &page(PICTURE));
    node.web.put_image(PICTURE, &picture);

    let hers = import(&api, &alice, PAGE).await;
    let his = import(&api, &bob, PAGE).await;

    // Two recipes, one picture: the same files, stored once.
    assert_ne!(hers["id"], his["id"]);
    assert_eq!(hers["image"]["large"]["width"], 1200);
    assert_eq!(hers["image"], his["image"]);
    assert_eq!(hers["updated_at"], hers["created_at"]);
    assert_eq!(node.image_files().len(), 2, "one file a size");
    served(&api, &hers["image"]["small"]).await;
    image_events(&node, &picture, 2).await;

    // The same picture uploaded is that one again.
    let own = write(&api, &alice, "My toast").await;
    upload(&api, &alice, &own, picture.clone()).await;
    assert_eq!(image_of(&api, &alice, &own).await, hers["image"]);
    assert_eq!(node.image_files().len(), 2);
    image_events(&node, &picture, 3).await;

    // Deleting one of the recipes keeps the picture for the others...
    delete(
        &api,
        &alice,
        &format!("/v1/recipes/{}", hers["id"].as_str().unwrap()),
    )
    .await;
    image_events(&node, &picture, 4).await;
    delete(&api, &alice, &format!("/v1/recipes/{own}/image")).await;
    image_events(&node, &picture, 5).await;
    let id = his["id"].as_str().unwrap();
    assert_eq!(image_of(&api, &bob, id).await, his["image"]);
    served(&api, &his["image"]["small"]).await;
    served(&api, &his["image"]["large"]).await;
    assert_eq!(node.image_files().len(), 2);

    // ...and the last one takes it along.
    delete(&api, &bob, &format!("/v1/recipes/{id}")).await;
    gone(&api, his["image"]["large"]["url"].as_str().unwrap()).await;
    eventually("the files to be deleted", || async {
        node.image_files().is_empty().then_some(())
    })
    .await;

    // Imported again, it is stored again, under another name.
    let again = import(&api, &bob, PAGE).await;
    assert_ne!(again["image"]["small"]["url"], his["image"]["small"]["url"]);
    served(&api, &again["image"]["small"]).await;

    api.shutdown().await;
}

/// The files of a picture are on a node before the event that names them,
/// and a node may only get to that event once the picture was let go of.
#[tokio::test]
async fn a_node_that_was_behind_deletes_the_files_nobody_uses_any_more() {
    let (node, _dir) = TestNode::alone().await;
    let picture = png(600, 400, [1, 2, 3]);

    // Stored, released and stored again, with nothing following yet.
    let bytes = bytes::Bytes::from(picture.clone());
    let first = attach(&node.executor, &node.images, bytes.clone()).await;
    let first = first.unwrap();
    release(&node.executor, &first.image_id, &first.use_id)
        .await
        .unwrap();
    let again = attach(&node.executor, &node.images, bytes).await.unwrap();
    assert_ne!(again.file_id, first.file_id);
    assert_eq!(node.image_files().len(), 4);

    let api = Api::over(&node, "api-0", Arc::new(Outbox::default()), 3600).await;
    let kept = [
        format!("1200/{}.webp", again.file_id),
        format!("400/{}.webp", again.file_id),
    ];
    // The handler deletes the files it was let go of before it records the
    // ones the picture has now: both are waited for.
    eventually(
        "the files let go of to be deleted and the picture to be known",
        || async { (node.image_files() == kept && node.images_known().await == 1).then_some(()) },
    )
    .await;

    api.shutdown().await;
}

#[tokio::test]
async fn a_recipe_is_imported_without_the_picture_that_cannot_be_had() {
    let (api, outbox, node, _dir) = start().await;
    let (token, _) = register(&api, &outbox, "alice@example.com").await;

    // Nothing answers where the page says its picture is.
    node.web.put(PAGE, &page(PICTURE));
    let imported = import(&api, &token, PAGE).await;
    assert_eq!(imported["title"], "Toast");
    assert_eq!(imported.get("image"), None);
    // It is named, for a client that can fetch it; the picture of the
    // recipe is that of no step.
    assert_eq!(imported["pictures_left"], json!([{ "url": PICTURE }]));

    // What answers is not a picture.
    node.web.put_image(PICTURE, b"<html>Not found</html>");
    assert_eq!(import(&api, &token, PAGE).await.get("image"), None);

    // The page writes the address from where it is.
    node.web.put(PAGE, &page("/img/toast.png"));
    node.web.put_image(
        "https://recipes.example.com/img/toast.png",
        &png(8, 8, [9, 9, 9]),
    );
    let imported = import(&api, &token, PAGE).await;
    assert_eq!(imported["image"]["small"]["width"], 8);
    assert_eq!(imported.get("pictures_left"), None);
    served(&api, &imported["image"]["small"]).await;

    api.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_picture_given_to_one_node_is_served_by_every_node() {
    let cluster = TestCluster::start(3).await;
    let outbox = Arc::new(Outbox::default());
    let mut apis = Vec::new();
    for (id, node) in cluster.nodes.iter().enumerate() {
        apis.push(Api::over(node, &format!("api-{id}"), outbox.clone(), 3600).await);
    }
    let (alice, _) = register(&apis[0], &outbox, "alice@example.com").await;
    let (bob, _) = register(&apis[0], &outbox, "bob@example.com").await;
    let picture = png(1600, 1200, [30, 160, 90]);

    let id = write(&apis[0], &alice, "Toast").await;
    upload(&apis[0], &alice, &id, picture.clone()).await;
    let image = image_of(&apis[0], &alice, &id).await;
    let (small, large) = (&image["small"], &image["large"]);

    // On a majority of the nodes before the recipe showed it, and on every
    // node a moment later: whichever is asked serves it.
    let holding = |count: usize| {
        let nodes = cluster.nodes.iter();
        nodes
            .filter(|node| node.image_files().len() == count)
            .count()
    };
    assert!(holding(2) >= 2, "a majority holds both files");
    eventually("every node to hold the picture", || async {
        (holding(2) == 3).then_some(())
    })
    .await;
    for (api, node) in apis.iter().zip(&cluster.nodes) {
        assert_eq!(image_of(api, &alice, &id).await, image);
        served(api, small).await;
        served(api, large).await;
        eventually("the node to know the picture", || async {
            (node.images_known().await == 1).then_some(())
        })
        .await;
        settled(node).await;
    }

    // A node that lost a file takes it from another when it is asked.
    let last = &cluster.nodes[2];
    for file in last.image_files() {
        std::fs::remove_file(last.images_dir.join(file)).unwrap();
    }
    served(&apis[2], large).await;
    assert_eq!(last.image_files().len(), 1, "only what was asked for");
    served(&apis[2], small).await;

    // The same picture given to another node is the one already stored.
    cluster.nodes[1].web.put(PAGE, &page(PICTURE));
    cluster.nodes[1].web.put_image(PICTURE, &picture);
    let imported = import(&apis[1], &bob, PAGE).await;
    assert_eq!(imported["image"], image);
    assert_eq!(holding(2), 3, "nothing more is stored");

    // One of the two recipes deleted, on any node: the picture stays for
    // the other, on every node.
    delete(&apis[2], &alice, &format!("/v1/recipes/{id}")).await;
    for node in &cluster.nodes {
        image_events(node, &picture, 3).await;
    }
    for api in &apis {
        served(api, small).await;
        served(api, large).await;
    }
    assert_eq!(holding(2), 3);

    // The last one deleted: gone from every node.
    let path = format!("/v1/recipes/{}", imported["id"].as_str().unwrap());
    delete(&apis[0], &bob, &path).await;
    for api in &apis {
        gone(api, large["url"].as_str().unwrap()).await;
    }
    eventually("every node to delete the files", || async {
        (holding(0) == 3).then_some(())
    })
    .await;

    for api in apis {
        api.shutdown().await;
    }
    cluster.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_nodes_copy_pictures_to_each_other_over_their_certificates() {
    let authority = Authority::new();
    let cluster = TestCluster::start_over_tls(3, &authority).await;
    let outbox = Arc::new(Outbox::default());
    let mut apis = Vec::new();
    for (id, node) in cluster.nodes.iter().enumerate() {
        apis.push(Api::over(node, &format!("api-{id}"), outbox.clone(), 3600).await);
    }
    let (token, _) = register(&apis[0], &outbox, "alice@example.com").await;

    let id = write(&apis[0], &token, "Toast").await;
    upload(&apis[0], &token, &id, png(600, 400, [90, 30, 160])).await;
    let image = image_of(&apis[0], &token, &id).await;
    eventually("every node to hold the picture", || async {
        let mut nodes = cluster.nodes.iter();
        nodes
            .all(|node| node.image_files().len() == 2)
            .then_some(())
    })
    .await;
    for api in &apis {
        served(api, &image["large"]).await;
    }

    // The port of the nodes is theirs alone: a certificate of another
    // authority, or one of theirs that names no node, is let in nowhere.
    let file = image["large"]["url"].as_str().unwrap();
    let path = file.strip_prefix("/v1").unwrap();
    let asked = |tls| {
        let urls = cluster.image_urls.clone();
        let client = Peers::new(urls, 4, Some(tls)).unwrap().client();
        let url = format!("{}{path}", cluster.image_urls[0]);
        async move { client.get(url).send().await.map(|answer| answer.status()) }
    };
    let member = asked(authority.node("127.0.0.1")).await;
    assert_eq!(member.unwrap(), StatusCode::OK);
    let stranger = asked(Authority::new().node_trusting(&authority, "127.0.0.1")).await;
    assert!(stranger.is_err(), "{stranger:?}");
    let removed = asked(authority.node("10.9.8.7")).await;
    assert!(removed.is_err(), "{removed:?}");

    for api in apis {
        api.shutdown().await;
    }
    cluster.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_picture_too_few_nodes_took_is_not_recorded() {
    let mut cluster = TestCluster::start(3).await;
    let outbox = Arc::new(Outbox::default());
    let api = Api::over(&cluster.nodes[0], "api-0", outbox.clone(), 3600).await;
    let (token, _) = register(&api, &outbox, "alice@example.com").await;
    let id = write(&api, &token, "Toast").await;
    let path = format!("/v1/recipes/{id}/image");
    let picture = png(600, 400, [90, 30, 160]);

    // The store takes writes, but no other node takes the picture: this
    // node alone is no majority.
    cluster.nodes[1].stop_taking_pictures().await;
    cluster.nodes[2].stop_taking_pictures().await;
    assert_eq!(
        api.put_bytes(&path, Some(&token), picture.clone()).await,
        (StatusCode::SERVICE_UNAVAILABLE, refusal("write_not_taken"))
    );
    assert_eq!(image_of(&api, &token, &id).await, Value::Null);
    assert!(cluster.nodes[0].image_files().is_empty(), "nothing is kept");
    image_events(&cluster.nodes[0], &picture, 0).await;

    api.shutdown().await;
    cluster.shutdown().await;
}

/// The files `bucket` holds, as `<size>/<name>`, in order.
async fn bucket_files(bucket: &InMemory) -> Vec<String> {
    let files = bucket.list(None).map_ok(|file| file.location.to_string());
    let mut files: Vec<String> = files.try_collect().await.unwrap();
    files.sort();
    files
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_nodes_that_share_a_bucket_serve_the_pictures_it_holds() {
    let bucket = Arc::new(InMemory::new());
    let cluster = TestCluster::start_sharing(3, bucket.clone()).await;
    let outbox = Arc::new(Outbox::default());
    let mut apis = Vec::new();
    for (id, node) in cluster.nodes.iter().enumerate() {
        apis.push(Api::over(node, &format!("api-{id}"), outbox.clone(), 3600).await);
    }
    let (alice, _) = register(&apis[0], &outbox, "alice@example.com").await;
    let (bob, _) = register(&apis[0], &outbox, "bob@example.com").await;
    let picture = png(1600, 1200, [30, 160, 90]);

    let id = write(&apis[0], &alice, "Toast").await;
    upload(&apis[0], &alice, &id, picture.clone()).await;
    let image = image_of(&apis[0], &alice, &id).await;
    let (small, large) = (&image["small"], &image["large"]);

    // In the bucket under the names a disk gives the files, and on no
    // node: none copies anything to another, and none listens for it.
    let url = |file: &Value| file["url"].as_str().unwrap().to_owned();
    let names = |file: &Value| url(file).strip_prefix("/v1/images/").unwrap().to_owned();
    let kept = [names(large), names(small)];
    assert_eq!(bucket_files(&bucket).await, kept);
    assert!(cluster.image_urls.is_empty());
    for (api, node) in apis.iter().zip(&cluster.nodes) {
        assert_eq!(image_of(api, &alice, &id).await, image);
        served(api, small).await;
        served(api, large).await;
        eventually("the node to know the picture", || async {
            (node.images_known().await == 1).then_some(())
        })
        .await;
        settled(node).await;
        assert!(node.image_files().is_empty(), "nothing is on a node's disk");
    }

    // The same picture given to another node is the one the bucket holds.
    cluster.nodes[1].web.put(PAGE, &page(PICTURE));
    cluster.nodes[1].web.put_image(PICTURE, &picture);
    let imported = import(&apis[1], &bob, PAGE).await;
    assert_eq!(imported["image"], image);
    assert_eq!(bucket_files(&bucket).await, kept, "nothing more is stored");

    // One of the two recipes deleted, on any node: the picture stays for
    // the other.
    delete(&apis[2], &alice, &format!("/v1/recipes/{id}")).await;
    for node in &cluster.nodes {
        image_events(node, &picture, 3).await;
        settled(node).await;
    }
    assert_eq!(bucket_files(&bucket).await, kept);
    for api in &apis {
        served(api, small).await;
        served(api, large).await;
    }

    // The last one deleted: both files leave the bucket, and no node
    // serves them any more.
    let path = format!("/v1/recipes/{}", imported["id"].as_str().unwrap());
    delete(&apis[0], &bob, &path).await;
    eventually("the bucket to be emptied", || async {
        bucket_files(&bucket).await.is_empty().then_some(())
    })
    .await;
    for api in &apis {
        gone(api, &url(large)).await;
        gone(api, &url(small)).await;
    }

    for api in apis {
        api.shutdown().await;
    }
    cluster.shutdown().await;
}

#[tokio::test]
async fn a_picture_the_bucket_did_not_take_is_not_recorded() {
    // An address nothing listens on: taken, and let go of.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let endpoint = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    let config = ImagesConfig {
        dir: "not/used".into(),
        peers: Vec::new(),
        listen: None,
        bucket: Some(BucketConfig {
            name: "pictures".to_owned(),
            endpoint: Some(endpoint),
            region: "us-east-1".to_owned(),
            access_key_id: "imkitchen".to_owned(),
            secret_access_key: Secret::new("the key of the bucket"),
        }),
    };
    let unreachable = images::open(&config, None, None).unwrap();
    let (node, _dir) = TestNode::alone_keeping(unreachable).await;
    let outbox = Arc::new(Outbox::default());
    let api = Api::over(&node, "api-0", outbox.clone(), 3600).await;
    let (token, _) = register(&api, &outbox, "alice@example.com").await;
    let id = write(&api, &token, "Toast").await;
    let path = format!("/v1/recipes/{id}/image");
    let picture = png(600, 400, [90, 30, 160]);

    assert_eq!(
        api.put_bytes(&path, Some(&token), picture.clone()).await,
        (StatusCode::SERVICE_UNAVAILABLE, refusal("write_not_taken"))
    );
    assert_eq!(image_of(&api, &token, &id).await, Value::Null);
    image_events(&node, &picture, 0).await;
    assert_eq!(node.images_known().await, 0);
    // The directory of the configuration is left alone.
    assert!(!std::path::Path::new("not/used").exists());

    // A recipe imported meanwhile comes without its picture.
    node.web.put(PAGE, &page(PICTURE));
    node.web.put_image(PICTURE, &picture);
    assert_eq!(import(&api, &token, PAGE).await.get("image"), None);

    api.shutdown().await;
}
