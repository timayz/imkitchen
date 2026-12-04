//! Registration, sign-in, sign-out and the accounts, through the api's
//! routes, on nodes that mail their codes into an outbox.

mod helpers;

use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::header::{ACCEPT_LANGUAGE, CONTENT_TYPE, USER_AGENT};
use axum::http::{Method, Request, StatusCode};
use evento::AggregateExt;
use helpers::api::{
    Api, Outbox, PASSWORD, credentials, invalid, refusal, register, sign_in_root, start,
};
use helpers::{ROOT_EMAIL, ROOT_PASSWORD, TestCluster, TestNode, eventually};
use imkitchen_aggregates::identity;
use imkitchen_aggregates::recipe::{Recipe, RecipeEvent};
use imkitchen_api::auth::token_hash;
use imkitchen_api::db::Db;
use imkitchen_api::mail::MailError;
use serde_json::{Value, json};
use timada_identity::Command;

#[tokio::test]
async fn a_user_registers_signs_out_and_signs_in() {
    let (api, outbox, _node, _dir) = start().await;

    // Nothing is created before the address is proven.
    let (status, body) = api
        .post(
            "/v1/auth/register",
            None,
            credentials(" Alice@Example.com ", PASSWORD, None),
        )
        .await;
    assert_eq!(
        (status, &body),
        (StatusCode::ACCEPTED, &json!({ "status": "code_sent" }))
    );
    let code = outbox.code("alice@example.com", 0).await;

    let (status, body) = api
        .post(
            "/v1/auth/register",
            None,
            credentials("alice@example.com", PASSWORD, Some(&code)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let token = body["token"].as_str().unwrap().to_owned();
    assert_eq!(body["user"]["email"], "alice@example.com");
    assert_eq!(body["user"]["role"], "user");
    assert!(body["expires_at"].as_u64().unwrap() > timada_core::unix_now());

    let (status, me) = api.get("/v1/account", Some(&token)).await;
    assert_eq!(status, StatusCode::OK, "{me}");
    assert_eq!(me["user"], body["user"]);

    let (status, _) = api
        .call(Method::POST, "/v1/auth/sign-out", Some(&token), None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, body) = api.get("/v1/account", Some(&token)).await;
    assert_eq!(
        (status, body),
        (StatusCode::UNAUTHORIZED, refusal("signed_out"))
    );

    // Signing in: the password alone, and no mail for it.
    let (status, body) = api
        .post(
            "/v1/auth/sign-in",
            None,
            credentials("alice@example.com", PASSWORD, None),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(outbox.mails_to("alice@example.com").len(), 1);
    let again = body["token"].as_str().unwrap();
    assert_ne!(again, token);
    let (status, _) = api.get("/v1/account", Some(again)).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = api.get("/v1/account", Some(&token)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED, "the old token stays out");

    api.shutdown().await;
}

#[tokio::test]
async fn what_a_person_can_correct_is_refused_with_its_code() {
    let (api, outbox, _node, _dir) = start().await;

    for (body, refusal) in [
        (
            credentials("not an address", "short", None),
            invalid(json!([
                {
                    "field": "email",
                    "code": "invalid_email",
                    "message": "This is not a valid e-mail address.",
                },
                {
                    "field": "password",
                    "code": "weak_password",
                    "message": "The password must be between 8 and 128 characters.",
                    "params": { "min": 8, "max": 128 },
                },
            ])),
        ),
        (
            credentials(ROOT_EMAIL, PASSWORD, None),
            refusal("already_registered"),
        ),
    ] {
        let (status, body) = api.post("/v1/auth/register", None, body).await;
        assert_eq!((status, body), (StatusCode::UNPROCESSABLE_ENTITY, refusal));
    }
    assert!(
        outbox.mails.lock().unwrap().is_empty(),
        "no code for nothing"
    );

    // A body that is not one.
    let (status, body) = api
        .post("/v1/auth/register", None, json!({ "email": 1 }))
        .await;
    assert_eq!(
        (status, body),
        (StatusCode::UNPROCESSABLE_ENTITY, refusal("invalid_request"))
    );
    let (status, body) = api
        .call(Method::POST, "/v1/auth/register", None, None)
        .await;
    assert_eq!(
        (status, body),
        (StatusCode::BAD_REQUEST, refusal("invalid_request"))
    );

    let (status, _) = api
        .post(
            "/v1/auth/register",
            None,
            credentials("bob@example.com", PASSWORD, None),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let code = outbox.code("bob@example.com", 0).await;
    // Asked again within the minute: the code on its way is the one.
    let (status, body) = api
        .post(
            "/v1/auth/register",
            None,
            credentials("bob@example.com", PASSWORD, None),
        )
        .await;
    assert_eq!(
        (status, body),
        (StatusCode::TOO_MANY_REQUESTS, refusal("code_recently_sent"))
    );
    let wrong = format!("{:06}", (code.parse::<u32>().unwrap() + 1) % 1_000_000);
    let (status, body) = api
        .post(
            "/v1/auth/register",
            None,
            credentials("bob@example.com", PASSWORD, Some(&wrong)),
        )
        .await;
    assert_eq!(
        (status, body),
        (StatusCode::UNPROCESSABLE_ENTITY, refusal("invalid_code"))
    );
    let (status, _) = api
        .post(
            "/v1/auth/register",
            None,
            credentials("bob@example.com", PASSWORD, Some(&code)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);

    // Taken now; and neither an unknown address nor a wrong password says
    // which of the two it is.
    let (status, body) = api
        .post(
            "/v1/auth/register",
            None,
            credentials("bob@example.com", PASSWORD, None),
        )
        .await;
    assert_eq!(
        (status, body),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            refusal("already_registered")
        )
    );
    for (email, password) in [
        ("bob@example.com", "not the password"),
        ("nobody@example.com", PASSWORD),
        (ROOT_EMAIL, "not root's password"),
    ] {
        let (status, body) = api
            .post("/v1/auth/sign-in", None, credentials(email, password, None))
            .await;
        assert_eq!(
            (status, body),
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                refusal("invalid_credentials")
            ),
            "{email}"
        );
    }

    api.shutdown().await;
}

#[tokio::test]
async fn unauthenticated_commands_are_refused() {
    let (api, outbox, _node, _dir) = start().await;
    let (token, user_id) = register(&api, &outbox, "alice@example.com").await;

    let routes = [
        (Method::POST, "/v1/auth/sign-out".to_owned(), None),
        (Method::GET, "/v1/account".to_owned(), None),
        (
            Method::PUT,
            "/v1/account/profile".to_owned(),
            Some(json!({ "name": "Mallory" })),
        ),
        (
            Method::PUT,
            "/v1/account/password".to_owned(),
            Some(json!({ "current_password": PASSWORD, "password": "another password" })),
        ),
        (
            Method::POST,
            "/v1/account/sign-out-everywhere".to_owned(),
            None,
        ),
        (Method::GET, "/v1/account/sessions".to_owned(), None),
        (
            Method::DELETE,
            "/v1/account/sessions/some-session".to_owned(),
            None,
        ),
        (
            Method::POST,
            "/v1/account/delete".to_owned(),
            Some(json!({ "password": PASSWORD })),
        ),
        (Method::GET, format!("/v1/admin/users/{user_id}"), None),
        (Method::DELETE, format!("/v1/admin/users/{user_id}"), None),
        (
            Method::PUT,
            format!("/v1/admin/users/{user_id}/role"),
            Some(json!({ "role": "admin" })),
        ),
        (
            Method::POST,
            format!("/v1/admin/users/{user_id}/sign-out"),
            None,
        ),
        (
            Method::PUT,
            format!("/v1/admin/users/{user_id}/suspension"),
            None,
        ),
        (
            Method::DELETE,
            format!("/v1/admin/users/{user_id}/suspension"),
            None,
        ),
        (
            Method::DELETE,
            "/v1/admin/recipes/a-recipe".to_owned(),
            None,
        ),
        (
            Method::DELETE,
            "/v1/admin/images/a-picture".to_owned(),
            None,
        ),
    ];
    for (method, path, body) in routes {
        let (status, answer) = api.call(method.clone(), &path, None, body.clone()).await;
        assert_eq!(
            (status, answer),
            (StatusCode::UNAUTHORIZED, refusal("sign_in_required")),
            "{method} {path}"
        );
        let (status, answer) = api
            .call(method.clone(), &path, Some("not-a-token"), body)
            .await;
        assert_eq!(
            (status, answer),
            (StatusCode::UNAUTHORIZED, refusal("signed_out")),
            "{method} {path}"
        );
    }

    // Nothing of it happened.
    let (status, me) = api.get("/v1/account", Some(&token)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["user"]["name"], "alice@example.com");
    assert_eq!(me["user"]["role"], "user");

    api.shutdown().await;
}

#[tokio::test]
async fn admin_endpoints_refuse_who_is_not_an_administrator() {
    let (api, outbox, _node, _dir) = start().await;
    let (alice, alice_id) = register(&api, &outbox, "alice@example.com").await;
    let (bob, bob_id) = register(&api, &outbox, "bob@example.com").await;

    let admin_routes = |id: &str| {
        [
            (Method::GET, format!("/v1/admin/users/{id}"), None),
            (Method::DELETE, format!("/v1/admin/users/{id}"), None),
            (
                Method::PUT,
                format!("/v1/admin/users/{id}/role"),
                Some(json!({ "role": "admin" })),
            ),
            (Method::POST, format!("/v1/admin/users/{id}/sign-out"), None),
            (
                Method::PUT,
                format!("/v1/admin/users/{id}/suspension"),
                None,
            ),
            (
                Method::DELETE,
                format!("/v1/admin/users/{id}/suspension"),
                None,
            ),
        ]
    };
    for (method, path, body) in admin_routes(&bob_id) {
        let (status, answer) = api.call(method.clone(), &path, Some(&alice), body).await;
        assert_eq!(
            (status, answer),
            (StatusCode::FORBIDDEN, refusal("not_allowed")),
            "{method} {path}"
        );
    }
    // Not on herself either.
    let (status, _) = api
        .call(
            Method::PUT,
            &format!("/v1/admin/users/{alice_id}/role"),
            Some(&alice),
            Some(json!({ "role": "admin" })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = api.get("/v1/account", Some(&bob)).await;
    assert_eq!(status, StatusCode::OK, "bob is still there, signed in");

    // Root makes alice an administrator.
    let root = sign_in_root(&api).await;
    let (status, body) = api
        .get(&format!("/v1/admin/users/{alice_id}"), Some(&root))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["role"], "user");
    let (status, _) = api
        .call(
            Method::PUT,
            &format!("/v1/admin/users/{alice_id}/role"),
            Some(&root),
            Some(json!({ "role": "admin" })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, me) = api.get("/v1/account", Some(&alice)).await;
    assert_eq!(me["user"]["role"], "admin");

    // An administrator reads and signs out the others, but only root makes
    // administrators, and nobody touches root.
    let (status, body) = api
        .get(&format!("/v1/admin/users/{bob_id}"), Some(&alice))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["email"], "bob@example.com");
    let (status, body) = api
        .call(
            Method::PUT,
            &format!("/v1/admin/users/{bob_id}/role"),
            Some(&alice),
            Some(json!({ "role": "admin" })),
        )
        .await;
    assert_eq!(
        (status, body),
        (StatusCode::FORBIDDEN, refusal("not_allowed"))
    );
    let (status, _) = api
        .call(Method::DELETE, "/v1/admin/users/root", Some(&alice), None)
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = api.get("/v1/admin/users/nobody", Some(&alice)).await;
    assert_eq!(
        (status, body),
        (StatusCode::NOT_FOUND, refusal("not_registered"))
    );

    let (status, _) = api
        .call(
            Method::POST,
            &format!("/v1/admin/users/{bob_id}/sign-out"),
            Some(&alice),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = api.get("/v1/account", Some(&bob)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // Deleted, bob is gone and his address is free again.
    let (status, _) = api
        .call(
            Method::DELETE,
            &format!("/v1/admin/users/{bob_id}"),
            Some(&alice),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = api
        .get(&format!("/v1/admin/users/{bob_id}"), Some(&alice))
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (_, new_bob_id) = register(&api, &outbox, "bob@example.com").await;
    assert_ne!(new_bob_id, bob_id);

    // No longer an administrator, alice is refused again.
    let (status, _) = api
        .call(
            Method::PUT,
            &format!("/v1/admin/users/{alice_id}/role"),
            Some(&root),
            Some(json!({ "role": "user" })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = api
        .get(&format!("/v1/admin/users/{new_bob_id}"), Some(&alice))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    api.shutdown().await;
}

#[tokio::test]
async fn an_administrator_signs_in_with_a_mailed_code_too() {
    let (api, outbox, _node, _dir) = start().await;
    let email = "alice@example.com";
    let (_, alice_id) = register(&api, &outbox, email).await;
    let root = sign_in_root(&api).await;
    let role = format!("/v1/admin/users/{alice_id}/role");
    let sign_in = |code: Option<&'static str>| {
        let credentials = credentials(email, PASSWORD, code);
        async { api.post("/v1/auth/sign-in", None, credentials).await }
    };

    // Like anyone, with her password alone.
    let (status, body) = sign_in(None).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["user"]["role"], "user");
    assert_eq!(outbox.mails_to(email).len(), 1, "the code that registered");

    // An administrator: the password has a code mailed, and opens nothing.
    let admin = Some(json!({ "role": "admin" }));
    let (status, _) = api.call(Method::PUT, &role, Some(&root), admin).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, body) = sign_in(None).await;
    assert_eq!(
        (status, body),
        (StatusCode::ACCEPTED, json!({ "status": "code_sent" }))
    );
    let code = outbox.code(email, 1).await;
    // A wrong password mails nothing, and a wrong code opens nothing.
    let wrong = credentials(email, "not the password", None);
    let (status, body) = api.post("/v1/auth/sign-in", None, wrong).await;
    assert_eq!(
        (status, body),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            refusal("invalid_credentials")
        )
    );
    assert_eq!(outbox.mails_to(email).len(), 2);
    let (status, body) = sign_in(Some("000000")).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
    assert_eq!(body["error"]["code"], "invalid_code");
    let with_code = credentials(email, PASSWORD, Some(&code));
    let (status, body) = api.post("/v1/auth/sign-in", None, with_code).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["user"]["role"], "admin");

    // An administrator no more, she is asked none again.
    let user = Some(json!({ "role": "user" }));
    let (status, _) = api.call(Method::PUT, &role, Some(&root), user).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, body) = sign_in(None).await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(outbox.mails_to(email).len(), 2);

    api.shutdown().await;
}

#[tokio::test]
async fn an_administrator_suspends_a_user_and_reactivates_them() {
    let (api, outbox, _node, _dir) = start().await;
    let (alice, alice_id) = register(&api, &outbox, "alice@example.com").await;
    let (bob, bob_id) = register(&api, &outbox, "bob@example.com").await;
    let root = sign_in_root(&api).await;
    let role = format!("/v1/admin/users/{alice_id}/role");
    let admin = Some(json!({ "role": "admin" }));
    let (status, _) = api.call(Method::PUT, &role, Some(&root), admin).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let suspension = |id: &str| format!("/v1/admin/users/{id}/suspension");
    let sign_in = || async {
        let bob = credentials("bob@example.com", PASSWORD, None);
        api.post("/v1/auth/sign-in", None, bob).await
    };

    // Suspended, as often as asked: bob is signed out everywhere, and not
    // signed in again, though the password is his.
    for _ in 0..2 {
        let (status, body) = api
            .call(Method::PUT, &suspension(&bob_id), Some(&alice), None)
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    }
    let (status, body) = api.get("/v1/account", Some(&bob)).await;
    assert_eq!(
        (status, body),
        (StatusCode::UNAUTHORIZED, refusal("signed_out"))
    );
    let mailed = outbox.mails_to("bob@example.com").len();
    let (status, body) = sign_in().await;
    assert_eq!(
        (status, body),
        (StatusCode::FORBIDDEN, refusal("account_suspended"))
    );
    assert_eq!(outbox.mails_to("bob@example.com").len(), mailed);
    // A wrong password tells nothing of it.
    let wrong = credentials("bob@example.com", "not the password", None);
    let (status, body) = api.post("/v1/auth/sign-in", None, wrong).await;
    assert_eq!(
        (status, body),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            refusal("invalid_credentials")
        )
    );
    // A new password does not let him in either.
    let reset = json!({ "email": "bob@example.com" });
    let (status, _) = api.post("/v1/auth/password-reset", None, reset).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let code = outbox.code("bob@example.com", mailed).await;
    let reset = json!({ "email": "bob@example.com", "password": PASSWORD, "code": code });
    let (status, body) = api.post("/v1/auth/password-reset", None, reset).await;
    assert_eq!(
        (status, body),
        (StatusCode::FORBIDDEN, refusal("account_suspended"))
    );
    // His account is still there.
    let (status, body) = api
        .get(&format!("/v1/admin/users/{bob_id}"), Some(&alice))
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");

    // Reactivated, as often as asked, he signs in as before.
    for _ in 0..2 {
        let (status, body) = api
            .call(Method::DELETE, &suspension(&bob_id), Some(&alice), None)
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    }
    let (status, body) = sign_in().await;
    assert_eq!(status, StatusCode::CREATED, "{body}");

    // Nobody suspends themself, root or someone who does not exist, and
    // only root an administrator.
    for (token, id, refused) in [
        (&alice, alice_id.as_str(), StatusCode::FORBIDDEN),
        (&alice, "root", StatusCode::FORBIDDEN),
        (&root, "root", StatusCode::FORBIDDEN),
        (&alice, "nobody", StatusCode::NOT_FOUND),
    ] {
        for method in [Method::PUT, Method::DELETE] {
            let (status, _) = api.call(method, &suspension(id), Some(token), None).await;
            assert_eq!(status, refused, "{id}");
        }
    }
    let (status, _) = api
        .call(
            Method::PUT,
            &role.replace(&alice_id, &bob_id),
            Some(&root),
            Some(json!({ "role": "admin" })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, body) = api
        .call(Method::PUT, &suspension(&bob_id), Some(&alice), None)
        .await;
    assert_eq!(
        (status, body),
        (StatusCode::FORBIDDEN, refusal("not_allowed"))
    );
    let (status, _) = api
        .call(Method::PUT, &suspension(&alice_id), Some(&root), None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = api.get("/v1/account", Some(&alice)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    api.shutdown().await;
}

#[tokio::test]
async fn a_user_manages_their_account() {
    let (api, outbox, _node, _dir) = start().await;
    let email = "alice@example.com";
    let (first, _) = register(&api, &outbox, email).await;

    // A second session, as from another device.
    let (status, body) = api
        .post("/v1/auth/sign-in", None, credentials(email, PASSWORD, None))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let second = body["token"].as_str().unwrap().to_owned();

    let (status, _) = api
        .call(
            Method::PUT,
            "/v1/account/profile",
            Some(&first),
            Some(json!({ "name": " Alice " })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, me) = api.get("/v1/account", Some(&second)).await;
    assert_eq!(me["user"]["name"], "Alice");
    assert_eq!(me["user"]["email"], email);
    let (status, body) = api
        .call(
            Method::PUT,
            "/v1/account/profile",
            Some(&first),
            Some(json!({ "name": "  " })),
        )
        .await;
    assert_eq!(
        (status, body),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            invalid(json!([{
                "field": "name",
                "code": "length",
                "message": "This must be between 1 and 255 characters.",
                "params": { "min": 1, "max": 255 },
            }]))
        )
    );

    // Signing out everywhere spares the session that asks.
    let (status, _) = api
        .call(
            Method::POST,
            "/v1/account/sign-out-everywhere",
            Some(&first),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = api.get("/v1/account", Some(&first)).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = api.get("/v1/account", Some(&second)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    // A new password takes the current one.
    let new_password = "another long password";
    let (status, body) = api
        .call(
            Method::PUT,
            "/v1/account/password",
            Some(&first),
            Some(json!({ "current_password": "not it", "password": new_password })),
        )
        .await;
    assert_eq!(
        (status, body),
        (StatusCode::UNPROCESSABLE_ENTITY, refusal("wrong_password"))
    );
    let (status, _) = api
        .call(
            Method::PUT,
            "/v1/account/password",
            Some(&first),
            Some(json!({ "current_password": PASSWORD, "password": new_password })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = api.get("/v1/account", Some(&first)).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = api
        .post("/v1/auth/sign-in", None, credentials(email, PASSWORD, None))
        .await;
    assert_eq!(
        status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "the old one is out"
    );

    api.shutdown().await;
}

/// Signs `email` in with [`PASSWORD`] from a device that names itself
/// `user_agent`; its token.
async fn sign_in_from(api: &Api, email: &str, user_agent: &str) -> String {
    let request = Request::builder()
        .method(Method::POST)
        .uri("/v1/auth/sign-in")
        .header(CONTENT_TYPE, "application/json")
        .header(USER_AGENT, user_agent)
        .body(Body::from(credentials(email, PASSWORD, None).to_string()))
        .unwrap();
    let (status, _, bytes) = api.send(request).await;
    assert_eq!(status, StatusCode::CREATED);
    let body: Value = serde_json::from_slice(&bytes).unwrap();
    body["token"].as_str().unwrap().to_owned()
}

/// The devices the user `token` signs in is signed in on, as
/// `(app, system, current)`, in the order they are answered.
async fn devices(api: &Api, token: &str) -> Vec<(Value, Value, bool)> {
    let (status, body) = api.get("/v1/account/sessions", Some(token)).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    body["sessions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|device| {
            (
                device["app"].clone(),
                device["system"].clone(),
                device["current"].as_bool().unwrap(),
            )
        })
        .collect()
}

const FIREFOX: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0";
const PHONE: &str = "imkitchen-mobile/2.0.0 (Android 15)";

#[tokio::test]
async fn a_user_sees_their_devices_and_signs_one_out() {
    let (api, outbox, node, _dir) = start().await;
    let email = "alice@example.com";
    // The session of the registration names no device.
    let (first, _) = register(&api, &outbox, email).await;
    let laptop = sign_in_from(&api, email, FIREFOX).await;
    let phone = sign_in_from(&api, email, PHONE).await;
    let (bob, _) = register(&api, &outbox, "bob@example.com").await;

    // Each of hers, the one that asks first: read as the sign-ins left
    // them, whether the subscription is as far or not.
    let (status, listed) = api.get("/v1/account/sessions", Some(&laptop)).await;
    assert_eq!(status, StatusCode::OK, "{listed}");
    let sessions = listed["sessions"].as_array().unwrap();
    assert_eq!(sessions.len(), 3, "{listed}");
    assert_eq!(
        (&sessions[0]["app"], &sessions[0]["system"]),
        (&json!("Firefox"), &json!("Linux"))
    );
    assert_eq!(sessions[0]["current"], true);
    let now = timada_core::unix_now();
    for session in sessions {
        let (started, used) = (
            session["started_at"].as_u64().unwrap(),
            session["last_used_at"].as_u64().unwrap(),
        );
        assert!(started <= used && used <= now, "{session}");
        assert!(now - started < 60, "{session}");
    }
    let mut others = devices(&api, &laptop).await.split_off(1);
    others.sort_by_key(|(app, _, _)| app.to_string());
    assert_eq!(
        others,
        [
            (json!("imkitchen"), json!("Android"), false),
            (Value::Null, Value::Null, false),
        ]
    );
    assert_eq!(
        devices(&api, &phone).await[0],
        (json!("imkitchen"), json!("Android"), true)
    );
    assert_eq!(devices(&api, &bob).await.len(), 1, "his alone");

    // Someone else's session is none: hers stays.
    let phone_id = sessions
        .iter()
        .find(|session| session["app"] == "imkitchen")
        .map(|session| session["id"].as_str().unwrap().to_owned())
        .unwrap();
    let path = format!("/v1/account/sessions/{phone_id}");
    let (status, body) = api.call(Method::DELETE, &path, Some(&bob), None).await;
    assert_eq!(
        (status, body),
        (StatusCode::NOT_FOUND, refusal("session_not_found"))
    );
    let (status, body) = api
        .call(
            Method::DELETE,
            "/v1/account/sessions/none",
            Some(&laptop),
            None,
        )
        .await;
    assert_eq!(
        (status, body),
        (StatusCode::NOT_FOUND, refusal("session_not_found"))
    );
    let (status, _) = api.get("/v1/account", Some(&phone)).await;
    assert_eq!(status, StatusCode::OK);

    // Signed out, the phone is refused at its next request, and gone from
    // the list read next. Asked again, it stays signed out.
    for _ in 0..2 {
        let (status, body) = api.call(Method::DELETE, &path, Some(&laptop), None).await;
        assert_eq!(status, StatusCode::NO_CONTENT, "{body}");
    }
    let (status, body) = api.get("/v1/account", Some(&phone)).await;
    assert_eq!(
        (status, body),
        (StatusCode::UNAUTHORIZED, refusal("signed_out"))
    );
    assert_eq!(
        devices(&api, &laptop).await,
        [
            (json!("Firefox"), json!("Linux"), true),
            (Value::Null, Value::Null, false),
        ]
    );
    let (status, _) = api.get("/v1/account", Some(&first)).await;
    assert_eq!(status, StatusCode::OK, "the others stay signed in");

    // Those a "sign out everywhere" ended are listed no more.
    let (status, _) = api
        .call(
            Method::POST,
            "/v1/account/sign-out-everywhere",
            Some(&laptop),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        devices(&api, &laptop).await,
        [(json!("Firefox"), json!("Linux"), true)]
    );

    // The rows follow: the one of the phone goes.
    let db = Db::from(node.store.clone());
    eventually("the row of the session that ended to go", || async {
        let rows: i64 = db
            .fetch_scalar("SELECT COUNT(*) FROM sessions WHERE id = ?1", (&*phone_id,))
            .await
            .unwrap();
        (rows == 0).then_some(())
    })
    .await;

    // The session that asks may end itself.
    let (_, listed) = api.get("/v1/account/sessions", Some(&laptop)).await;
    let own = format!(
        "/v1/account/sessions/{}",
        listed["sessions"][0]["id"].as_str().unwrap()
    );
    let (status, _) = api.call(Method::DELETE, &own, Some(&laptop), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = api.get("/v1/account/sessions", Some(&laptop)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    api.shutdown().await;
}

#[tokio::test]
async fn a_user_deletes_their_account() {
    let (api, outbox, _node, _dir) = start().await;
    let email = "alice@example.com";
    let (first, alice_id) = register(&api, &outbox, email).await;
    let second = sign_in_from(&api, email, PHONE).await;
    let (bob, _) = register(&api, &outbox, "bob@example.com").await;
    let recipe = json!({ "title": "Soup", "servings": 2, "ingredients": [{ "name": "leek" }] });
    let (status, soup) = api.post("/v1/recipes", Some(&first), recipe).await;
    assert_eq!(status, StatusCode::CREATED, "{soup}");
    let soup = soup["id"].as_str().unwrap().to_owned();

    // Not without the password of the account, nor with someone else's.
    let delete = |token: &str, body: Value| {
        let token = token.to_owned();
        let api = &api;
        async move { api.post("/v1/account/delete", Some(&token), body).await }
    };
    let (status, body) = delete(&first, json!({ "password": "not it" })).await;
    assert_eq!(
        (status, body),
        (StatusCode::UNPROCESSABLE_ENTITY, refusal("wrong_password"))
    );
    let (status, _) = delete(&first, json!({})).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    let (status, _) = api.get("/v1/account", Some(&first)).await;
    assert_eq!(status, StatusCode::OK, "still there");

    let (status, body) = delete(&first, json!({ "password": PASSWORD })).await;
    assert_eq!(status, StatusCode::NO_CONTENT, "{body}");

    // Every device of hers is signed out, and she signs in no more.
    for token in [&first, &second] {
        let (status, body) = api.get("/v1/account", Some(token)).await;
        assert_eq!(
            (status, body),
            (StatusCode::UNAUTHORIZED, refusal("signed_out"))
        );
    }
    let (status, body) = api
        .post("/v1/auth/sign-in", None, credentials(email, PASSWORD, None))
        .await;
    assert_eq!(
        (status, body),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            refusal("invalid_credentials")
        )
    );
    let (status, _) = api.get("/v1/account", Some(&bob)).await;
    assert_eq!(status, StatusCode::OK, "nobody else is");

    // What she kept goes with the account.
    eventually("her recipe to be deleted", || async {
        let events = evento::read::<Recipe>(&soup)
            .decode(&api.state.executor)
            .await
            .unwrap();
        matches!(events.last(), Some(RecipeEvent::Deleted(_))).then_some(())
    })
    .await;
    assert!(
        api.state
            .executor
            .has_event::<identity::Deleted>(&alice_id)
            .await
            .unwrap()
    );

    // The address is let go of: she registers again, as someone new.
    let again = eventually("the address to be free again", || async {
        let (status, _) = api
            .post(
                "/v1/auth/register",
                None,
                credentials(email, PASSWORD, None),
            )
            .await;
        (status == StatusCode::ACCEPTED).then_some(())
    });
    again.await;
    let code = outbox.code(email, 1).await;
    let (status, body) = api
        .post(
            "/v1/auth/register",
            None,
            credentials(email, PASSWORD, Some(&code)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_ne!(body["user"]["id"], json!(alice_id));

    // Root is not an account to delete.
    let root = sign_in_root(&api).await;
    let (status, body) = delete(&root, json!({ "password": ROOT_PASSWORD })).await;
    assert_eq!(
        (status, body),
        (StatusCode::FORBIDDEN, refusal("not_allowed"))
    );

    api.shutdown().await;
}

#[tokio::test]
async fn a_code_is_mailed_in_the_language_it_was_asked_in() {
    let (api, outbox, _node, _dir) = start().await;
    let email = "alice@example.com";

    // Asked from a page in French.
    let request = Request::builder()
        .method(Method::POST)
        .uri("/v1/auth/register")
        .header(CONTENT_TYPE, "application/json")
        .header(ACCEPT_LANGUAGE, "fr-FR,fr;q=0.9,en;q=0.8")
        .body(Body::from(credentials(email, PASSWORD, None).to_string()))
        .unwrap();
    let (status, _, _) = api.send(request).await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let code = outbox.code(email, 0).await;
    assert_eq!(outbox.mails_to(email)[0].language.as_deref(), Some("fr"));
    let (status, body) = api
        .post(
            "/v1/auth/register",
            None,
            credentials(email, PASSWORD, Some(&code)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");

    // The next one, asked in no language, is not mailed in the last one's.
    let (status, _) = api
        .post("/v1/auth/password-reset", None, json!({ "email": email }))
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    outbox.code(email, 1).await;
    assert_eq!(outbox.mails_to(email)[1].language.as_deref(), Some("en"));

    api.shutdown().await;
}

#[tokio::test]
async fn a_forgotten_password_is_reset_with_a_code() {
    let (api, outbox, _node, _dir) = start().await;
    let email = "alice@example.com";
    let (old, user_id) = register(&api, &outbox, email).await;

    // An address nobody registered is answered the same, and mailed nothing.
    let (status, body) = api
        .post(
            "/v1/auth/password-reset",
            None,
            json!({ "email": "nobody@example.com" }),
        )
        .await;
    assert_eq!(
        (status, body),
        (StatusCode::ACCEPTED, json!({ "status": "code_sent" }))
    );

    let (status, _) = api
        .post("/v1/auth/password-reset", None, json!({ "email": email }))
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let code = outbox.code(email, 1).await;
    assert!(outbox.mails_to("nobody@example.com").is_empty());

    let new_password = "another long password";
    let (status, body) = api
        .post(
            "/v1/auth/password-reset",
            None,
            json!({ "email": email, "code": code }),
        )
        .await;
    assert_eq!(
        (status, body),
        (StatusCode::UNPROCESSABLE_ENTITY, refusal("invalid_request"))
    );
    let (status, body) = api
        .post(
            "/v1/auth/password-reset",
            None,
            json!({ "email": email, "code": code, "password": new_password }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    assert_eq!(body["user"]["id"], user_id.as_str());
    let new = body["token"].as_str().unwrap();

    // Whoever held the old password is out; the session of the reset stays.
    let (status, _) = api.get("/v1/account", Some(&old)).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = api.get("/v1/account", Some(new)).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = api
        .post(
            "/v1/auth/sign-in",
            None,
            credentials(email, new_password, None),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);

    api.shutdown().await;
}

#[tokio::test]
async fn an_address_the_server_refuses_may_ask_again_at_once() {
    let (api, outbox, node, _dir) = start().await;
    let email = "alice@example.com";

    outbox.refuse_with(Some(MailError::Undeliverable("no such mailbox".to_owned())));
    let (status, _) = api
        .post(
            "/v1/auth/register",
            None,
            credentials(email, PASSWORD, None),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let identity = api.state.identity();
    eventually("the refusal to be recorded", || async {
        identity
            .load_email_challenge(email)
            .await
            .unwrap()
            .filter(|challenge| challenge.mail.is_undeliverable())
    })
    .await;

    // No minute to wait: the server took nothing.
    outbox.refuse_with(None);
    let (_token, _id) = register(&api, &outbox, email).await;
    assert_eq!(outbox.mails_to(email).len(), 1);

    api.shutdown().await;
    drop(node);
}

#[tokio::test]
async fn a_session_in_use_is_extended() {
    let (node, _dir) = TestNode::alone().await;
    let outbox = Arc::new(Outbox::default());
    // Six seconds of lifetime: extended once less than three are left.
    let api = Api::over(&node, "api-0", outbox.clone(), 6).await;
    let (token, _) = register(&api, &outbox, "alice@example.com").await;

    let (_, me) = api.get("/v1/account", Some(&token)).await;
    let expires_at = me["expires_at"].as_u64().unwrap();
    tokio::time::sleep(Duration::from_secs(4)).await;
    let (status, me) = api.get("/v1/account", Some(&token)).await;
    assert_eq!(status, StatusCode::OK, "{me}");
    assert!(me["expires_at"].as_u64().unwrap() > expires_at, "{me}");

    // Left alone for its whole lifetime, it signs nobody in.
    tokio::time::sleep(Duration::from_secs(7)).await;
    let (status, body) = api.get("/v1/account", Some(&token)).await;
    assert_eq!(
        (status, body),
        (StatusCode::UNAUTHORIZED, refusal("signed_out"))
    );

    api.shutdown().await;
}

#[tokio::test]
async fn an_address_tries_only_so_many_passwords() {
    let (api, _outbox, _node, _dir) = start().await;

    let mut last = StatusCode::OK;
    for _ in 0..11 {
        (last, _) = api
            .post(
                "/v1/auth/sign-in",
                None,
                credentials(ROOT_EMAIL, "not root's password", None),
            )
            .await;
    }
    assert_eq!(last, StatusCode::TOO_MANY_REQUESTS);
    // The right one is not looked at either.
    let (status, body) = api
        .post(
            "/v1/auth/sign-in",
            None,
            credentials(ROOT_EMAIL, ROOT_PASSWORD, None),
        )
        .await;
    assert_eq!(
        (status, body),
        (StatusCode::TOO_MANY_REQUESTS, refusal("too_many_sign_ins"))
    );

    api.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_cluster_mails_a_code_once_and_every_node_knows_the_session() {
    let cluster = TestCluster::start(3).await;
    let outbox = Arc::new(Outbox::default());
    let mut apis = Vec::new();
    for (id, node) in cluster.nodes.iter().enumerate() {
        apis.push(Api::over(node, &format!("api-{id}"), outbox.clone(), 3600).await);
    }
    let email = "alice@example.com";

    // Asked of one node, finished on another, used on the third.
    let (status, _) = apis[0]
        .post(
            "/v1/auth/register",
            None,
            credentials(email, PASSWORD, None),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let code = outbox.code(email, 0).await;
    let (status, body) = apis[1]
        .post(
            "/v1/auth/register",
            None,
            credentials(email, PASSWORD, Some(&code)),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{body}");
    let token = body["token"].as_str().unwrap();
    let (status, me) = apis[2].get("/v1/account", Some(token)).await;
    assert_eq!(status, StatusCode::OK, "{me}");
    assert_eq!(me["user"]["email"], email);

    // Every node saw the code issued; one of them mailed it.
    let identity = apis[2].state.identity();
    eventually("the mail to be recorded as sent", || async {
        identity
            .load_email_challenge(email)
            .await
            .unwrap()
            .filter(|challenge| challenge.mail.is_settled())
    })
    .await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(outbox.mails_to(email).len(), 1);

    for api in apis {
        api.shutdown().await;
    }
    cluster.shutdown().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_node_says_who_asks_without_a_round_of_the_cluster() {
    let mut cluster = TestCluster::start(3).await;
    let outbox = Arc::new(Outbox::default());
    let mut apis = Vec::new();
    for (id, node) in cluster.nodes.iter().enumerate() {
        apis.push(Api::over(node, &format!("api-{id}"), outbox.clone(), 3600).await);
    }
    let email = "alice@example.com";

    // Signed in on a node, known at once to another that did not apply the
    // session yet: what it does not hold, it asks of the cluster.
    let (token, _) = register(&apis[1], &outbox, email).await;
    let (status, me) = apis[0].get("/v1/account", Some(&token)).await;
    assert_eq!(status, StatusCode::OK, "{me}");
    let hash = token_hash(&token);
    let held = Command::new(apis[0].state.reads(), apis[0].state.auth.codes.clone());
    eventually("node 0 to hold the session", || async {
        held.resolve_session(&hash, 0).await.unwrap()
    })
    .await;

    // The other nodes gone, the cluster answers nothing: a read through it
    // fails, and the node still says who asks, from its own file.
    for api in apis.split_off(1) {
        api.shutdown().await;
    }
    for node in cluster.nodes.split_off(1) {
        node.cluster.shutdown().await;
    }
    let asked = apis[0].state.identity().load_session(&hash).await;
    assert!(asked.is_err(), "the cluster answered: {asked:?}");
    let (status, me) = apis[0].get("/v1/account", Some(&token)).await;
    assert_eq!(status, StatusCode::OK, "{me}");
    assert_eq!(me["user"]["email"], email);
    // So are the reads that decide nothing.
    let (status, settings) = apis[0].get("/v1/settings", Some(&token)).await;
    assert_eq!(status, StatusCode::OK, "{settings}");

    for api in apis {
        api.shutdown().await;
    }
    cluster.shutdown().await;
}
