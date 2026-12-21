#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExampleKind {
    Subject,
    Resource,
    Action,
    Context,
    Decision,
    EvaluationRequest,
    EvaluationsRequest,
    EvaluationsResponse,
    SubjectSearchRequest,
    ResourceSearchRequest,
    ActionSearchRequest,
    SubjectSearchResponse,
    ResourceSearchResponse,
    ActionSearchResponse,
    Metadata,
}

#[derive(Debug, Clone, Copy)]
pub struct Example {
    pub section: &'static str,
    pub name: &'static str,
    pub kind: ExampleKind,
    pub json: &'static str,
}

pub const S5_1_2_FIG01_SUBJECT: Example = Example {
    section: "5.1.2",
    name: "fig01-subject",
    kind: ExampleKind::Subject,
    json: include_str!("../fixtures/spec/5.1.2-fig01-subject.json"),
};

pub const S5_1_2_FIG02_SUBJECT_PROPERTIES: Example = Example {
    section: "5.1.2",
    name: "fig02-subject-properties",
    kind: ExampleKind::Subject,
    json: include_str!("../fixtures/spec/5.1.2-fig02-subject-properties.json"),
};

pub const S5_1_2_FIG03_SUBJECT_IP_DEVICE: Example = Example {
    section: "5.1.2",
    name: "fig03-subject-ip-device",
    kind: ExampleKind::Subject,
    json: include_str!("../fixtures/spec/5.1.2-fig03-subject-ip-device.json"),
};

pub const S5_2_2_FIG04_RESOURCE: Example = Example {
    section: "5.2.2",
    name: "fig04-resource",
    kind: ExampleKind::Resource,
    json: include_str!("../fixtures/spec/5.2.2-fig04-resource.json"),
};

pub const S5_2_2_FIG05_RESOURCE_PROPERTIES: Example = Example {
    section: "5.2.2",
    name: "fig05-resource-properties",
    kind: ExampleKind::Resource,
    json: include_str!("../fixtures/spec/5.2.2-fig05-resource-properties.json"),
};

pub const S5_3_2_FIG06_ACTION: Example = Example {
    section: "5.3.2",
    name: "fig06-action",
    kind: ExampleKind::Action,
    json: include_str!("../fixtures/spec/5.3.2-fig06-action.json"),
};

pub const S5_3_2_FIG07_ACTION_PROPERTIES: Example = Example {
    section: "5.3.2",
    name: "fig07-action-properties",
    kind: ExampleKind::Action,
    json: include_str!("../fixtures/spec/5.3.2-fig07-action-properties.json"),
};

pub const S5_4_1_FIG08_CONTEXT: Example = Example {
    section: "5.4.1",
    name: "fig08-context",
    kind: ExampleKind::Context,
    json: include_str!("../fixtures/spec/5.4.1-fig08-context.json"),
};

pub const S5_4_1_FIG09_CONTEXT_SCHEMA: Example = Example {
    section: "5.4.1",
    name: "fig09-context-schema",
    kind: ExampleKind::Context,
    json: include_str!("../fixtures/spec/5.4.1-fig09-context-schema.json"),
};

pub const S5_5_FIG10_DECISION: Example = Example {
    section: "5.5",
    name: "fig10-decision",
    kind: ExampleKind::Decision,
    json: include_str!("../fixtures/spec/5.5-fig10-decision.json"),
};

pub const S5_5_2_1_FIG11_DECISION_REASON: Example = Example {
    section: "5.5.2.1",
    name: "fig11-decision-reason",
    kind: ExampleKind::Decision,
    json: include_str!("../fixtures/spec/5.5.2.1-fig11-decision-reason.json"),
};

pub const S5_5_2_2_FIG12_DECISION_ENVIRONMENT: Example = Example {
    section: "5.5.2.2",
    name: "fig12-decision-environment",
    kind: ExampleKind::Decision,
    json: include_str!("../fixtures/spec/5.5.2.2-fig12-decision-environment.json"),
};

pub const S5_5_2_3_FIG13_DECISION_STEP_UP: Example = Example {
    section: "5.5.2.3",
    name: "fig13-decision-step-up",
    kind: ExampleKind::Decision,
    json: include_str!("../fixtures/spec/5.5.2.3-fig13-decision-step-up.json"),
};

pub const S6_1_1_FIG14_EVALUATION_REQUEST: Example = Example {
    section: "6.1.1",
    name: "fig14-evaluation-request",
    kind: ExampleKind::EvaluationRequest,
    json: include_str!("../fixtures/spec/6.1.1-fig14-evaluation-request.json"),
};

pub const S7_1_EVALUATIONS_REQUEST: Example = Example {
    section: "7.1",
    name: "evaluations-request",
    kind: ExampleKind::EvaluationsRequest,
    json: include_str!("../fixtures/spec/7.1-evaluations-request.json"),
};

pub const S7_1_1_EVALUATIONS_REQUEST_DEFAULT_ACTION: Example = Example {
    section: "7.1.1",
    name: "evaluations-request-default-action",
    kind: ExampleKind::EvaluationsRequest,
    json: include_str!("../fixtures/spec/7.1.1-evaluations-request-default-action.json"),
};

pub const S7_1_1_EVALUATIONS_REQUEST_DEFAULT_SUBJECT: Example = Example {
    section: "7.1.1",
    name: "evaluations-request-default-subject",
    kind: ExampleKind::EvaluationsRequest,
    json: include_str!("../fixtures/spec/7.1.1-evaluations-request-default-subject.json"),
};

pub const S7_1_2_EVALUATIONS_REQUEST_OPTIONS: Example = Example {
    section: "7.1.2",
    name: "evaluations-request-options",
    kind: ExampleKind::EvaluationsRequest,
    json: include_str!("../fixtures/spec/7.1.2-evaluations-request-options.json"),
};

pub const S7_1_2_1_1_DENY_ON_FIRST_DENY_REQUEST: Example = Example {
    section: "7.1.2.1.1",
    name: "deny-on-first-deny-request",
    kind: ExampleKind::EvaluationsRequest,
    json: include_str!("../fixtures/spec/7.1.2.1.1-deny-on-first-deny-request.json"),
};

pub const S7_1_2_1_1_DENY_ON_FIRST_DENY_RESPONSE: Example = Example {
    section: "7.1.2.1.1",
    name: "deny-on-first-deny-response",
    kind: ExampleKind::EvaluationsResponse,
    json: include_str!("../fixtures/spec/7.1.2.1.1-deny-on-first-deny-response.json"),
};

pub const S7_1_2_1_1_EXECUTE_ALL_REQUEST: Example = Example {
    section: "7.1.2.1.1",
    name: "execute-all-request",
    kind: ExampleKind::EvaluationsRequest,
    json: include_str!("../fixtures/spec/7.1.2.1.1-execute-all-request.json"),
};

pub const S7_1_2_1_1_EXECUTE_ALL_RESPONSE: Example = Example {
    section: "7.1.2.1.1",
    name: "execute-all-response",
    kind: ExampleKind::EvaluationsResponse,
    json: include_str!("../fixtures/spec/7.1.2.1.1-execute-all-response.json"),
};

pub const S7_1_2_1_1_PERMIT_ON_FIRST_PERMIT_REQUEST: Example = Example {
    section: "7.1.2.1.1",
    name: "permit-on-first-permit-request",
    kind: ExampleKind::EvaluationsRequest,
    json: include_str!("../fixtures/spec/7.1.2.1.1-permit-on-first-permit-request.json"),
};

pub const S7_1_2_1_1_PERMIT_ON_FIRST_PERMIT_RESPONSE: Example = Example {
    section: "7.1.2.1.1",
    name: "permit-on-first-permit-response",
    kind: ExampleKind::EvaluationsResponse,
    json: include_str!("../fixtures/spec/7.1.2.1.1-permit-on-first-permit-response.json"),
};

pub const S7_2_EVALUATIONS_RESPONSE: Example = Example {
    section: "7.2",
    name: "evaluations-response",
    kind: ExampleKind::EvaluationsResponse,
    json: include_str!("../fixtures/spec/7.2-evaluations-response.json"),
};

pub const S7_2_1_EVALUATIONS_RESPONSE_ERROR: Example = Example {
    section: "7.2.1",
    name: "evaluations-response-error",
    kind: ExampleKind::EvaluationsResponse,
    json: include_str!("../fixtures/spec/7.2.1-evaluations-response-error.json"),
};

pub const S8_2_3_FIG15_SEARCH_REQUEST_PAGE_LIMIT: Example = Example {
    section: "8.2.3",
    name: "fig15-search-request-page-limit",
    kind: ExampleKind::ResourceSearchRequest,
    json: include_str!("../fixtures/spec/8.2.3-fig15-search-request-page-limit.json"),
};

pub const S8_2_3_FIG16_SEARCH_RESPONSE_PAGE_1: Example = Example {
    section: "8.2.3",
    name: "fig16-search-response-page-1",
    kind: ExampleKind::ResourceSearchResponse,
    json: include_str!("../fixtures/spec/8.2.3-fig16-search-response-page-1.json"),
};

pub const S8_2_3_FIG17_SEARCH_REQUEST_PAGE_TOKEN: Example = Example {
    section: "8.2.3",
    name: "fig17-search-request-page-token",
    kind: ExampleKind::ResourceSearchRequest,
    json: include_str!("../fixtures/spec/8.2.3-fig17-search-request-page-token.json"),
};

pub const S8_2_3_FIG18_SEARCH_RESPONSE_PAGE_LAST: Example = Example {
    section: "8.2.3",
    name: "fig18-search-response-page-last",
    kind: ExampleKind::ResourceSearchResponse,
    json: include_str!("../fixtures/spec/8.2.3-fig18-search-response-page-last.json"),
};

pub const S8_3_FIG19_SEARCH_RESPONSE_CONTEXT: Example = Example {
    section: "8.3",
    name: "fig19-search-response-context",
    kind: ExampleKind::ResourceSearchResponse,
    json: include_str!("../fixtures/spec/8.3-fig19-search-response-context.json"),
};

pub const S8_4_2_FIG20_SUBJECT_SEARCH_REQUEST: Example = Example {
    section: "8.4.2",
    name: "fig20-subject-search-request",
    kind: ExampleKind::SubjectSearchRequest,
    json: include_str!("../fixtures/spec/8.4.2-fig20-subject-search-request.json"),
};

pub const S8_4_2_FIG21_SUBJECT_SEARCH_RESPONSE: Example = Example {
    section: "8.4.2",
    name: "fig21-subject-search-response",
    kind: ExampleKind::SubjectSearchResponse,
    json: include_str!("../fixtures/spec/8.4.2-fig21-subject-search-response.json"),
};

pub const S8_5_2_FIG22_RESOURCE_SEARCH_REQUEST: Example = Example {
    section: "8.5.2",
    name: "fig22-resource-search-request",
    kind: ExampleKind::ResourceSearchRequest,
    json: include_str!("../fixtures/spec/8.5.2-fig22-resource-search-request.json"),
};

pub const S8_5_2_FIG23_RESOURCE_SEARCH_RESPONSE: Example = Example {
    section: "8.5.2",
    name: "fig23-resource-search-response",
    kind: ExampleKind::ResourceSearchResponse,
    json: include_str!("../fixtures/spec/8.5.2-fig23-resource-search-response.json"),
};

pub const S8_6_2_FIG24_ACTION_SEARCH_REQUEST: Example = Example {
    section: "8.6.2",
    name: "fig24-action-search-request",
    kind: ExampleKind::ActionSearchRequest,
    json: include_str!("../fixtures/spec/8.6.2-fig24-action-search-request.json"),
};

pub const S8_6_2_FIG25_ACTION_SEARCH_RESPONSE: Example = Example {
    section: "8.6.2",
    name: "fig25-action-search-response",
    kind: ExampleKind::ActionSearchResponse,
    json: include_str!("../fixtures/spec/8.6.2-fig25-action-search-response.json"),
};

pub const S9_2_2_METADATA_RESPONSE: Example = Example {
    section: "9.2.2",
    name: "metadata-response",
    kind: ExampleKind::Metadata,
    json: include_str!("../fixtures/spec/9.2.2-metadata-response.json"),
};

pub const S10_1_4_FIG28_EVALUATION_REQUEST: Example = Example {
    section: "10.1.4",
    name: "fig28-evaluation-request",
    kind: ExampleKind::EvaluationRequest,
    json: include_str!("../fixtures/spec/10.1.4-fig28-evaluation-request.json"),
};

pub const S10_1_4_FIG29_EVALUATION_RESPONSE: Example = Example {
    section: "10.1.4",
    name: "fig29-evaluation-response",
    kind: ExampleKind::Decision,
    json: include_str!("../fixtures/spec/10.1.4-fig29-evaluation-response.json"),
};

pub const S10_1_4_FIG30_EVALUATIONS_REQUEST: Example = Example {
    section: "10.1.4",
    name: "fig30-evaluations-request",
    kind: ExampleKind::EvaluationsRequest,
    json: include_str!("../fixtures/spec/10.1.4-fig30-evaluations-request.json"),
};

pub const S10_1_4_FIG31_EVALUATIONS_RESPONSE: Example = Example {
    section: "10.1.4",
    name: "fig31-evaluations-response",
    kind: ExampleKind::EvaluationsResponse,
    json: include_str!("../fixtures/spec/10.1.4-fig31-evaluations-response.json"),
};

pub const S10_1_4_FIG32_SUBJECT_SEARCH_REQUEST: Example = Example {
    section: "10.1.4",
    name: "fig32-subject-search-request",
    kind: ExampleKind::SubjectSearchRequest,
    json: include_str!("../fixtures/spec/10.1.4-fig32-subject-search-request.json"),
};

pub const S10_1_4_FIG33_SUBJECT_SEARCH_RESPONSE: Example = Example {
    section: "10.1.4",
    name: "fig33-subject-search-response",
    kind: ExampleKind::SubjectSearchResponse,
    json: include_str!("../fixtures/spec/10.1.4-fig33-subject-search-response.json"),
};

pub const S10_1_4_FIG34_RESOURCE_SEARCH_REQUEST: Example = Example {
    section: "10.1.4",
    name: "fig34-resource-search-request",
    kind: ExampleKind::ResourceSearchRequest,
    json: include_str!("../fixtures/spec/10.1.4-fig34-resource-search-request.json"),
};

pub const S10_1_4_FIG35_RESOURCE_SEARCH_RESPONSE: Example = Example {
    section: "10.1.4",
    name: "fig35-resource-search-response",
    kind: ExampleKind::ResourceSearchResponse,
    json: include_str!("../fixtures/spec/10.1.4-fig35-resource-search-response.json"),
};

pub const S10_1_4_FIG36_ACTION_SEARCH_REQUEST: Example = Example {
    section: "10.1.4",
    name: "fig36-action-search-request",
    kind: ExampleKind::ActionSearchRequest,
    json: include_str!("../fixtures/spec/10.1.4-fig36-action-search-request.json"),
};

pub const S10_1_4_FIG37_ACTION_SEARCH_RESPONSE: Example = Example {
    section: "10.1.4",
    name: "fig37-action-search-response",
    kind: ExampleKind::ActionSearchResponse,
    json: include_str!("../fixtures/spec/10.1.4-fig37-action-search-response.json"),
};

pub const ALL: &[Example] = &[
    S5_1_2_FIG01_SUBJECT,
    S5_1_2_FIG02_SUBJECT_PROPERTIES,
    S5_1_2_FIG03_SUBJECT_IP_DEVICE,
    S5_2_2_FIG04_RESOURCE,
    S5_2_2_FIG05_RESOURCE_PROPERTIES,
    S5_3_2_FIG06_ACTION,
    S5_3_2_FIG07_ACTION_PROPERTIES,
    S5_4_1_FIG08_CONTEXT,
    S5_4_1_FIG09_CONTEXT_SCHEMA,
    S5_5_FIG10_DECISION,
    S5_5_2_1_FIG11_DECISION_REASON,
    S5_5_2_2_FIG12_DECISION_ENVIRONMENT,
    S5_5_2_3_FIG13_DECISION_STEP_UP,
    S6_1_1_FIG14_EVALUATION_REQUEST,
    S7_1_EVALUATIONS_REQUEST,
    S7_1_1_EVALUATIONS_REQUEST_DEFAULT_ACTION,
    S7_1_1_EVALUATIONS_REQUEST_DEFAULT_SUBJECT,
    S7_1_2_EVALUATIONS_REQUEST_OPTIONS,
    S7_1_2_1_1_DENY_ON_FIRST_DENY_REQUEST,
    S7_1_2_1_1_DENY_ON_FIRST_DENY_RESPONSE,
    S7_1_2_1_1_EXECUTE_ALL_REQUEST,
    S7_1_2_1_1_EXECUTE_ALL_RESPONSE,
    S7_1_2_1_1_PERMIT_ON_FIRST_PERMIT_REQUEST,
    S7_1_2_1_1_PERMIT_ON_FIRST_PERMIT_RESPONSE,
    S7_2_EVALUATIONS_RESPONSE,
    S7_2_1_EVALUATIONS_RESPONSE_ERROR,
    S8_2_3_FIG15_SEARCH_REQUEST_PAGE_LIMIT,
    S8_2_3_FIG16_SEARCH_RESPONSE_PAGE_1,
    S8_2_3_FIG17_SEARCH_REQUEST_PAGE_TOKEN,
    S8_2_3_FIG18_SEARCH_RESPONSE_PAGE_LAST,
    S8_3_FIG19_SEARCH_RESPONSE_CONTEXT,
    S8_4_2_FIG20_SUBJECT_SEARCH_REQUEST,
    S8_4_2_FIG21_SUBJECT_SEARCH_RESPONSE,
    S8_5_2_FIG22_RESOURCE_SEARCH_REQUEST,
    S8_5_2_FIG23_RESOURCE_SEARCH_RESPONSE,
    S8_6_2_FIG24_ACTION_SEARCH_REQUEST,
    S8_6_2_FIG25_ACTION_SEARCH_RESPONSE,
    S9_2_2_METADATA_RESPONSE,
    S10_1_4_FIG28_EVALUATION_REQUEST,
    S10_1_4_FIG29_EVALUATION_RESPONSE,
    S10_1_4_FIG30_EVALUATIONS_REQUEST,
    S10_1_4_FIG31_EVALUATIONS_RESPONSE,
    S10_1_4_FIG32_SUBJECT_SEARCH_REQUEST,
    S10_1_4_FIG33_SUBJECT_SEARCH_RESPONSE,
    S10_1_4_FIG34_RESOURCE_SEARCH_REQUEST,
    S10_1_4_FIG35_RESOURCE_SEARCH_RESPONSE,
    S10_1_4_FIG36_ACTION_SEARCH_REQUEST,
    S10_1_4_FIG37_ACTION_SEARCH_RESPONSE,
];
