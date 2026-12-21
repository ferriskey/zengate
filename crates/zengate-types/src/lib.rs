#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

mod entity;
mod evaluation;
mod metadata;
mod search;

pub use entity::{
    Action, Context, Decision, Properties, Resource, ResourceQuery, Subject, SubjectQuery,
};
pub use evaluation::{
    EvaluationItem, EvaluationRef, EvaluationRequest, EvaluationsOptions, EvaluationsRequest,
    EvaluationsResponse, EvaluationsSemantic, ResolveError, ResolvedEvaluations,
};
pub use metadata::{MetadataError, PdpIdentifier, PdpMetadata, WELL_KNOWN_PATH};
pub use search::{
    ActionSearchRequest, PageRequest, PageResponse, ResourceSearchRequest, SearchResponse,
    SubjectSearchRequest,
};

pub const EVALUATION_PATH: &str = "/access/v1/evaluation";
pub const EVALUATIONS_PATH: &str = "/access/v1/evaluations";
pub const SEARCH_SUBJECT_PATH: &str = "/access/v1/search/subject";
pub const SEARCH_RESOURCE_PATH: &str = "/access/v1/search/resource";
pub const SEARCH_ACTION_PATH: &str = "/access/v1/search/action";
