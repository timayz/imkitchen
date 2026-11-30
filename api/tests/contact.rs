//! Writing to imkitchen, through the api's routes: by anyone, signed in or
//! not, each message kept as it was written and mailed to who answers them.

mod helpers;

use axum::http::header::{ACCEPT_LANGUAGE, CONTENT_TYPE};
use axum::http::{Method, Request, StatusCode};
use std::sync::Arc;
use std::time::Duration;

use helpers::api::{Api, CONTACT_TO, Outbox, invalid, start};
use helpers::{TestCluster, TestNode, eventually};
use imkitchen_aggregates::contact::{ContactMessage, Sent};
use imkitchen_api::contact::model;
use imkitchen_api::mail::{ContactMail, MailError};
use serde_json::{Value, json};
use timada_core::Sending;
use tower::ServiceExt;

const MESSAGES: &str = "/v1/contact-messages";

/// The message `id` as it was written: the first event of its stream.
async fn sent(api: &Api, id: &str) -> Sent {
    let stream = evento::read::<ContactMessage>(id)
        .execute(&api.state.executor)
        .await
        .unwrap();
    let event = stream.first().unwrap();
    evento::metadata::Event::<Sent>::try_from(event)
        .unwrap()
        .data
}

#[tokio::test]
async fn anyone_writes_and_the_message_is_kept_as_written() {
    let (api, _outbox, node, _dir) = start().await;

    // Nobody is signed in.
    let body = json!({
        "name": "  Alice  ",
        "email": " Alice@Example.com ",
        "message": "\nHello!\nA second line.  ",
    });
    let (status, answer) = api.post(MESSAGES, None, body.clone()).await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    let id = answer["id"].as_str().unwrap();
    let message = sent(&api, id).await;
    assert_eq!(message.name, "Alice");
    assert_eq!(message.email, "alice@example.com");
    assert_eq!(message.message, "Hello!\nA second line.");
    assert_eq!(message.language, "en");

    // The same again is another message, in the language it asks for.
    let request = Request::builder()
        .method(Method::POST)
        .uri(MESSAGES)
        .header(CONTENT_TYPE, "application/json")
        .header(ACCEPT_LANGUAGE, "fr-FR,fr;q=0.9")
        .body(axum::body::Body::from(body.to_string()))
        .unwrap();
    let response = api.router.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .unwrap();
    let answer: Value = serde_json::from_slice(&bytes).unwrap();
    let other = answer["id"].as_str().unwrap();
    assert_ne!(other, id);
    assert_eq!(sent(&api, other).await.language, "fr");

    api.shutdown().await;
    node.cluster.shutdown().await;
}

#[tokio::test]
async fn a_message_that_says_nothing_is_refused_field_by_field() {
    let (api, _outbox, node, _dir) = start().await;

    let body = json!({ "name": "  ", "email": "nobody", "message": "x".repeat(4001) });
    let (status, answer) = api.post(MESSAGES, None, body).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(
        answer,
        invalid(json!([
            {
                "field": "email",
                "code": "invalid_email",
                "message": "This is not a valid e-mail address.",
            },
            {
                "field": "message",
                "code": "length",
                "message": "This must be between 1 and 4000 characters.",
                "params": { "min": 1, "max": 4000 },
            },
            {
                "field": "name",
                "code": "length",
                "message": "This must be between 1 and 100 characters.",
                "params": { "min": 1, "max": 100 },
            },
        ]))
    );

    api.shutdown().await;
    node.cluster.shutdown().await;
}

/// Writes Alice's `message` and answers its id.
async fn write(api: &Api, message: &str) -> String {
    let body = json!({ "name": "Alice", "email": "alice@example.com", "message": message });
    let (status, answer) = api.post(MESSAGES, None, body).await;
    assert_eq!(status, StatusCode::CREATED, "{answer}");
    answer["id"].as_str().unwrap().to_owned()
}

/// Where the mail of the message `id` stands, once `settled` says so.
async fn mail(api: &Api, id: &str, settled: impl Fn(&Sending) -> bool) -> Sending {
    eventually(&format!("the mail of {id}"), || async {
        let message = model::load(&api.state.executor, id).await.unwrap()?;
        Some(message.mail).filter(&settled)
    })
    .await
}

#[tokio::test]
async fn a_message_is_mailed_to_who_answers_them() {
    let (api, outbox, node, _dir) = start().await;

    let id = write(&api, "Hello!\nA second line.").await;
    assert_eq!(mail(&api, &id, Sending::is_settled).await, Sending::Sent);
    assert_eq!(
        *outbox.contacts.lock().unwrap(),
        [ContactMail {
            to: CONTACT_TO.to_owned(),
            name: "Alice".to_owned(),
            email: "alice@example.com".to_owned(),
            message: "Hello!\nA second line.".to_owned(),
            language: "en".to_owned(),
        }]
    );
    // What followed on its stream leaves the message as it was written.
    assert_eq!(sent(&api, &id).await.message, "Hello!\nA second line.");

    api.shutdown().await;
    node.cluster.shutdown().await;
}

#[tokio::test]
async fn without_an_address_nothing_is_mailed_and_the_message_is_kept() {
    let (node, _dir) = TestNode::alone().await;
    let outbox = Arc::new(Outbox::default());
    let api = Api::mailing_to(&node, "api-0", outbox.clone(), 3600, None).await;

    let id = write(&api, "Hello!").await;
    assert_eq!(sent(&api, &id).await.message, "Hello!");
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(outbox.contacts.lock().unwrap().is_empty());
    let stream = evento::read::<ContactMessage>(&id)
        .execute(&api.state.executor)
        .await
        .unwrap();
    assert_eq!(stream.len(), 1, "nothing was written of a mail");

    api.shutdown().await;
    node.cluster.shutdown().await;
}

#[tokio::test]
async fn a_mail_the_server_does_not_take_is_recorded_on_the_message() {
    let (api, outbox, node, _dir) = start().await;

    // Not for now: to try again later.
    outbox.refuse_with(Some(MailError::NotSent("no answer".to_owned())));
    let id = write(&api, "Hello!").await;
    let deferred = mail(&api, &id, |mail| matches!(mail, Sending::Deferred { .. })).await;
    let Sending::Deferred {
        attempts, reason, ..
    } = deferred
    else {
        unreachable!()
    };
    assert_eq!((attempts, reason.as_str()), (1, "no answer"));

    // For good: nothing more is tried.
    outbox.refuse_with(Some(MailError::Undeliverable("no such mailbox".to_owned())));
    let id = write(&api, "Hello again!").await;
    assert_eq!(
        mail(&api, &id, Sending::is_settled).await,
        Sending::Undeliverable {
            reason: "no such mailbox".to_owned()
        }
    );
    assert!(outbox.contacts.lock().unwrap().is_empty());

    api.shutdown().await;
    node.cluster.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cluster_mails_a_message_once() {
    let cluster = TestCluster::start(3).await;
    let outbox = Arc::new(Outbox::default());
    let mut apis = Vec::new();
    for (id, node) in cluster.nodes.iter().enumerate() {
        apis.push(Api::over(node, &format!("api-{id}"), outbox.clone(), 3600).await);
    }

    // Every node sees the message; one of them mails it.
    let id = write(&apis[0], "Hello!").await;
    assert_eq!(
        mail(&apis[2], &id, Sending::is_settled).await,
        Sending::Sent
    );
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(outbox.contacts.lock().unwrap().len(), 1);

    for api in apis {
        api.shutdown().await;
    }
    cluster.shutdown().await;
}
