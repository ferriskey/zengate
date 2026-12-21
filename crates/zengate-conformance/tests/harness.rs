use std::convert::Infallible;

use axum::Router;
use axum::body::Body;
use axum::extract::Request as AxumRequest;
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response as AxumResponse};
use axum::routing::{get, post};
use bytes::Bytes;
use cedar_policy::Entities;
use http::{Request, Response};
use http_body_util::BodyExt;
use serde_json::json;
use tower::ServiceExt;
use zengate_cedar::CedarPdp;
use zengate_client::{BearerToken, Transport, TransportError};
use zengate_conformance::harness::{Harness, Level, Options, Outcome, Report, well_known_url};
use zengate_pdp::types::{
    Action, ActionSearchRequest, Decision, EvaluationRef, PdpIdentifier, Resource,
    ResourceSearchRequest, SearchResponse, Subject, SubjectSearchRequest,
};
use zengate_pdp::{ActionSearch, Pdp, PdpRouter, ResourceSearch, SubjectSearch};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const PDP: &str = "https://pdp.example.com";

struct RouterTransport(Router);

#[derive(Debug)]
struct RouterFailed;

impl std::fmt::Display for RouterFailed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("router failed")
    }
}

impl std::error::Error for RouterFailed {}

impl Transport for RouterTransport {
    async fn send(
        &self,
        request: Request<Bytes>,
        _: usize,
    ) -> Result<Response<Bytes>, TransportError> {
        let response = self
            .0
            .clone()
            .oneshot(request.map(Body::from))
            .await
            .map_err(|_| TransportError::new(RouterFailed))?;
        let (parts, body) = response.into_parts();
        let body = body
            .collect()
            .await
            .map_err(|_| TransportError::new(RouterFailed))?
            .to_bytes();
        Ok(Response::from_parts(parts, body))
    }
}

struct Library;

impl Pdp for Library {
    type Error = Infallible;

    async fn evaluate(&self, request: EvaluationRef<'_>) -> Result<Decision, Infallible> {
        Ok(if request.subject.id == "alice@example.com" {
            Decision::permit()
        } else {
            Decision::deny()
        })
    }
}

impl SubjectSearch for Library {
    async fn search_subjects(
        &self,
        _: &SubjectSearchRequest,
    ) -> Result<SearchResponse<Subject>, Infallible> {
        Ok(SearchResponse::new(vec![Subject::new(
            "user",
            "alice@example.com",
        )]))
    }
}

impl ResourceSearch for Library {
    async fn search_resources(
        &self,
        _: &ResourceSearchRequest,
    ) -> Result<SearchResponse<Resource>, Infallible> {
        Ok(SearchResponse::new(vec![Resource::new("account", "123")]))
    }
}

impl ActionSearch for Library {
    async fn search_actions(
        &self,
        _: &ActionSearchRequest,
    ) -> Result<SearchResponse<Action>, Infallible> {
        Ok(SearchResponse::new(vec![Action::new("can_read")]))
    }
}

fn identifier() -> PdpIdentifier {
    PdpIdentifier::parse(PDP).unwrap_or_else(|error| panic!("{error}"))
}

async fn run(router: Router, token: Option<&str>) -> Result<Report, Box<dyn std::error::Error>> {
    let mut options = Options::new()?;
    options.token = token.map(BearerToken::new);
    Ok(Harness::new(RouterTransport(router), PDP, options)
        .run()
        .await)
}

fn outcome<'a>(report: &'a Report, id: &str) -> &'a Outcome {
    report
        .check(id)
        .map(|check| &check.outcome)
        .unwrap_or_else(|| panic!("missing check {id}"))
}

#[tokio::test]
async fn zengate_pdp_with_every_api_passes_every_check() -> TestResult {
    let router = PdpRouter::new(Library, identifier())
        .subject_search()
        .resource_search()
        .action_search()
        .build();
    let report = run(router, None).await?;
    let not_passed: Vec<_> = report
        .checks
        .iter()
        .filter(|check| check.outcome != Outcome::Pass && check.id != "auth.unauthenticated")
        .collect();
    assert!(not_passed.is_empty(), "{report}");
    assert!(report.is_conformant());
    assert!(matches!(
        outcome(&report, "auth.unauthenticated"),
        Outcome::Skip(_)
    ));
    assert_eq!(report.checks.len(), 17);
    Ok(())
}

#[tokio::test]
async fn cedar_pdp_is_conformant_and_skips_search() -> TestResult {
    let policies = r#"permit(principal == user::"alice@example.com", action == Action::"can_read", resource == account::"123");"#;
    let pdp = CedarPdp::new(policies.parse()?, Entities::empty());
    let report = run(PdpRouter::new(pdp, identifier()).build(), None).await?;
    assert!(report.is_conformant(), "{report}");
    assert_eq!(
        outcome(&report, "evaluation.unknown_subject_denied"),
        &Outcome::Pass
    );
    for id in ["search.subject", "search.resource", "search.action"] {
        assert!(matches!(outcome(&report, id), Outcome::Skip(_)), "{id}");
    }
    Ok(())
}

async fn require_token(request: AxumRequest, next: Next) -> AxumResponse {
    let authorized = request
        .headers()
        .get("authorization")
        .is_some_and(|value| value == "Bearer good");
    let public = request.uri().path().starts_with("/.well-known/");
    if authorized || public {
        next.run(request).await
    } else {
        StatusCode::UNAUTHORIZED.into_response()
    }
}

#[tokio::test]
async fn protected_pdp_answers_401_without_token() -> TestResult {
    let router = PdpRouter::new(Library, identifier())
        .build()
        .layer(middleware::from_fn(require_token));
    let report = run(router, Some("good")).await?;
    assert_eq!(outcome(&report, "auth.unauthenticated"), &Outcome::Pass);
    assert!(report.is_conformant(), "{report}");
    Ok(())
}

#[tokio::test]
async fn open_pdp_fails_the_401_check_when_a_token_is_given() -> TestResult {
    let report = run(PdpRouter::new(Library, identifier()).build(), Some("good")).await?;
    assert!(matches!(
        outcome(&report, "auth.unauthenticated"),
        Outcome::Fail(_)
    ));
    assert!(!report.is_conformant());
    Ok(())
}

#[tokio::test]
async fn non_conformant_pdp_is_reported() -> TestResult {
    let broken = Router::new()
        .route(
            "/access/v1/evaluation",
            post(|| async { axum::Json(json!({ "allowed": true })) }),
        )
        .route(
            "/access/v1/evaluations",
            post(|| async { axum::Json(json!({ "evaluations": [{ "decision": true }] })) }),
        );
    let report = run(broken, None).await?;
    for id in [
        "evaluation.decision",
        "evaluation.request_id",
        "evaluation.missing_field",
        "evaluation.malformed_json",
        "evaluation.unknown_members",
    ] {
        assert!(
            matches!(outcome(&report, id), Outcome::Fail(_)),
            "{id}: {report}"
        );
    }
    for id in ["evaluations.count", "evaluations.single"] {
        assert!(
            matches!(outcome(&report, id), Outcome::Skip(_)),
            "{id}: {report}"
        );
    }
    assert!(matches!(
        outcome(&report, "metadata.discovery"),
        Outcome::Fail(_)
    ));
    assert!(matches!(
        outcome(&report, "metadata.identifier"),
        Outcome::Skip(_)
    ));
    assert!(!report.is_conformant());
    Ok(())
}

#[tokio::test]
async fn broken_evaluations_endpoint_is_reported() -> TestResult {
    let metadata = json!({
        "policy_decision_point": PDP,
        "access_evaluation_endpoint": format!("{PDP}/access/v1/evaluation"),
        "access_evaluations_endpoint": format!("{PDP}/access/v1/evaluations")
    });
    let evaluation = PdpRouter::new(Library, identifier()).build();
    let router = Router::new()
        .route(
            "/.well-known/authzen-configuration",
            get(move || {
                let metadata = metadata.clone();
                async move { axum::Json(metadata) }
            }),
        )
        .route(
            "/access/v1/evaluations",
            post(|| async { axum::Json(json!({ "evaluations": [{ "decision": true }] })) }),
        )
        .fallback_service(evaluation);
    let report = run(router, None).await?;
    for id in ["evaluations.count", "evaluations.short_circuit"] {
        assert!(
            matches!(outcome(&report, id), Outcome::Fail(_)),
            "{id}: {report}"
        );
    }
    assert!(!report.is_conformant());
    Ok(())
}

#[tokio::test]
async fn metadata_for_another_identifier_fails() -> TestResult {
    let metadata = json!({
        "policy_decision_point": "https://elsewhere.example.com",
        "access_evaluation_endpoint": "http://pdp.example.com/access/v1/evaluation"
    });
    let router = Router::new().route(
        "/.well-known/authzen-configuration",
        get(move || {
            let metadata = metadata.clone();
            async move { axum::Json(metadata) }
        }),
    );
    let report = run(router, None).await?;
    assert!(matches!(
        outcome(&report, "metadata.identifier"),
        Outcome::Fail(_)
    ));
    assert!(matches!(
        outcome(&report, "transport.https"),
        Outcome::Fail(_)
    ));
    assert!(matches!(
        outcome(&report, "evaluations.count"),
        Outcome::Skip(_)
    ));
    Ok(())
}

#[test]
fn levels_and_report_text() -> TestResult {
    let url = well_known_url("http://localhost:3333/realms/acme/authzen")?;
    assert_eq!(
        url.as_str(),
        "http://localhost:3333/.well-known/authzen-configuration/realms/acme/authzen"
    );
    assert_ne!(Level::Must, Level::Should);
    Ok(())
}
