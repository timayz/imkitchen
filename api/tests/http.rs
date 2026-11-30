//! What the api does to every request and answer, whatever is asked:
//! answers compressed for who accepts it, and no more held in memory at
//! once than it has slots for.

mod helpers;

use std::io::Cursor;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use axum::body::Body;
use axum::http::header::{ACCEPT_ENCODING, AUTHORIZATION, CONTENT_ENCODING, CONTENT_TYPE, VARY};
use axum::http::{Method, Request, StatusCode};
use bytes::Bytes;
use futures_util::StreamExt;
use helpers::api::{Api, refusal, register, start};
use helpers::eventually;
use http_body_util::BodyExt;
use imkitchen_api::server;
use serde_json::{Value, json};
use tower::ServiceExt;

/// What a gzip stream starts with.
const GZIP: [u8; 2] = [0x1f, 0x8b];

fn png() -> Vec<u8> {
    let image = image::RgbImage::from_pixel(600, 400, image::Rgb([200, 120, 40]));
    let mut out = Cursor::new(Vec::new());
    image.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

async fn write(api: &Api, token: &str, title: &str) -> String {
    let recipe = json!({ "title": title, "servings": 2 });
    let (status, body) = api.post("/v1/recipes", Some(token), recipe).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    body["id"].as_str().unwrap().to_owned()
}

/// A `GET` of `path` by a client that accepts `encodings`, when it says
/// some.
fn asking(path: &str, token: Option<&str>, encodings: Option<&str>) -> Request<Body> {
    let mut request = Request::builder().uri(path);
    if let Some(token) = token {
        request = request.header(AUTHORIZATION, format!("Bearer {token}"));
    }
    if let Some(encodings) = encodings {
        request = request.header(ACCEPT_ENCODING, encodings);
    }
    request.body(Body::empty()).unwrap()
}

#[tokio::test]
async fn answers_are_compressed_for_who_accepts_it_and_pictures_never() {
    let (api, outbox, _node, _dir) = start().await;
    let (token, _) = register(&api, &outbox, "ada@example.com").await;
    let id = write(&api, &token, "Toast").await;
    eventually("the recipe to be listed", || async {
        let (_, list) = api.get("/v1/recipes", Some(&token)).await;
        (list["recipes"].as_array()?.len() == 1).then_some(())
    })
    .await;

    // As it is to who accepts nothing.
    let (status, headers, plain) = api.send(asking("/v1/recipes", Some(&token), None)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!headers.contains_key(CONTENT_ENCODING), "{headers:?}");
    let list: Value = serde_json::from_slice(&plain).unwrap();
    assert_eq!(list["recipes"][0]["id"], id);

    let (status, headers, bytes) = api
        .send(asking("/v1/recipes", Some(&token), Some("gzip")))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[CONTENT_ENCODING], "gzip");
    assert_eq!(headers[CONTENT_TYPE], "application/json");
    assert_eq!(headers[VARY], "accept-encoding");
    assert!(bytes.starts_with(&GZIP), "{bytes:?}");

    // Brotli to who takes both.
    let (_, headers, bytes) = api
        .send(asking("/v1/recipes", Some(&token), Some("gzip, br")))
        .await;
    assert_eq!(headers[CONTENT_ENCODING], "br");
    assert_ne!(bytes, plain);

    // The reference is the heaviest answer of all.
    let (_, _, plain) = api.send(asking("/v1/openapi.json", None, None)).await;
    let (status, headers, bytes) = api
        .send(asking("/v1/openapi.json", None, Some("gzip, br")))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[CONTENT_ENCODING], "br");
    assert!(
        bytes.len() * 4 < plain.len(),
        "{} of {}",
        bytes.len(),
        plain.len()
    );

    // A refusal is an answer like another.
    let (status, headers, _) = api.send(asking("/v1/recipes", None, Some("gzip"))).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(headers[CONTENT_ENCODING], "gzip");

    // A picture is WebP: compressed already.
    let path = format!("/v1/recipes/{id}/image");
    let (status, body) = api.put_bytes(&path, Some(&token), png()).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    let (_, recipe) = api.get(&format!("/v1/recipes/{id}"), Some(&token)).await;
    let url = recipe["image"]["large"]["url"].as_str().unwrap();
    let (status, headers, bytes) = api.send(asking(url, None, Some("gzip, br"))).await;
    assert_eq!(status, StatusCode::OK);
    assert!(!headers.contains_key(CONTENT_ENCODING), "{headers:?}");
    assert_eq!(headers[CONTENT_TYPE], "image/webp");
    // Heavy enough to have been, were it not a picture.
    assert!(bytes.len() > 32, "{}", bytes.len());
    image::load_from_memory(&bytes).unwrap();

    api.shutdown().await;
}

#[tokio::test]
async fn an_upload_waits_for_its_slot_before_its_body_is_read() {
    let (api, outbox, _node, _dir) = start().await;
    let (token, _) = register(&api, &outbox, "ada@example.com").await;
    let id = write(&api, &token, "Toast").await;
    // The same routes, giving a request less time than the tests' do.
    let router = server::router(api.state.clone(), Duration::from_millis(300));
    let path = format!("/v1/recipes/{id}/image");
    let read = Arc::new(AtomicBool::new(false));
    let upload = || {
        let read = read.clone();
        let body = futures_util::stream::once(async move {
            read.store(true, Ordering::SeqCst);
            Ok::<_, std::io::Error>(Bytes::from(png()))
        });
        Request::builder()
            .method(Method::PUT)
            .uri(&path)
            .header(AUTHORIZATION, format!("Bearer {token}"))
            .body(Body::from_stream(body.boxed()))
            .unwrap()
    };
    let send = |request: Request<Body>| async {
        let response = router.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, bytes)
    };

    // Every slot is taken by uploads under way.
    let mut slots = Vec::new();
    while let Ok(Ok(slot)) =
        tokio::time::timeout(Duration::from_millis(50), api.state.images.upload_slot()).await
    {
        slots.push(slot);
    }
    assert!(!slots.is_empty());

    // One more waits its turn without a byte of it read, until it is ended.
    let (status, bytes) = send(upload()).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(body, refusal("timed_out"));
    assert!(!read.load(Ordering::SeqCst));

    // A slot given back is the next one's.
    slots.pop();
    let (status, bytes) = send(upload()).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{bytes:?}");
    assert!(read.load(Ordering::SeqCst));

    api.shutdown().await;
}
