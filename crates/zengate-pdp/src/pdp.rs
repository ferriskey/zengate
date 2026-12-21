use std::convert::Infallible;
use std::error::Error;
use std::future::Future;

use zengate_types::{
    Action, ActionSearchRequest, Decision, EvaluationRef, Resource, ResourceSearchRequest,
    SearchResponse, Subject, SubjectSearchRequest,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    BadRequest,
    Internal,
}

impl ErrorKind {
    pub fn status(self) -> u16 {
        match self {
            Self::BadRequest => 400,
            Self::Internal => 500,
        }
    }
}

pub trait PdpError: Error + Send + Sync + 'static {
    fn kind(&self) -> ErrorKind {
        ErrorKind::Internal
    }
}

impl PdpError for Infallible {}

pub trait Pdp: Send + Sync + 'static {
    type Error: PdpError;

    fn evaluate(
        &self,
        request: EvaluationRef<'_>,
    ) -> impl Future<Output = Result<Decision, Self::Error>> + Send;
}

pub trait SubjectSearch: Pdp {
    fn search_subjects(
        &self,
        request: &SubjectSearchRequest,
    ) -> impl Future<Output = Result<SearchResponse<Subject>, Self::Error>> + Send;
}

pub trait ResourceSearch: Pdp {
    fn search_resources(
        &self,
        request: &ResourceSearchRequest,
    ) -> impl Future<Output = Result<SearchResponse<Resource>, Self::Error>> + Send;
}

pub trait ActionSearch: Pdp {
    fn search_actions(
        &self,
        request: &ActionSearchRequest,
    ) -> impl Future<Output = Result<SearchResponse<Action>, Self::Error>> + Send;
}
