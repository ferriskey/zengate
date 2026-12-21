use std::sync::Mutex;

use axum::Router;
use axum::body::Body;
use bytes::Bytes;
use http::{Request, Response, StatusCode};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use zengate_client::types::{
    Action, Decision, EvaluationRef, EvaluationRequest, EvaluationsRequest, PdpIdentifier,
    Resource, ResourceSearchRequest, SearchResponse, Subject,
};
use zengate_client::{BearerToken, Client, ClientError, Limits, Transport, TransportError};
use zengate_conformance::spec;
use zengate_pdp::{Pdp, PdpRouter, ResourceSearch};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[derive(Debug, thiserror::Error)]
#[error("router failed")]
struct RouterFailed;

struct RouterTransport(Router);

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

#[derive(Debug)]
struct Scripted {
    replies: Mutex<Vec<Result<Response<Bytes>, TransportError>>>,
    seen: Mutex<Vec<Request<Bytes>>>,
}

impl Scripted {
    fn new(replies: Vec<Result<Response<Bytes>, TransportError>>) -> Self {
        Self {
            replies: Mutex::new(replies.into_iter().rev().collect()),
            seen: Mutex::new(Vec::new()),
        }
    }

    fn seen(&self) -> Vec<Request<Bytes>> {
        self.seen
            .lock()
            .map(|seen| seen.clone())
            .unwrap_or_default()
    }
}

impl Transport for &Scripted {
    async fn send(
        &self,
        request: Request<Bytes>,
        _: usize,
    ) -> Result<Response<Bytes>, TransportError> {
        if let Ok(mut seen) = self.seen.lock() {
            seen.push(request);
        }
        self.replies
            .lock()
            .ok()
            .and_then(|mut replies| replies.pop())
            .unwrap_or_else(|| Err(TransportError::new(RouterFailed)))
    }
}

fn reply(status: u16, content_type: &str, body: &str) -> Result<Response<Bytes>, TransportError> {
    Response::builder()
        .status(status)
        .header("content-type", content_type)
        .body(Bytes::from(body.to_owned()))
        .map_err(TransportError::new)
}

fn json_reply(body: Value) -> Result<Response<Bytes>, TransportError> {
    reply(200, "application/json", &body.to_string())
}

struct Library;

impl Pdp for Library {
    type Error = std::convert::Infallible;

    async fn evaluate(&self, request: EvaluationRef<'_>) -> Result<Decision, Self::Error> {
        Ok(match request.resource.id.as_str() {
            "123" | "1" | "3" | "boxcarring.md" => Decision::permit(),
            _ => Decision::deny(),
        })
    }
}

impl ResourceSearch for Library {
    async fn search_resources(
        &self,
        request: &ResourceSearchRequest,
    ) -> Result<SearchResponse<Resource>, Self::Error> {
        let page = match request.page.as_ref().and_then(|page| page.token.as_deref()) {
            None => spec::S8_2_3_FIG16_SEARCH_RESPONSE_PAGE_1,
            Some(_) => spec::S8_2_3_FIG18_SEARCH_RESPONSE_PAGE_LAST,
        };
        Ok(serde_json::from_str(page.json).unwrap_or_else(|_| SearchResponse::new(Vec::new())))
    }
}

fn identifier() -> PdpIdentifier {
    PdpIdentifier::parse("https://pdp.example.com").unwrap_or_else(|error| panic!("{error}"))
}

async fn discovered(router: Router) -> Result<Client<RouterTransport>, ClientError> {
    Client::discover(RouterTransport(router), identifier()).await
}

fn library_router() -> Router {
    PdpRouter::new(Library, identifier())
        .resource_search()
        .build()
}

fn alice_reads(resource_id: &str) -> EvaluationRequest {
    EvaluationRequest::new(
        Subject::new("user", "alice@example.com"),
        Action::new("can_read"),
        Resource::new("account", resource_id),
    )
}

#[tokio::test]
async fn discovery_reads_the_endpoints_advertised_by_the_pdp() -> TestResult {
    let client = discovered(library_router()).await?;
    let endpoints = client.endpoints();
    assert_eq!(
        endpoints.evaluation,
        "https://pdp.example.com/access/v1/evaluation"
    );
    assert_eq!(
        endpoints.search_resource.as_deref(),
        Some("https://pdp.example.com/access/v1/search/resource")
    );
    assert_eq!(endpoints.search_subject, None);
    Ok(())
}

#[tokio::test]
async fn discovery_rejects_metadata_for_another_pdp() -> TestResult {
    let mut metadata: Value = serde_json::from_str(spec::S9_2_2_METADATA_RESPONSE.json)?;
    metadata["policy_decision_point"] = json!("https://evil.example.com");
    let transport = Scripted::new(vec![json_reply(metadata)]);
    let result = Client::discover(&transport, identifier()).await;
    assert!(matches!(result, Err(ClientError::Metadata(_))));
    Ok(())
}

#[tokio::test]
async fn discovery_asks_the_well_known_url_of_a_tenant() -> TestResult {
    let transport = Scripted::new(vec![reply(404, "text/plain", "")]);
    let tenant = PdpIdentifier::parse("https://iam.example.com/realms/acme/authzen")?;
    let _ = Client::discover(&transport, tenant).await;
    assert_eq!(
        transport.seen()[0].uri(),
        "https://iam.example.com/.well-known/authzen-configuration/realms/acme/authzen"
    );
    Ok(())
}

#[tokio::test]
async fn evaluate_returns_the_pdp_decision() -> TestResult {
    let client = discovered(library_router()).await?;
    assert!(client.evaluate(&alice_reads("123")).await?.decision);
    assert!(!client.evaluate(&alice_reads("999")).await?.decision);
    assert!(client.is_permitted(&alice_reads("123")).await);
    Ok(())
}

#[tokio::test]
async fn is_permitted_is_false_on_every_failure() -> TestResult {
    let failures = vec![
        Err(TransportError::new(RouterFailed)),
        reply(500, "text/plain", "internal error"),
        reply(302, "application/json", r#"{"decision": true}"#),
        reply(200, "text/html", r#"{"decision": true}"#),
        reply(200, "application/json", r#"{"allowed": true}"#),
        reply(200, "application/json", "not json"),
    ];
    let count = failures.len();
    let transport = Scripted::new(failures);
    let client = Client::new(&transport, identifier());
    for _ in 0..count {
        assert!(!client.is_permitted(&alice_reads("123")).await);
    }
    Ok(())
}

#[tokio::test]
async fn oversized_response_is_rejected() -> TestResult {
    let transport = Scripted::new(vec![json_reply(
        json!({ "decision": true, "context": { "pad": "x".repeat(200) } }),
    )]);
    let client = Client::new(&transport, identifier()).with_limits(Limits {
        max_response_bytes: 64,
        ..Limits::default()
    });
    let result = client.evaluate(&alice_reads("123")).await;
    assert!(matches!(
        result,
        Err(ClientError::ResponseTooLarge { limit: 64 })
    ));
    Ok(())
}

#[tokio::test]
async fn bearer_token_is_sent_and_never_printed() -> TestResult {
    let transport = Scripted::new(vec![json_reply(json!({ "decision": true }))]);
    let token = BearerToken::new("s3cr3t");
    assert_eq!(format!("{token:?}"), "BearerToken(***)");
    let client = Client::new(&transport, identifier()).with_bearer_token(token);
    assert!(!format!("{client:?}").contains("s3cr3t"));
    assert!(client.evaluate(&alice_reads("123")).await?.decision);
    let seen = transport.seen();
    let authorization = &seen[0].headers()["authorization"];
    assert_eq!(authorization, "Bearer s3cr3t");
    assert!(authorization.is_sensitive());
    assert_eq!(seen[0].headers()["content-type"], "application/json");
    Ok(())
}

#[tokio::test]
async fn evaluations_example_round_trips_through_a_pdp() -> TestResult {
    let client = discovered(library_router()).await?;
    let request: EvaluationsRequest =
        serde_json::from_str(spec::S7_1_2_1_1_DENY_ON_FIRST_DENY_REQUEST.json)?;
    let response = client.evaluations(&request).await?;
    let decisions: Vec<bool> = response.decisions().iter().map(|d| d.decision).collect();
    assert_eq!(decisions, [true, false]);
    Ok(())
}

async fn evaluations_answer(request: &str, answer: Value) -> Result<(), ClientError> {
    let transport = Scripted::new(vec![json_reply(answer)]);
    let client = Client::new(&transport, identifier());
    let request: EvaluationsRequest = serde_json::from_str(request).map_err(ClientError::Decode)?;
    client.evaluations(&request).await.map(|_| ())
}

#[tokio::test]
async fn evaluations_with_the_wrong_number_of_decisions_are_rejected() -> TestResult {
    let execute_all = spec::S7_1_2_1_1_EXECUTE_ALL_REQUEST.json;
    let deny_first = spec::S7_1_2_1_1_DENY_ON_FIRST_DENY_REQUEST.json;
    let permit_first = spec::S7_1_2_1_1_PERMIT_ON_FIRST_PERMIT_REQUEST.json;
    let d = |value: bool| json!({ "decision": value });

    assert!(
        evaluations_answer(
            execute_all,
            json!({ "evaluations": [d(true), d(false), d(true)] })
        )
        .await
        .is_ok()
    );
    assert!(
        evaluations_answer(execute_all, json!({ "evaluations": [d(true), d(false)] }))
            .await
            .is_err()
    );
    assert!(
        evaluations_answer(
            execute_all,
            json!({ "evaluations": [d(true), d(true), d(true), d(true)] })
        )
        .await
        .is_err()
    );
    assert!(
        evaluations_answer(execute_all, json!({ "decision": true }))
            .await
            .is_err()
    );
    assert!(
        evaluations_answer(execute_all, json!({ "evaluations": [] }))
            .await
            .is_err()
    );

    assert!(
        evaluations_answer(deny_first, json!({ "evaluations": [d(true), d(false)] }))
            .await
            .is_ok()
    );
    assert!(
        evaluations_answer(deny_first, json!({ "evaluations": [d(true), d(true)] }))
            .await
            .is_err()
    );
    assert!(
        evaluations_answer(deny_first, json!({ "evaluations": [d(false), d(true)] }))
            .await
            .is_err()
    );

    assert!(
        evaluations_answer(permit_first, json!({ "evaluations": [d(true)] }))
            .await
            .is_ok()
    );
    assert!(
        evaluations_answer(permit_first, json!({ "evaluations": [d(false)] }))
            .await
            .is_err()
    );
    Ok(())
}

#[tokio::test]
async fn evaluations_without_items_accept_a_single_decision() -> TestResult {
    let request = spec::S6_1_1_FIG14_EVALUATION_REQUEST.json;
    assert!(
        evaluations_answer(request, json!({ "decision": false }))
            .await
            .is_ok()
    );
    Ok(())
}

#[tokio::test]
async fn all_resources_follows_every_page() -> TestResult {
    let client = discovered(library_router()).await?;
    let request: ResourceSearchRequest =
        serde_json::from_str(spec::S8_2_3_FIG15_SEARCH_REQUEST_PAGE_LIMIT.json)?;
    let resources = client.all_resources(&request).await?;
    let ids: Vec<&str> = resources
        .iter()
        .map(|resource| resource.id.as_str())
        .collect();
    assert_eq!(ids, ["123", "456", "789"]);
    Ok(())
}

#[tokio::test]
async fn all_resources_keeps_the_query_and_limit_between_pages() -> TestResult {
    let first: Value = serde_json::from_str(spec::S8_2_3_FIG16_SEARCH_RESPONSE_PAGE_1.json)?;
    let last: Value = serde_json::from_str(spec::S8_2_3_FIG18_SEARCH_RESPONSE_PAGE_LAST.json)?;
    let transport = Scripted::new(vec![json_reply(first), json_reply(last)]);
    let client = Client::new(&transport, identifier());
    let request: ResourceSearchRequest =
        serde_json::from_str(spec::S8_2_3_FIG15_SEARCH_REQUEST_PAGE_LIMIT.json)?;
    client.all_resources(&request).await?;
    let bodies: Vec<Value> = transport
        .seen()
        .iter()
        .map(|request| serde_json::from_slice(request.body()))
        .collect::<Result<_, _>>()?;
    let mut expected_second =
        serde_json::from_str::<Value>(spec::S8_2_3_FIG15_SEARCH_REQUEST_PAGE_LIMIT.json)?;
    expected_second["page"]["token"] = json!("a3M9NDU2O3N6PTI=");
    assert_eq!(bodies[1], expected_second);
    Ok(())
}

#[tokio::test]
async fn repeated_page_token_stops_the_search() -> TestResult {
    let page: Value = serde_json::from_str(spec::S8_2_3_FIG16_SEARCH_RESPONSE_PAGE_1.json)?;
    let transport = Scripted::new(vec![json_reply(page.clone()), json_reply(page)]);
    let client = Client::new(&transport, identifier());
    let request: ResourceSearchRequest =
        serde_json::from_str(spec::S8_2_3_FIG15_SEARCH_REQUEST_PAGE_LIMIT.json)?;
    let result = client.all_resources(&request).await;
    assert!(matches!(result, Err(ClientError::RepeatedPageToken)));
    Ok(())
}

#[tokio::test]
async fn page_token_cycle_stops_the_search() -> TestResult {
    let page = |token: &str, id: &str| {
        json_reply(
            json!({ "page": { "next_token": token }, "results": [{ "type": "account", "id": id }] }),
        )
    };
    let transport = Scripted::new(vec![page("A", "1"), page("B", "2"), page("A", "3")]);
    let client = Client::new(&transport, identifier());
    let request: ResourceSearchRequest =
        serde_json::from_str(spec::S8_2_3_FIG15_SEARCH_REQUEST_PAGE_LIMIT.json)?;
    let result = client.all_resources(&request).await;
    assert!(matches!(result, Err(ClientError::RepeatedPageToken)));
    assert_eq!(transport.seen().len(), 3);
    Ok(())
}

#[tokio::test]
async fn token_sent_in_the_first_request_counts_as_seen() -> TestResult {
    let transport = Scripted::new(vec![json_reply(
        json!({ "page": { "next_token": "A" }, "results": [] }),
    )]);
    let client = Client::new(&transport, identifier());
    let mut request: ResourceSearchRequest =
        serde_json::from_str(spec::S8_2_3_FIG15_SEARCH_REQUEST_PAGE_LIMIT.json)?;
    request.page.get_or_insert_with(Default::default).token = Some("A".to_owned());
    let result = client.all_resources(&request).await;
    assert!(matches!(result, Err(ClientError::RepeatedPageToken)));
    Ok(())
}

#[tokio::test]
async fn search_results_over_the_limit_are_rejected() -> TestResult {
    let client = discovered(library_router()).await?.with_limits(Limits {
        max_search_results: 2,
        ..Limits::default()
    });
    let request: ResourceSearchRequest =
        serde_json::from_str(spec::S8_2_3_FIG15_SEARCH_REQUEST_PAGE_LIMIT.json)?;
    let result = client.all_resources(&request).await;
    assert!(matches!(
        result,
        Err(ClientError::TooManyResults { limit: 2 })
    ));
    Ok(())
}

#[tokio::test]
async fn endpoint_missing_from_metadata_sends_nothing() -> TestResult {
    let metadata: Value = serde_json::from_str(spec::S9_2_2_METADATA_RESPONSE.json)?;
    let transport = Scripted::new(vec![json_reply(metadata)]);
    let client = Client::discover(&transport, identifier()).await?;
    let request: EvaluationsRequest = serde_json::from_str(spec::S7_1_EVALUATIONS_REQUEST.json)?;
    let result = client.evaluations(&request).await;
    assert!(matches!(
        result,
        Err(ClientError::Unsupported("access_evaluations"))
    ));
    assert_eq!(transport.seen().len(), 1);
    Ok(())
}

#[cfg(feature = "reqwest")]
#[tokio::test]
async fn reqwest_transport_refuses_plain_http() -> TestResult {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let server = tokio::spawn(async move { axum::serve(listener, library_router()).await });
    let transports = [
        zengate_client::ReqwestTransport::new()?,
        zengate_client::ReqwestTransport::with_builder(
            reqwest::Client::builder().https_only(false),
            std::time::Duration::from_secs(5),
        )?,
    ];
    for transport in transports {
        let request = Request::post(format!("http://{address}/access/v1/evaluation"))
            .header("content-type", "application/json")
            .body(Bytes::from(spec::S6_1_1_FIG14_EVALUATION_REQUEST.json))?;
        let error = transport
            .send(request, 1024)
            .await
            .err()
            .ok_or("plain http was accepted")?;
        assert!(format!("{error:?}").contains("BadScheme"), "{error:?}");
    }
    server.abort();
    Ok(())
}

#[test]
fn status_error_keeps_the_status() {
    let error = ClientError::Status {
        status: StatusCode::FORBIDDEN,
        body: String::new(),
    };
    assert_eq!(error.to_string(), "pdp answered 403 Forbidden");
}
