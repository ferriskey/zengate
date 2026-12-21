use std::collections::HashSet;

use bytes::Bytes;
use http::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE};
use http::{HeaderValue, Request, StatusCode};
use serde::Serialize;
use serde::de::DeserializeOwned;
use zengate_types::{
    Action, ActionSearchRequest, Decision, EVALUATION_PATH, EVALUATIONS_PATH, EvaluationRequest,
    EvaluationsRequest, EvaluationsResponse, EvaluationsSemantic, PageRequest, PdpIdentifier,
    PdpMetadata, Resource, ResourceSearchRequest, SEARCH_ACTION_PATH, SEARCH_RESOURCE_PATH,
    SEARCH_SUBJECT_PATH, SearchResponse, Subject, SubjectSearchRequest,
};

use crate::error::ClientError;
use crate::token::BearerToken;
use crate::transport::Transport;

const JSON: &str = "application/json";
const ERROR_BODY_PREVIEW: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub max_response_bytes: usize,
    pub max_search_results: usize,
    pub max_search_pages: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_response_bytes: 1024 * 1024,
            max_search_results: 10_000,
            max_search_pages: 100,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Endpoints {
    pub evaluation: String,
    pub evaluations: Option<String>,
    pub search_subject: Option<String>,
    pub search_resource: Option<String>,
    pub search_action: Option<String>,
}

impl Endpoints {
    pub fn defaults(identifier: &PdpIdentifier) -> Self {
        Self {
            evaluation: identifier.endpoint(EVALUATION_PATH),
            evaluations: Some(identifier.endpoint(EVALUATIONS_PATH)),
            search_subject: Some(identifier.endpoint(SEARCH_SUBJECT_PATH)),
            search_resource: Some(identifier.endpoint(SEARCH_RESOURCE_PATH)),
            search_action: Some(identifier.endpoint(SEARCH_ACTION_PATH)),
        }
    }

    pub fn from_metadata(metadata: &PdpMetadata) -> Self {
        Self {
            evaluation: metadata.access_evaluation_endpoint.clone(),
            evaluations: metadata.access_evaluations_endpoint.clone(),
            search_subject: metadata.search_subject_endpoint.clone(),
            search_resource: metadata.search_resource_endpoint.clone(),
            search_action: metadata.search_action_endpoint.clone(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Client<T> {
    transport: T,
    identifier: PdpIdentifier,
    endpoints: Endpoints,
    metadata: Option<PdpMetadata>,
    token: Option<BearerToken>,
    limits: Limits,
}

impl<T: Transport> Client<T> {
    pub fn new(transport: T, identifier: PdpIdentifier) -> Self {
        Self {
            transport,
            endpoints: Endpoints::defaults(&identifier),
            identifier,
            metadata: None,
            token: None,
            limits: Limits::default(),
        }
    }

    pub async fn discover(transport: T, identifier: PdpIdentifier) -> Result<Self, ClientError> {
        let limits = Limits::default();
        let request = Request::get(identifier.well_known_url().as_str())
            .header(ACCEPT, JSON)
            .body(Bytes::new())
            .map_err(|error| ClientError::InvalidRequest(error.to_string()))?;
        let metadata: PdpMetadata = exchange(&transport, &limits, request).await?;
        metadata.validate(&identifier)?;
        Ok(Self {
            transport,
            endpoints: Endpoints::from_metadata(&metadata),
            identifier,
            metadata: Some(metadata),
            token: None,
            limits,
        })
    }

    #[must_use]
    pub fn with_bearer_token(mut self, token: BearerToken) -> Self {
        self.token = Some(token);
        self
    }

    #[must_use]
    pub fn with_limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }

    pub fn identifier(&self) -> &PdpIdentifier {
        &self.identifier
    }

    pub fn endpoints(&self) -> &Endpoints {
        &self.endpoints
    }

    pub fn metadata(&self) -> Option<&PdpMetadata> {
        self.metadata.as_ref()
    }

    pub async fn evaluate(&self, request: &EvaluationRequest) -> Result<Decision, ClientError> {
        self.post(&self.endpoints.evaluation, request).await
    }

    pub async fn is_permitted(&self, request: &EvaluationRequest) -> bool {
        match self.evaluate(request).await {
            Ok(decision) => decision.decision,
            Err(error) => {
                tracing::warn!(error = %error, "authzen evaluation failed, denying");
                false
            }
        }
    }

    pub async fn evaluations(
        &self,
        request: &EvaluationsRequest,
    ) -> Result<EvaluationsResponse, ClientError> {
        let url = self
            .endpoints
            .evaluations
            .as_deref()
            .ok_or(ClientError::Unsupported("access_evaluations"))?;
        let response: EvaluationsResponse = self.post(url, request).await?;
        check_decision_count(request, &response)?;
        Ok(response)
    }

    pub async fn search_subjects(
        &self,
        request: &SubjectSearchRequest,
    ) -> Result<SearchResponse<Subject>, ClientError> {
        self.post(self.search_endpoint(Search::Subject)?, request)
            .await
    }

    pub async fn search_resources(
        &self,
        request: &ResourceSearchRequest,
    ) -> Result<SearchResponse<Resource>, ClientError> {
        self.post(self.search_endpoint(Search::Resource)?, request)
            .await
    }

    pub async fn search_actions(
        &self,
        request: &ActionSearchRequest,
    ) -> Result<SearchResponse<Action>, ClientError> {
        self.post(self.search_endpoint(Search::Action)?, request)
            .await
    }

    pub async fn all_subjects(
        &self,
        request: &SubjectSearchRequest,
    ) -> Result<Vec<Subject>, ClientError> {
        self.collect(self.search_endpoint(Search::Subject)?, request)
            .await
    }

    pub async fn all_resources(
        &self,
        request: &ResourceSearchRequest,
    ) -> Result<Vec<Resource>, ClientError> {
        self.collect(self.search_endpoint(Search::Resource)?, request)
            .await
    }

    pub async fn all_actions(
        &self,
        request: &ActionSearchRequest,
    ) -> Result<Vec<Action>, ClientError> {
        self.collect(self.search_endpoint(Search::Action)?, request)
            .await
    }

    fn search_endpoint(&self, search: Search) -> Result<&str, ClientError> {
        let (endpoint, name) = match search {
            Search::Subject => (&self.endpoints.search_subject, "search_subject"),
            Search::Resource => (&self.endpoints.search_resource, "search_resource"),
            Search::Action => (&self.endpoints.search_action, "search_action"),
        };
        endpoint.as_deref().ok_or(ClientError::Unsupported(name))
    }

    async fn collect<R, E>(&self, url: &str, request: &R) -> Result<Vec<E>, ClientError>
    where
        R: Paged,
        E: DeserializeOwned,
    {
        let mut request = request.clone();
        let mut sent_tokens: HashSet<String> = request
            .page()
            .and_then(|page| page.token.clone())
            .into_iter()
            .collect();
        let mut results = Vec::new();
        for _ in 0..self.limits.max_search_pages {
            let response: SearchResponse<E> = self.post(url, &request).await?;
            let next_token = response.next_token().map(str::to_owned);
            results.extend(response.results);
            if results.len() > self.limits.max_search_results {
                return Err(ClientError::TooManyResults {
                    limit: self.limits.max_search_results,
                });
            }
            let Some(next_token) = next_token else {
                return Ok(results);
            };
            if !sent_tokens.insert(next_token.clone()) {
                return Err(ClientError::RepeatedPageToken);
            }
            request
                .page_mut()
                .get_or_insert_with(PageRequest::default)
                .token = Some(next_token);
        }
        Err(ClientError::TooManyPages {
            limit: self.limits.max_search_pages,
        })
    }

    async fn post<B, R>(&self, url: &str, body: &B) -> Result<R, ClientError>
    where
        B: Serialize,
        R: DeserializeOwned,
    {
        let body = serde_json::to_vec(body).map_err(ClientError::Encode)?;
        let mut builder = Request::post(url)
            .header(CONTENT_TYPE, JSON)
            .header(ACCEPT, JSON);
        if let Some(token) = &self.token {
            let mut value = HeaderValue::from_str(&token.header_value()).map_err(|_| {
                ClientError::InvalidRequest("bearer token is not a valid header value".to_owned())
            })?;
            value.set_sensitive(true);
            builder = builder.header(AUTHORIZATION, value);
        }
        let request = builder
            .body(Bytes::from(body))
            .map_err(|error| ClientError::InvalidRequest(error.to_string()))?;
        exchange(&self.transport, &self.limits, request).await
    }
}

#[derive(Clone, Copy)]
enum Search {
    Subject,
    Resource,
    Action,
}

trait Paged: Serialize + Clone {
    fn page(&self) -> Option<&PageRequest>;
    fn page_mut(&mut self) -> &mut Option<PageRequest>;
}

macro_rules! paged {
    ($($request:ty),*) => {$(
        impl Paged for $request {
            fn page(&self) -> Option<&PageRequest> {
                self.page.as_ref()
            }

            fn page_mut(&mut self) -> &mut Option<PageRequest> {
                &mut self.page
            }
        }
    )*};
}

paged!(
    SubjectSearchRequest,
    ResourceSearchRequest,
    ActionSearchRequest
);

async fn exchange<T, R>(
    transport: &T,
    limits: &Limits,
    request: Request<Bytes>,
) -> Result<R, ClientError>
where
    T: Transport,
    R: DeserializeOwned,
{
    let response = transport.send(request, limits.max_response_bytes).await?;
    let (parts, body) = response.into_parts();
    if body.len() > limits.max_response_bytes {
        return Err(ClientError::ResponseTooLarge {
            limit: limits.max_response_bytes,
        });
    }
    if parts.status != StatusCode::OK {
        let preview = &body[..body.len().min(ERROR_BODY_PREVIEW)];
        return Err(ClientError::Status {
            status: parts.status,
            body: String::from_utf8_lossy(preview).into_owned(),
        });
    }
    let content_type = parts
        .headers
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok());
    let is_json = content_type
        .and_then(|value| value.split(';').next())
        .is_some_and(|mime| mime.trim().eq_ignore_ascii_case(JSON));
    if !is_json {
        return Err(ClientError::ContentType(content_type.map(str::to_owned)));
    }
    serde_json::from_slice(&body).map_err(ClientError::Decode)
}

fn check_decision_count(
    request: &EvaluationsRequest,
    response: &EvaluationsResponse,
) -> Result<(), ClientError> {
    let requested = request.len();
    let decisions = response.decisions();
    let returned = decisions.len();
    let mismatch = ClientError::DecisionCount {
        requested,
        returned,
    };
    let consistent = match (response, requested) {
        (EvaluationsResponse::Single(_), 0) => true,
        (EvaluationsResponse::Single(_), _) => false,
        (EvaluationsResponse::Batch { .. }, 0) => returned == 1,
        (EvaluationsResponse::Batch { .. }, _) => {
            short_circuit_is_consistent(request.semantic(), decisions, requested)
        }
    };
    if consistent { Ok(()) } else { Err(mismatch) }
}

fn short_circuit_is_consistent(
    semantic: EvaluationsSemantic,
    decisions: &[Decision],
    requested: usize,
) -> bool {
    let returned = decisions.len();
    let Some((last, before)) = decisions.split_last() else {
        return false;
    };
    match semantic {
        EvaluationsSemantic::ExecuteAll => returned == requested,
        EvaluationsSemantic::DenyOnFirstDeny => {
            returned <= requested
                && before.iter().all(|decision| decision.decision)
                && (returned == requested || !last.decision)
        }
        EvaluationsSemantic::PermitOnFirstPermit => {
            returned <= requested
                && before.iter().all(|decision| !decision.decision)
                && (returned == requested || last.decision)
        }
    }
}
