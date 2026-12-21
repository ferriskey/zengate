use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Body;
use axum::extract::Extension;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use bytes::Bytes;
use cedar_policy::Entities;
use http::{Request, StatusCode};
use http_body_util::BodyExt;
use tower::ServiceExt;
use zengate_axum::types::{Action, Decision, EvaluationRequest, PdpIdentifier, Resource, Subject};
use zengate_axum::{DecisionPoint, Denial, Local, PepLayer, RequestView};
use zengate_cedar::CedarPdp;
use zengate_client::{Client, Transport, TransportError};
use zengate_pdp::PdpRouter;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[derive(Debug)]
struct Down;

impl std::fmt::Display for Down {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("pdp down")
    }
}

impl std::error::Error for Down {}

#[derive(Clone, Default)]
struct Recorder {
    seen: Arc<Mutex<Vec<EvaluationRequest>>>,
    fail: bool,
}

impl Recorder {
    fn failing() -> Self {
        Self {
            fail: true,
            ..Self::default()
        }
    }

    fn seen(&self) -> Vec<EvaluationRequest> {
        self.seen
            .lock()
            .map(|seen| seen.clone())
            .unwrap_or_default()
    }
}

impl DecisionPoint for Recorder {
    type Error = Down;

    async fn decide(&self, request: &EvaluationRequest) -> Result<Decision, Down> {
        if let Ok(mut seen) = self.seen.lock() {
            seen.push(request.clone());
        }
        if self.fail {
            return Err(Down);
        }
        Ok(if request.resource.id == "1" {
            Decision::permit()
        } else {
            Decision::deny()
        })
    }
}

fn by_header(view: &RequestView<'_>) -> Option<EvaluationRequest> {
    let user = view.headers().get("x-user")?.to_str().ok()?;
    Some(EvaluationRequest::new(
        Subject::new("user", user),
        Action::new(view.method().as_str()),
        Resource::new("doc", view.param("id")?),
    ))
}

async fn show(Extension(decision): Extension<Decision>) -> impl IntoResponse {
    format!("decision={}", decision.decision)
}

fn app<D: DecisionPoint>(
    layer: PepLayer<D, fn(&RequestView<'_>) -> Option<EvaluationRequest>>,
) -> Router {
    Router::new()
        .route("/docs/{id}", get(show))
        .route_layer(layer)
}

fn mapper() -> fn(&RequestView<'_>) -> Option<EvaluationRequest> {
    by_header
}

async fn send(
    router: Router,
    path: &str,
    user: Option<&str>,
) -> Result<(StatusCode, String), Box<dyn std::error::Error>> {
    let mut request = Request::get(path);
    if let Some(user) = user {
        request = request.header("x-user", user);
    }
    let response = router.oneshot(request.body(Body::empty())?).await?;
    let status = response.status();
    let body = response.into_body().collect().await?.to_bytes();
    Ok((status, String::from_utf8(body.to_vec())?))
}

#[tokio::test]
async fn permit_reaches_the_handler_with_the_decision() -> TestResult {
    let recorder = Recorder::default();
    let router = app(PepLayer::new(recorder.clone(), mapper()));
    let (status, body) = send(router, "/docs/1", Some("alice")).await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, "decision=true");
    let seen = recorder.seen();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].subject, Subject::new("user", "alice"));
    assert_eq!(seen[0].action, Action::new("GET"));
    assert_eq!(seen[0].resource, Resource::new("doc", "1"));
    Ok(())
}

#[tokio::test]
async fn deny_is_forbidden_and_skips_the_handler() -> TestResult {
    let calls = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&calls);
    let router = Router::new()
        .route(
            "/docs/{id}",
            get(move || {
                counter.fetch_add(1, Ordering::SeqCst);
                async { "reached" }
            }),
        )
        .route_layer(PepLayer::new(Recorder::default(), mapper()));
    let (status, body) = send(router, "/docs/2", Some("alice")).await?;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(body, "");
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    Ok(())
}

#[tokio::test]
async fn unmapped_request_is_forbidden_without_calling_the_pdp() -> TestResult {
    let recorder = Recorder::default();
    let router = app(PepLayer::new(recorder.clone(), mapper()));
    let (status, _) = send(router, "/docs/1", None).await?;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(recorder.seen().is_empty());
    Ok(())
}

#[tokio::test]
async fn pdp_error_fails_closed() -> TestResult {
    let router = app(PepLayer::new(Recorder::failing(), mapper()));
    let (status, _) = send(router, "/docs/1", Some("alice")).await?;
    assert_eq!(status, StatusCode::FORBIDDEN);
    Ok(())
}

fn unavailable(denial: Denial) -> Response {
    match denial {
        Denial::Failed => StatusCode::SERVICE_UNAVAILABLE.into_response(),
        Denial::Unmapped => StatusCode::UNAUTHORIZED.into_response(),
        Denial::Denied => StatusCode::FORBIDDEN.into_response(),
    }
}

#[tokio::test]
async fn denial_response_is_configurable() -> TestResult {
    let failing = app(PepLayer::new(Recorder::failing(), mapper()).on_denial(unavailable));
    assert_eq!(
        send(failing, "/docs/1", Some("alice")).await?.0,
        StatusCode::SERVICE_UNAVAILABLE
    );
    let unmapped = app(PepLayer::new(Recorder::default(), mapper()).on_denial(unavailable));
    assert_eq!(
        send(unmapped, "/docs/1", None).await?.0,
        StatusCode::UNAUTHORIZED
    );
    let denied = app(PepLayer::new(Recorder::default(), mapper()).on_denial(unavailable));
    assert_eq!(
        send(denied, "/docs/2", Some("alice")).await?.0,
        StatusCode::FORBIDDEN
    );
    Ok(())
}

#[tokio::test]
async fn closure_mapper_sees_the_matched_path() -> TestResult {
    let recorder = Recorder::default();
    let layer = PepLayer::new(recorder.clone(), |view: &RequestView<'_>| {
        Some(EvaluationRequest::new(
            Subject::new("user", "alice"),
            Action::new(view.matched_path()?),
            Resource::new("doc", view.param("id")?),
        ))
    });
    let router = Router::new()
        .route("/docs/{id}", get(show))
        .route_layer(layer);
    let (status, _) = send(router, "/docs/1", None).await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(recorder.seen()[0].action, Action::new("/docs/{id}"));
    Ok(())
}

const POLICY: &str =
    r#"permit(principal == user::"alice", action == Action::"GET", resource == doc::"1");"#;

fn cedar() -> Result<CedarPdp, Box<dyn std::error::Error>> {
    Ok(CedarPdp::new(POLICY.parse()?, Entities::empty()))
}

#[tokio::test]
async fn local_cedar_pdp_enforces_policies() -> TestResult {
    let router = app(PepLayer::new(Local(cedar()?), mapper()));
    assert_eq!(
        send(router.clone(), "/docs/1", Some("alice")).await?.0,
        StatusCode::OK
    );
    assert_eq!(
        send(router.clone(), "/docs/1", Some("bob")).await?.0,
        StatusCode::FORBIDDEN
    );
    assert_eq!(
        send(router, "/docs/2", Some("alice")).await?.0,
        StatusCode::FORBIDDEN
    );
    Ok(())
}

struct RouterTransport(Router);

impl Transport for RouterTransport {
    async fn send(
        &self,
        request: Request<Bytes>,
        _: usize,
    ) -> Result<http::Response<Bytes>, TransportError> {
        let response = self
            .0
            .clone()
            .oneshot(request.map(Body::from))
            .await
            .map_err(TransportError::new)?;
        let (parts, body) = response.into_parts();
        let body = body
            .collect()
            .await
            .map_err(TransportError::new)?
            .to_bytes();
        Ok(http::Response::from_parts(parts, body))
    }
}

#[tokio::test]
async fn remote_pdp_through_the_client_enforces_policies() -> TestResult {
    let identifier = PdpIdentifier::parse("https://pdp.example.com")?;
    let pdp = PdpRouter::new(cedar()?, identifier.clone()).build();
    let client = Client::new(RouterTransport(pdp), identifier);
    let router = app(PepLayer::new(client, mapper()));
    assert_eq!(
        send(router.clone(), "/docs/1", Some("alice")).await?.0,
        StatusCode::OK
    );
    assert_eq!(
        send(router, "/docs/1", Some("bob")).await?.0,
        StatusCode::FORBIDDEN
    );
    Ok(())
}

#[tokio::test]
async fn unreachable_remote_pdp_fails_closed() -> TestResult {
    let identifier = PdpIdentifier::parse("https://pdp.example.com")?;
    let client = Client::new(RouterTransport(Router::new()), identifier);
    let router = app(PepLayer::new(client, mapper()));
    assert_eq!(
        send(router, "/docs/1", Some("alice")).await?.0,
        StatusCode::FORBIDDEN
    );
    Ok(())
}
