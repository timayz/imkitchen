use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use axum::Router;
use axum::extract::Request;
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use tokio::net::TcpListener;
use tower_http::compression::CompressionLayer;
use tower_http::trace::TraceLayer;
use utoipa::OpenApi;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::account::SignInAttempts;
use crate::auth::Auth;
use crate::cluster::{Cluster, Executor};
use crate::config::Timeouts;
use crate::db::Db;
use crate::error::{ApiError, TIMED_OUT, method_not_allowed, not_found};
use crate::health::{__path_health, __path_ready, health, ready};
use crate::images::Images;
use crate::locale::localize;
use crate::openapi::{self, Document, VERSION};
use crate::recipes::Pages;

#[derive(Clone)]
pub struct AppState {
    /// This node of the cluster, for what it says about itself.
    pub cluster: Arc<Cluster>,
    /// The event store: writes go through the cluster, reads come from this
    /// node's file. With peers, a read of one aggregate first waits for
    /// every write the cluster committed before it, a round of the cluster:
    /// what a command decides on. What decides nothing reads through
    /// [`AppState::reads`].
    pub executor: Executor,
    /// The read models of this node: what the lists are read from.
    pub db: Db,
    pub auth: Arc<Auth>,
    /// The password sign-ins tried on this node, per address.
    pub sign_ins: Arc<SignInAttempts>,
    /// The pages of the web recipes are imported from.
    pub pages: Arc<dyn Pages>,
    /// The files of the recipes' pictures, on this node and the others.
    pub images: Arc<Images>,
}

impl AppState {
    /// The event store as this node holds it, for the reads that decide
    /// nothing: an aggregate is read from the node's file as it stands,
    /// without a round of the cluster. It may be a moment behind a write
    /// another node just took; what is written through it goes through the
    /// cluster all the same.
    pub fn reads(&self) -> Executor {
        self.executor.local_reads()
    }
}

/// Every route of the api: the probes of the node, then the commands and
/// reads under their version, each described in the document served next to
/// them (see `api/README.md` for what they all follow).
///
/// A request not answered within `request_timeout` is ended. Answers go out
/// compressed (gzip or brotli) to who accepts it, the pictures excepted:
/// they are WebP already.
pub fn router(state: AppState, request_timeout: Duration) -> Router {
    let (routes, mut document) = OpenApiRouter::with_openapi(Document::openapi())
        .routes(routes!(health))
        .routes(routes!(ready))
        .nest(
            VERSION,
            OpenApiRouter::new()
                .merge(crate::account::routes())
                .merge(crate::admin::routes())
                .merge(crate::recipes::routes())
                .merge(crate::plats::routes())
                .merge(crate::settings::routes())
                .merge(crate::list::routes())
                .merge(crate::groceries::routes())
                .merge(crate::tutorial::routes())
                .merge(crate::contact::routes())
                .merge(crate::images::routes()),
        )
        .split_for_parts();
    openapi::describe_refusals(&mut document);

    routes
        .merge(openapi::routes(document))
        .fallback(not_found)
        .method_not_allowed_fallback(method_not_allowed)
        // Under `localize`, which words the refusal of a request ended.
        .layer(axum::middleware::from_fn(
            move |request: Request, next: Next| end_late(request_timeout, request, next),
        ))
        .layer(axum::middleware::from_fn(localize))
        .layer(CompressionLayer::new())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

/// Ends a request that is not answered within `timeout`: whatever it was
/// waiting for (a body that does not come, a store that does not answer) is
/// dropped, and with it the slots and the memory it held.
async fn end_late(timeout: Duration, request: Request, next: Next) -> Response {
    match tokio::time::timeout(timeout, next.run(request)).await {
        Ok(response) => response,
        Err(_) => {
            tracing::warn!(
                "a request was not answered within {}s, ended",
                timeout.as_secs()
            );
            ApiError::refused(StatusCode::SERVICE_UNAVAILABLE, TIMED_OUT).into_response()
        }
    }
}

/// Serves until `shutdown` resolves, then stops accepting connections and
/// gives the requests in flight `timeouts.shutdown` to finish.
pub async fn serve(
    listener: TcpListener,
    state: AppState,
    timeouts: Timeouts,
    shutdown: impl Future<Output = ()> + Send + 'static,
) -> Result<()> {
    let shutdown_timeout = timeouts.shutdown;
    let (stopping_tx, stopping_rx) = tokio::sync::oneshot::channel::<()>();
    let router = router(state, timeouts.request);
    let server = axum::serve(listener, router).with_graceful_shutdown(async move {
        shutdown.await;
        tracing::info!("shutting down");
        let _ = stopping_tx.send(());
    });

    tokio::select! {
        served = server => served?,
        _ = async {
            let _ = stopping_rx.await;
            tokio::time::sleep(shutdown_timeout).await;
        } => {
            tracing::warn!(
                "requests still in flight after {}s, exiting anyway",
                shutdown_timeout.as_secs()
            );
        }
    }

    Ok(())
}

/// Resolves on Ctrl+C or SIGTERM.
pub async fn shutdown_signal() {
    let ctrl_c = async {
        tokio::signal::ctrl_c()
            .await
            .expect("failed to listen for Ctrl+C");
    };

    #[cfg(unix)]
    let terminate = async {
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("failed to listen for SIGTERM")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}
