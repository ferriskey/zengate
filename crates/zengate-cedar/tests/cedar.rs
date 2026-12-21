use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use cedar_policy::{Entities, PolicySet, Schema};
use http_body_util::BodyExt;
use serde_json::{Value, json};
use tower::ServiceExt;
use zengate_cedar::CedarPdp;
use zengate_conformance::spec;
use zengate_pdp::types::{EvaluationRequest, PdpIdentifier};
use zengate_pdp::{Pdp, PdpRouter};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const POLICIES: &str = r#"
permit(
    principal == user::"alice@example.com",
    action == Action::"can_read",
    resource == account::"123"
);
permit(
    principal == user::"alice@example.com",
    action == Action::"can_read",
    resource is document
);
forbid(principal, action, resource == document::"subject-search.md");
permit(principal, action == Action::"can_read", resource == todo::"1")
when { context.time == "1985-10-26T01:22-07:00" };
"#;

fn pdp() -> Result<CedarPdp, Box<dyn std::error::Error>> {
    Ok(CedarPdp::new(POLICIES.parse()?, Entities::empty()))
}

fn router(pdp: CedarPdp) -> Result<Router, Box<dyn std::error::Error>> {
    Ok(PdpRouter::new(pdp, PdpIdentifier::parse("https://pdp.example.com")?).build())
}

async fn post(
    router: Router,
    path: &str,
    body: &str,
) -> Result<(StatusCode, Value), Box<dyn std::error::Error>> {
    let request = Request::builder()
        .method(Method::POST)
        .uri(path)
        .header("content-type", "application/json")
        .body(Body::from(body.to_owned()))?;
    let response = router.oneshot(request).await?;
    let status = response.status();
    let bytes = response.into_body().collect().await?.to_bytes();
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    Ok((status, value))
}

async fn evaluate(pdp: &CedarPdp, body: Value) -> Result<bool, Box<dyn std::error::Error>> {
    let request: EvaluationRequest = serde_json::from_value(body)?;
    Ok(pdp.evaluate(request.view()).await?.decision)
}

#[tokio::test]
async fn evaluation_example_is_permitted() -> TestResult {
    let (status, body) = post(
        router(pdp()?)?,
        "/access/v1/evaluation",
        spec::S6_1_1_FIG14_EVALUATION_REQUEST.json,
    )
    .await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, json!({ "decision": true }));
    Ok(())
}

#[tokio::test]
async fn context_reaches_cedar_policies() -> TestResult {
    let (_, body) = post(
        router(pdp()?)?,
        "/access/v1/evaluation",
        spec::S10_1_4_FIG28_EVALUATION_REQUEST.json,
    )
    .await?;
    assert_eq!(body, json!({ "decision": true }));
    let mut request: Value = serde_json::from_str(spec::S10_1_4_FIG28_EVALUATION_REQUEST.json)?;
    request["context"]["time"] = json!("2015-10-21T16:29-07:00");
    let (_, body) = post(
        router(pdp()?)?,
        "/access/v1/evaluation",
        &request.to_string(),
    )
    .await?;
    assert_eq!(body, json!({ "decision": false }));
    Ok(())
}

#[tokio::test]
async fn evaluations_example_applies_permit_and_forbid() -> TestResult {
    let (status, body) = post(
        router(pdp()?)?,
        "/access/v1/evaluations",
        spec::S10_1_4_FIG30_EVALUATIONS_REQUEST.json,
    )
    .await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        body,
        json!({ "evaluations": [
            { "decision": true },
            { "decision": false },
            { "decision": false }
        ] })
    );
    Ok(())
}

#[tokio::test]
async fn unknown_principal_is_denied() -> TestResult {
    let mut request: Value = serde_json::from_str(spec::S6_1_1_FIG14_EVALUATION_REQUEST.json)?;
    request["subject"]["id"] = json!("mallory@example.com");
    assert!(!evaluate(&pdp()?, request).await?);
    Ok(())
}

#[tokio::test]
async fn erroring_forbid_policy_denies() -> TestResult {
    let policies: PolicySet = r#"
        permit(principal, action, resource);
        forbid(principal, action, resource) when { principal.suspended };
    "#
    .parse()?;
    let pdp = CedarPdp::new(policies.clone(), Entities::empty());
    let body: Value = serde_json::from_str(spec::S6_1_1_FIG14_EVALUATION_REQUEST.json)?;
    let request: EvaluationRequest = serde_json::from_value(body.clone())?;
    let raw = cedar_policy::Authorizer::new().is_authorized(
        &pdp.request(request.view())?,
        &policies,
        &Entities::empty(),
    );
    assert_eq!(raw.decision(), cedar_policy::Decision::Allow);
    assert_eq!(raw.diagnostics().errors().count(), 1);
    assert!(!evaluate(&pdp, body).await?);
    Ok(())
}

#[tokio::test]
async fn invalid_entity_type_is_a_bad_request() -> TestResult {
    let mut request: Value = serde_json::from_str(spec::S6_1_1_FIG14_EVALUATION_REQUEST.json)?;
    request["resource"]["type"] = json!("not a type");
    let (status, _) = post(
        router(pdp()?)?,
        "/access/v1/evaluation",
        &request.to_string(),
    )
    .await?;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    Ok(())
}

#[tokio::test]
async fn invalid_entity_type_inside_a_batch_is_a_deny() -> TestResult {
    let body = json!({
        "subject": { "type": "user", "id": "alice@example.com" },
        "action": { "name": "can_read" },
        "evaluations": [
            { "resource": { "type": "not a type", "id": "1" } },
            { "resource": { "type": "account", "id": "123" } }
        ]
    });
    let (status, body) = post(router(pdp()?)?, "/access/v1/evaluations", &body.to_string()).await?;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["evaluations"][0]["decision"], json!(false));
    assert_eq!(
        body["evaluations"][0]["context"]["error"]["status"],
        json!(400)
    );
    assert_eq!(body["evaluations"][1], json!({ "decision": true }));
    Ok(())
}

#[tokio::test]
async fn namespace_prefixes_types_and_actions() -> TestResult {
    let policies: PolicySet = r#"
        permit(
            principal == Bank::user::"alice@example.com",
            action == Bank::Action::"can_read",
            resource == Bank::account::"123"
        );
    "#
    .parse()?;
    let pdp = CedarPdp::new(policies, Entities::empty()).with_namespace("Bank")?;
    let request: Value = serde_json::from_str(spec::S6_1_1_FIG14_EVALUATION_REQUEST.json)?;
    assert!(evaluate(&pdp, request).await?);
    Ok(())
}

#[test]
fn invalid_namespace_is_rejected() {
    assert!(
        CedarPdp::new(PolicySet::new(), Entities::empty())
            .with_namespace("not valid")
            .is_err()
    );
}

const SCHEMA: &str = r#"
entity user;
entity account;
action can_read appliesTo {
    principal: [user],
    resource: [account],
    context: { time: String }
};
"#;

fn schema_pdp() -> Result<CedarPdp, Box<dyn std::error::Error>> {
    let (schema, _) = Schema::from_cedarschema_str(SCHEMA)?;
    Ok(pdp()?.with_schema(schema))
}

#[tokio::test]
async fn schema_accepts_a_matching_request() -> TestResult {
    let request: Value = serde_json::from_str(spec::S6_1_1_FIG14_EVALUATION_REQUEST.json)?;
    assert!(evaluate(&schema_pdp()?, request).await?);
    Ok(())
}

#[tokio::test]
async fn schema_rejects_an_unknown_action() -> TestResult {
    let mut request: Value = serde_json::from_str(spec::S6_1_1_FIG14_EVALUATION_REQUEST.json)?;
    request["action"]["name"] = json!("can_delete");
    let (status, _) = post(
        router(schema_pdp()?)?,
        "/access/v1/evaluation",
        &request.to_string(),
    )
    .await?;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    Ok(())
}

#[tokio::test]
async fn schema_rejects_a_context_of_the_wrong_shape() -> TestResult {
    let mut request: Value = serde_json::from_str(spec::S6_1_1_FIG14_EVALUATION_REQUEST.json)?;
    request["context"] = json!({ "time": 42 });
    let (status, _) = post(
        router(schema_pdp()?)?,
        "/access/v1/evaluation",
        &request.to_string(),
    )
    .await?;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    Ok(())
}
