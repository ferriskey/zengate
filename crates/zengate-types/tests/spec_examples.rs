use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use zengate_conformance::spec::{self, Example, ExampleKind};
use zengate_types::{
    Action, ActionSearchRequest, Context, Decision, EvaluationRequest, EvaluationsRequest,
    EvaluationsResponse, EvaluationsSemantic, PdpIdentifier, PdpMetadata, ResolveError,
    ResolvedEvaluations, Resource, ResourceSearchRequest, SearchResponse, Subject,
    SubjectSearchRequest,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn round_trip<T: Serialize + DeserializeOwned>(
    example: &Example,
) -> Result<Value, serde_json::Error> {
    let parsed: T = serde_json::from_str(example.json)?;
    serde_json::to_value(parsed)
}

fn reserialize(example: &Example) -> Result<Value, serde_json::Error> {
    match example.kind {
        ExampleKind::Subject => round_trip::<Subject>(example),
        ExampleKind::Resource => round_trip::<Resource>(example),
        ExampleKind::Action => round_trip::<Action>(example),
        ExampleKind::Context => round_trip::<Context>(example),
        ExampleKind::Decision => round_trip::<Decision>(example),
        ExampleKind::EvaluationRequest => round_trip::<EvaluationRequest>(example),
        ExampleKind::EvaluationsRequest => round_trip::<EvaluationsRequest>(example),
        ExampleKind::EvaluationsResponse => round_trip::<EvaluationsResponse>(example),
        ExampleKind::SubjectSearchRequest => round_trip::<SubjectSearchRequest>(example),
        ExampleKind::ResourceSearchRequest => round_trip::<ResourceSearchRequest>(example),
        ExampleKind::ActionSearchRequest => round_trip::<ActionSearchRequest>(example),
        ExampleKind::SubjectSearchResponse => round_trip::<SearchResponse<Subject>>(example),
        ExampleKind::ResourceSearchResponse => round_trip::<SearchResponse<Resource>>(example),
        ExampleKind::ActionSearchResponse => round_trip::<SearchResponse<Action>>(example),
        ExampleKind::Metadata => round_trip::<PdpMetadata>(example),
    }
}

#[test]
fn every_spec_example_round_trips() -> TestResult {
    for example in spec::ALL {
        let original: Value = serde_json::from_str(example.json)?;
        let mut expected = original;
        if example.name == spec::S8_3_FIG19_SEARCH_RESPONSE_CONTEXT.name {
            expected["page"]["next_token"] = json!("");
        }
        let actual = reserialize(example)
            .map_err(|error| format!("{} {}: {error}", example.section, example.name))?;
        assert_eq!(actual, expected, "{} {}", example.section, example.name);
    }
    Ok(())
}

#[test]
fn page_without_next_token_reads_as_last_page() -> TestResult {
    let response: SearchResponse<Resource> =
        serde_json::from_str(spec::S8_3_FIG19_SEARCH_RESPONSE_CONTEXT.json)?;
    assert_eq!(response.next_token(), None);
    assert_eq!(response.page.and_then(|page| page.total), Some(102));
    Ok(())
}

#[test]
fn next_token_is_exposed_until_empty() -> TestResult {
    let first: SearchResponse<Resource> =
        serde_json::from_str(spec::S8_2_3_FIG16_SEARCH_RESPONSE_PAGE_1.json)?;
    let last: SearchResponse<Resource> =
        serde_json::from_str(spec::S8_2_3_FIG18_SEARCH_RESPONSE_PAGE_LAST.json)?;
    assert_eq!(first.next_token(), Some("a3M9NDU2O3N6PTI="));
    assert_eq!(last.next_token(), None);
    Ok(())
}

fn resolved_batch(json: &str) -> Result<Vec<EvaluationRequest>, Box<dyn std::error::Error>> {
    let request: EvaluationsRequest = serde_json::from_str(json)?;
    match request.resolve()? {
        ResolvedEvaluations::Batch(items) => {
            Ok(items.iter().map(|item| item.to_owned_request()).collect())
        }
        ResolvedEvaluations::Single(_) => Err("expected a batch".into()),
    }
}

#[test]
fn default_subject_and_context_resolve_to_the_explicit_form() -> TestResult {
    let explicit = resolved_batch(spec::S7_1_EVALUATIONS_REQUEST.json)?;
    let defaulted = resolved_batch(spec::S7_1_1_EVALUATIONS_REQUEST_DEFAULT_SUBJECT.json)?;
    assert_eq!(explicit, defaulted);
    Ok(())
}

#[test]
fn item_action_overrides_the_default_action() -> TestResult {
    let resolved = resolved_batch(spec::S7_1_1_EVALUATIONS_REQUEST_DEFAULT_ACTION.json)?;
    let actions: Vec<&str> = resolved
        .iter()
        .map(|item| item.action.name.as_str())
        .collect();
    assert_eq!(actions, ["can_read", "can_read", "can_edit"]);
    assert!(
        resolved
            .iter()
            .all(|item| item.subject.id == "alice@example.com")
    );
    assert!(
        resolved
            .iter()
            .all(|item| item.context.as_ref().and_then(|c| c.get("time"))
                == Some(&json!("2024-05-31T15:22-07:00")))
    );
    Ok(())
}

#[test]
fn item_without_action_and_without_default_fails_to_resolve() -> TestResult {
    let request: EvaluationsRequest =
        serde_json::from_str(spec::S7_1_2_EVALUATIONS_REQUEST_OPTIONS.json)?;
    assert_eq!(
        request.resolve(),
        Err(ResolveError::MissingField {
            index: 0,
            field: "action"
        })
    );
    Ok(())
}

#[test]
fn unknown_options_are_kept_and_semantic_is_read() -> TestResult {
    let request: EvaluationsRequest =
        serde_json::from_str(spec::S7_1_2_EVALUATIONS_REQUEST_OPTIONS.json)?;
    let options = request.options.as_ref().ok_or("options missing")?;
    assert_eq!(
        options.evaluations_semantic,
        EvaluationsSemantic::ExecuteAll
    );
    assert_eq!(options.extra.get("another_option"), Some(&json!("value")));
    Ok(())
}

#[test]
fn semantics_are_parsed_from_the_spec_examples() -> TestResult {
    let cases = [
        (
            spec::S7_1_2_1_1_EXECUTE_ALL_REQUEST,
            EvaluationsSemantic::ExecuteAll,
        ),
        (
            spec::S7_1_2_1_1_DENY_ON_FIRST_DENY_REQUEST,
            EvaluationsSemantic::DenyOnFirstDeny,
        ),
        (
            spec::S7_1_2_1_1_PERMIT_ON_FIRST_PERMIT_REQUEST,
            EvaluationsSemantic::PermitOnFirstPermit,
        ),
    ];
    for (example, semantic) in cases {
        let request: EvaluationsRequest = serde_json::from_str(example.json)?;
        assert_eq!(request.semantic(), semantic);
    }
    Ok(())
}

#[test]
fn absent_semantic_defaults_to_execute_all() -> TestResult {
    let request: EvaluationsRequest = serde_json::from_str(spec::S7_1_EVALUATIONS_REQUEST.json)?;
    assert_eq!(request.semantic(), EvaluationsSemantic::ExecuteAll);
    Ok(())
}

#[test]
fn unknown_semantic_is_rejected() {
    let body = json!({
        "subject": { "type": "user", "id": "alice" },
        "action": { "name": "read" },
        "resource": { "type": "doc", "id": "1" },
        "options": { "evaluations_semantic": "permit_all" }
    });
    assert!(serde_json::from_value::<EvaluationsRequest>(body).is_err());
}

#[test]
fn request_without_evaluations_resolves_as_single() -> TestResult {
    let request: EvaluationsRequest =
        serde_json::from_str(spec::S6_1_1_FIG14_EVALUATION_REQUEST.json)?;
    let ResolvedEvaluations::Single(single) = request.resolve()? else {
        return Err("expected a single evaluation".into());
    };
    assert_eq!(single.resource.id, "123");
    Ok(())
}

#[test]
fn empty_evaluations_array_resolves_as_single() -> TestResult {
    let mut body: Value = serde_json::from_str(spec::S6_1_1_FIG14_EVALUATION_REQUEST.json)?;
    body["evaluations"] = json!([]);
    let request: EvaluationsRequest = serde_json::from_value(body)?;
    assert!(matches!(request.resolve()?, ResolvedEvaluations::Single(_)));
    Ok(())
}

#[test]
fn single_request_without_subject_fails_to_resolve() -> TestResult {
    let request: EvaluationsRequest = serde_json::from_value(json!({
        "action": { "name": "read" },
        "resource": { "type": "doc", "id": "1" }
    }))?;
    assert_eq!(
        request.resolve(),
        Err(ResolveError::MissingSingleField { field: "subject" })
    );
    Ok(())
}

#[test]
fn evaluation_request_requires_subject_id() {
    let body = json!({
        "subject": { "type": "user" },
        "action": { "name": "read" },
        "resource": { "type": "doc", "id": "1" }
    });
    assert!(serde_json::from_value::<EvaluationRequest>(body).is_err());
}

#[test]
fn search_query_ignores_an_id_sent_by_the_caller() -> TestResult {
    let mut body: Value = serde_json::from_str(spec::S8_4_2_FIG20_SUBJECT_SEARCH_REQUEST.json)?;
    body["subject"]["id"] = json!("mallory");
    let request: SubjectSearchRequest = serde_json::from_value(body)?;
    assert_eq!(
        serde_json::to_value(&request.subject)?,
        json!({ "type": "user" })
    );
    Ok(())
}

#[test]
fn decision_default_is_deny() {
    assert!(!Decision::default().is_permit());
}

#[test]
fn decision_without_decision_field_is_rejected() {
    assert!(serde_json::from_value::<Decision>(json!({ "context": {} })).is_err());
}

#[test]
fn spec_metadata_validates_against_its_identifier() -> TestResult {
    let metadata: PdpMetadata = serde_json::from_str(spec::S9_2_2_METADATA_RESPONSE.json)?;
    metadata.validate(&PdpIdentifier::parse("https://pdp.example.com")?)?;
    Ok(())
}

#[test]
fn metadata_for_another_identifier_is_rejected() -> TestResult {
    let metadata: PdpMetadata = serde_json::from_str(spec::S9_2_2_METADATA_RESPONSE.json)?;
    let other = PdpIdentifier::parse("https://evil.example.com")?;
    assert!(metadata.validate(&other).is_err());
    Ok(())
}

#[test]
fn metadata_with_http_endpoint_is_rejected() -> TestResult {
    let mut metadata: PdpMetadata = serde_json::from_str(spec::S9_2_2_METADATA_RESPONSE.json)?;
    metadata.access_evaluation_endpoint = "http://pdp.example.com/access/v1/evaluation".to_owned();
    assert!(
        metadata
            .validate(&PdpIdentifier::parse("https://pdp.example.com")?)
            .is_err()
    );
    Ok(())
}

#[test]
fn identifier_rejects_http_query_fragment_and_credentials() {
    for value in [
        "http://pdp.example.com",
        "https://pdp.example.com/?tenant=1",
        "https://pdp.example.com/#x",
        "https://user:pw@pdp.example.com",
        "not a url",
    ] {
        assert!(PdpIdentifier::parse(value).is_err(), "{value}");
    }
}

#[test]
fn well_known_url_is_inserted_before_the_identifier_path() -> TestResult {
    let root = PdpIdentifier::parse("https://pdp.example.com")?;
    let tenant = PdpIdentifier::parse("https://pdp.example.com/tenant1")?;
    assert_eq!(
        root.well_known_url().as_str(),
        "https://pdp.example.com/.well-known/authzen-configuration"
    );
    assert_eq!(
        tenant.well_known_url().as_str(),
        "https://pdp.example.com/.well-known/authzen-configuration/tenant1"
    );
    assert_eq!(
        tenant.endpoint(zengate_types::EVALUATION_PATH),
        "https://pdp.example.com/tenant1/access/v1/evaluation"
    );
    Ok(())
}

#[test]
fn batch_response_with_top_level_decision_reads_as_batch() -> TestResult {
    let response: EvaluationsResponse = serde_json::from_value(json!({
        "decision": true,
        "evaluations": [{ "decision": false }]
    }))?;
    assert_eq!(response.decisions(), [Decision::deny()]);
    Ok(())
}
