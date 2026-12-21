use axum::Router;
use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, Method, Request, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Map, Value, json};
use tower::ServiceExt;
use zengate_conformance::spec;
use zengate_pdp::types::{
    Action, ActionSearchRequest, Decision, EvaluationRef, PdpIdentifier, Resource,
    ResourceSearchRequest, SearchResponse, Subject, SubjectSearchRequest,
};
use zengate_pdp::{
    ActionSearch, ErrorKind, Limits, Pdp, PdpError, PdpRouter, ResourceSearch, SubjectSearch,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[derive(Debug, thiserror::Error)]
enum LibraryError {
    #[error("unknown resource type {0}")]
    UnknownType(String),
    #[error("database password is hunter2")]
    Backend,
}

impl PdpError for LibraryError {
    fn kind(&self) -> ErrorKind {
        match self {
            Self::UnknownType(_) => ErrorKind::BadRequest,
            Self::Backend => ErrorKind::Internal,
        }
    }
}

struct Library;

fn context(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(map) => map,
        _ => Map::new(),
    }
}

impl Pdp for Library {
    type Error = LibraryError;

    async fn evaluate(&self, request: EvaluationRef<'_>) -> Result<Decision, LibraryError> {
        let resource = request.resource;
        match (
            resource.kind.as_str(),
            resource.id.as_str(),
            request.action.name.as_str(),
        ) {
            ("planet", _, _) => Err(LibraryError::UnknownType(resource.kind.clone())),
            (_, "broken", _) => Err(LibraryError::Backend),
            ("document", "subject-search.md", _) => Ok(Decision::deny().with_context(context(
                json!({ "error": { "status": 404, "message": "Resource not found" } }),
            ))),
            ("document", "resource-search.md", "can_edit") => Ok(Decision::deny().with_context(
                context(json!({ "reason": "Subject is a viewer of the resource" })),
            )),
            ("document", "1" | "3" | "boxcarring.md" | "resource-search.md", _)
            | ("account", "123", "can_read")
            | ("todo", "1", "can_read") => Ok(Decision::permit()),
            _ => Ok(Decision::deny()),
        }
    }
}

fn example<T: serde::de::DeserializeOwned>(example: spec::Example) -> Result<T, LibraryError> {
    serde_json::from_str(example.json).map_err(|_| LibraryError::Backend)
}

impl SubjectSearch for Library {
    async fn search_subjects(
        &self,
        _: &SubjectSearchRequest,
    ) -> Result<SearchResponse<Subject>, LibraryError> {
        example(spec::S8_4_2_FIG21_SUBJECT_SEARCH_RESPONSE)
    }
}

impl ResourceSearch for Library {
    async fn search_resources(
        &self,
        request: &ResourceSearchRequest,
    ) -> Result<SearchResponse<Resource>, LibraryError> {
        let token = request.page.as_ref().and_then(|page| page.token.as_deref());
        match token {
            None => example(spec::S8_2_3_FIG16_SEARCH_RESPONSE_PAGE_1),
            Some("a3M9NDU2O3N6PTI=") => example(spec::S8_2_3_FIG18_SEARCH_RESPONSE_PAGE_LAST),
            Some(other) => Err(LibraryError::UnknownType(other.to_owned())),
        }
    }
}

impl ActionSearch for Library {
    async fn search_actions(
        &self,
        _: &ActionSearchRequest,
    ) -> Result<SearchResponse<Action>, LibraryError> {
        example(spec::S8_6_2_FIG25_ACTION_SEARCH_RESPONSE)
    }
}

fn identifier(value: &str) -> PdpIdentifier {
    PdpIdentifier::parse(value).unwrap_or_else(|error| panic!("{error}"))
}

fn full_router() -> Router {
    PdpRouter::new(Library, identifier("https://pdp.example.com"))
        .subject_search()
        .resource_search()
        .action_search()
        .build()
}

struct Reply {
    status: StatusCode,
    headers: HeaderMap,
    body: Bytes,
}

impl Reply {
    fn json(&self) -> Result<Value, serde_json::Error> {
        serde_json::from_slice(&self.body)
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

async fn send(router: Router, request: Request<Body>) -> Result<Reply, Box<dyn std::error::Error>> {
    let response = router.oneshot(request).await?;
    let status = response.status();
    let headers = response.headers().clone();
    let body = response.into_body().collect().await?.to_bytes();
    Ok(Reply {
        status,
        headers,
        body,
    })
}

async fn post(router: Router, path: &str, body: &str) -> Result<Reply, Box<dyn std::error::Error>> {
    let request = Request::builder()
        .method(Method::POST)
        .uri(path)
        .header("content-type", "application/json")
        .body(Body::from(body.to_owned()))?;
    send(router, request).await
}

fn spec_json(example: spec::Example) -> Result<Value, serde_json::Error> {
    serde_json::from_str(example.json)
}

#[tokio::test]
async fn evaluation_example_is_permitted() -> TestResult {
    let reply = post(
        full_router(),
        "/access/v1/evaluation",
        spec::S6_1_1_FIG14_EVALUATION_REQUEST.json,
    )
    .await?;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.json()?, spec_json(spec::S5_5_FIG10_DECISION)?);
    Ok(())
}

#[tokio::test]
async fn https_binding_example_returns_decision_and_request_id() -> TestResult {
    let request = Request::builder()
        .method(Method::POST)
        .uri("/access/v1/evaluation")
        .header("content-type", "application/json")
        .header("x-request-id", "bfe9eb29-ab87-4ca3-be83-a1d5d8305716")
        .body(Body::from(spec::S10_1_4_FIG28_EVALUATION_REQUEST.json))?;
    let reply = send(full_router(), request).await?;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(
        reply.headers["x-request-id"],
        "bfe9eb29-ab87-4ca3-be83-a1d5d8305716"
    );
    assert_eq!(reply.headers["content-type"], "application/json");
    assert_eq!(
        reply.json()?,
        spec_json(spec::S10_1_4_FIG29_EVALUATION_RESPONSE)?
    );
    Ok(())
}

#[tokio::test]
async fn deny_is_http_200() -> TestResult {
    let body = json!({
        "subject": { "type": "user", "id": "alice@example.com" },
        "action": { "name": "can_read" },
        "resource": { "type": "document", "id": "2" }
    });
    let reply = post(full_router(), "/access/v1/evaluation", &body.to_string()).await?;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.json()?, json!({ "decision": false }));
    Ok(())
}

#[tokio::test]
async fn evaluations_https_binding_example_matches_the_spec_response() -> TestResult {
    let reply = post(
        full_router(),
        "/access/v1/evaluations",
        spec::S10_1_4_FIG30_EVALUATIONS_REQUEST.json,
    )
    .await?;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(
        reply.json()?,
        spec_json(spec::S10_1_4_FIG31_EVALUATIONS_RESPONSE)?
    );
    Ok(())
}

fn decisions(value: &Value) -> Vec<Option<bool>> {
    value["evaluations"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .map(|item| item["decision"].as_bool())
                .collect()
        })
        .unwrap_or_default()
}

#[tokio::test]
async fn evaluations_semantics_match_the_spec_examples() -> TestResult {
    let cases = [
        (
            spec::S7_1_2_1_1_EXECUTE_ALL_REQUEST,
            spec::S7_1_2_1_1_EXECUTE_ALL_RESPONSE,
        ),
        (
            spec::S7_1_2_1_1_DENY_ON_FIRST_DENY_REQUEST,
            spec::S7_1_2_1_1_DENY_ON_FIRST_DENY_RESPONSE,
        ),
        (
            spec::S7_1_2_1_1_PERMIT_ON_FIRST_PERMIT_REQUEST,
            spec::S7_1_2_1_1_PERMIT_ON_FIRST_PERMIT_RESPONSE,
        ),
    ];
    for (request, response) in cases {
        let reply = post(full_router(), "/access/v1/evaluations", request.json).await?;
        assert_eq!(reply.status, StatusCode::OK, "{}", request.name);
        assert_eq!(
            decisions(&reply.json()?),
            decisions(&spec_json(response)?),
            "{}",
            request.name
        );
    }
    Ok(())
}

#[tokio::test]
async fn evaluations_without_items_answer_as_a_single_evaluation() -> TestResult {
    let reply = post(
        full_router(),
        "/access/v1/evaluations",
        spec::S6_1_1_FIG14_EVALUATION_REQUEST.json,
    )
    .await?;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.json()?, json!({ "decision": true }));
    Ok(())
}

#[tokio::test]
async fn failing_item_is_a_deny_that_hides_the_internal_error() -> TestResult {
    let body = json!({
        "subject": { "type": "user", "id": "alice@example.com" },
        "action": { "name": "can_read" },
        "evaluations": [
            { "resource": { "type": "document", "id": "broken" } },
            { "resource": { "type": "planet", "id": "mars" } },
            { "resource": { "type": "document", "id": "1" } }
        ]
    });
    let reply = post(full_router(), "/access/v1/evaluations", &body.to_string()).await?;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(
        reply.json()?,
        json!({ "evaluations": [
            { "decision": false, "context": { "error": { "status": 500, "message": "internal error" } } },
            { "decision": false, "context": { "error": { "status": 400, "message": "unknown resource type planet" } } },
            { "decision": true }
        ] })
    );
    assert!(!reply.text().contains("hunter2"));
    Ok(())
}

#[tokio::test]
async fn failing_item_stops_deny_on_first_deny() -> TestResult {
    let body = json!({
        "subject": { "type": "user", "id": "alice@example.com" },
        "action": { "name": "can_read" },
        "options": { "evaluations_semantic": "deny_on_first_deny" },
        "evaluations": [
            { "resource": { "type": "document", "id": "1" } },
            { "resource": { "type": "document", "id": "broken" } },
            { "resource": { "type": "document", "id": "3" } }
        ]
    });
    let reply = post(full_router(), "/access/v1/evaluations", &body.to_string()).await?;
    assert_eq!(decisions(&reply.json()?), [Some(true), Some(false)]);
    Ok(())
}

#[tokio::test]
async fn item_without_action_is_a_bad_request() -> TestResult {
    let reply = post(
        full_router(),
        "/access/v1/evaluations",
        spec::S7_1_2_EVALUATIONS_REQUEST_OPTIONS.json,
    )
    .await?;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    Ok(())
}

#[tokio::test]
async fn unknown_semantic_is_a_bad_request() -> TestResult {
    let mut body = spec_json(spec::S7_1_2_1_1_EXECUTE_ALL_REQUEST)?;
    body["options"]["evaluations_semantic"] = json!("permit_all");
    let reply = post(full_router(), "/access/v1/evaluations", &body.to_string()).await?;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    Ok(())
}

#[tokio::test]
async fn missing_required_field_is_a_bad_request() -> TestResult {
    let body =
        json!({ "subject": { "type": "user", "id": "alice" }, "action": { "name": "read" } });
    let reply = post(full_router(), "/access/v1/evaluation", &body.to_string()).await?;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    Ok(())
}

#[tokio::test]
async fn missing_content_type_is_a_bad_request() -> TestResult {
    let request = Request::builder()
        .method(Method::POST)
        .uri("/access/v1/evaluation")
        .body(Body::from(spec::S6_1_1_FIG14_EVALUATION_REQUEST.json))?;
    let reply = send(full_router(), request).await?;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    Ok(())
}

#[tokio::test]
async fn pdp_internal_error_is_a_500_without_details() -> TestResult {
    let body = json!({
        "subject": { "type": "user", "id": "alice" },
        "action": { "name": "read" },
        "resource": { "type": "document", "id": "broken" }
    });
    let reply = post(full_router(), "/access/v1/evaluation", &body.to_string()).await?;
    assert_eq!(reply.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(reply.text(), "internal error");
    Ok(())
}

#[tokio::test]
async fn pdp_bad_request_error_is_a_400_with_its_message() -> TestResult {
    let body = json!({
        "subject": { "type": "user", "id": "alice" },
        "action": { "name": "read" },
        "resource": { "type": "planet", "id": "mars" }
    });
    let reply = post(full_router(), "/access/v1/evaluation", &body.to_string()).await?;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    assert_eq!(reply.text(), "unknown resource type planet");
    Ok(())
}

#[tokio::test]
async fn too_many_evaluations_is_a_bad_request() -> TestResult {
    let router = PdpRouter::new(Library, identifier("https://pdp.example.com"))
        .limits(Limits {
            max_evaluations: 2,
            ..Limits::default()
        })
        .build();
    let reply = post(
        router,
        "/access/v1/evaluations",
        spec::S7_1_2_1_1_EXECUTE_ALL_REQUEST.json,
    )
    .await?;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST);
    Ok(())
}

#[tokio::test]
async fn oversized_body_is_rejected() -> TestResult {
    let router = PdpRouter::new(Library, identifier("https://pdp.example.com"))
        .limits(Limits {
            max_body_bytes: 64,
            ..Limits::default()
        })
        .build();
    let reply = post(
        router,
        "/access/v1/evaluation",
        spec::S6_1_1_FIG14_EVALUATION_REQUEST.json,
    )
    .await?;
    assert_eq!(reply.status, StatusCode::PAYLOAD_TOO_LARGE);
    Ok(())
}

#[tokio::test]
async fn subject_search_example_matches_the_spec_response() -> TestResult {
    let reply = post(
        full_router(),
        "/access/v1/search/subject",
        spec::S8_4_2_FIG20_SUBJECT_SEARCH_REQUEST.json,
    )
    .await?;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(
        reply.json()?,
        spec_json(spec::S8_4_2_FIG21_SUBJECT_SEARCH_RESPONSE)?
    );
    Ok(())
}

#[tokio::test]
async fn resource_search_pages_match_the_spec_responses() -> TestResult {
    let first = post(
        full_router(),
        "/access/v1/search/resource",
        spec::S8_2_3_FIG15_SEARCH_REQUEST_PAGE_LIMIT.json,
    )
    .await?;
    assert_eq!(
        first.json()?,
        spec_json(spec::S8_2_3_FIG16_SEARCH_RESPONSE_PAGE_1)?
    );
    let last = post(
        full_router(),
        "/access/v1/search/resource",
        spec::S8_2_3_FIG17_SEARCH_REQUEST_PAGE_TOKEN.json,
    )
    .await?;
    assert_eq!(
        last.json()?,
        spec_json(spec::S8_2_3_FIG18_SEARCH_RESPONSE_PAGE_LAST)?
    );
    Ok(())
}

#[tokio::test]
async fn action_search_example_matches_the_spec_response() -> TestResult {
    let reply = post(
        full_router(),
        "/access/v1/search/action",
        spec::S8_6_2_FIG24_ACTION_SEARCH_REQUEST.json,
    )
    .await?;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(
        reply.json()?,
        spec_json(spec::S8_6_2_FIG25_ACTION_SEARCH_RESPONSE)?
    );
    Ok(())
}

#[tokio::test]
async fn search_endpoints_are_absent_unless_enabled() -> TestResult {
    let router = PdpRouter::new(Library, identifier("https://pdp.example.com")).build();
    let reply = post(
        router,
        "/access/v1/search/subject",
        spec::S8_4_2_FIG20_SUBJECT_SEARCH_REQUEST.json,
    )
    .await?;
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
    Ok(())
}

async fn get(router: Router, path: &str) -> Result<Reply, Box<dyn std::error::Error>> {
    send(router, Request::builder().uri(path).body(Body::empty())?).await
}

#[tokio::test]
async fn metadata_lists_the_enabled_endpoints() -> TestResult {
    let router = PdpRouter::new(Library, identifier("https://pdp.example.com"))
        .subject_search()
        .resource_search()
        .build();
    let reply = get(router, "/.well-known/authzen-configuration").await?;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(reply.headers["content-type"], "application/json");
    let mut expected = spec_json(spec::S9_2_2_METADATA_RESPONSE)?;
    expected["access_evaluations_endpoint"] =
        json!("https://pdp.example.com/access/v1/evaluations");
    assert_eq!(reply.json()?, expected);
    Ok(())
}

#[tokio::test]
async fn tenant_identifier_prefixes_paths_and_well_known() -> TestResult {
    let router = || PdpRouter::new(Library, identifier("https://pdp.example.com/tenant1")).build();
    let metadata = get(router(), "/.well-known/authzen-configuration/tenant1")
        .await?
        .json()?;
    assert_eq!(
        metadata["policy_decision_point"],
        "https://pdp.example.com/tenant1"
    );
    assert_eq!(
        metadata["access_evaluation_endpoint"],
        "https://pdp.example.com/tenant1/access/v1/evaluation"
    );
    let reply = post(
        router(),
        "/tenant1/access/v1/evaluation",
        spec::S6_1_1_FIG14_EVALUATION_REQUEST.json,
    )
    .await?;
    assert_eq!(reply.json()?, json!({ "decision": true }));
    let root = post(
        router(),
        "/access/v1/evaluation",
        spec::S6_1_1_FIG14_EVALUATION_REQUEST.json,
    )
    .await?;
    assert_eq!(root.status, StatusCode::NOT_FOUND);
    Ok(())
}

#[tokio::test]
async fn get_on_evaluation_is_not_allowed() -> TestResult {
    let reply = get(full_router(), "/access/v1/evaluation").await?;
    assert_eq!(reply.status, StatusCode::METHOD_NOT_ALLOWED);
    Ok(())
}
