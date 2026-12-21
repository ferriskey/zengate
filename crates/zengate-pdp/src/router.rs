use std::sync::Arc;

use axum::Json;
use axum::Router;
use axum::extract::rejection::JsonRejection;
use axum::extract::{DefaultBodyLimit, FromRequest, Request, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use serde::de::DeserializeOwned;
use tower_http::request_id::PropagateRequestIdLayer;
use zengate_types::{
    ActionSearchRequest, EVALUATION_PATH, EVALUATIONS_PATH, EvaluationRequest, EvaluationsRequest,
    PdpIdentifier, PdpMetadata, ResourceSearchRequest, SEARCH_ACTION_PATH, SEARCH_RESOURCE_PATH,
    SEARCH_SUBJECT_PATH, SubjectSearchRequest,
};

use crate::batch::{BatchError, Limits, evaluate_batch};
use crate::pdp::{ActionSearch, ErrorKind, Pdp, PdpError, ResourceSearch, SubjectSearch};

const METADATA_CACHE_CONTROL: &str = "public, max-age=300";

struct Shared<P> {
    pdp: P,
    limits: Limits,
}

type SharedState<P> = State<Arc<Shared<P>>>;

#[must_use]
pub struct PdpRouter<P> {
    pdp: P,
    identifier: PdpIdentifier,
    limits: Limits,
    metadata: PdpMetadata,
    routes: Router<Arc<Shared<P>>>,
}

impl<P> std::fmt::Debug for PdpRouter<P> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PdpRouter")
            .field("identifier", &self.identifier)
            .field("limits", &self.limits)
            .field("metadata", &self.metadata)
            .finish_non_exhaustive()
    }
}

impl<P: Pdp> PdpRouter<P> {
    pub fn new(pdp: P, identifier: PdpIdentifier) -> Self {
        let base = identifier.base_path().to_owned();
        let metadata = PdpMetadata {
            policy_decision_point: identifier.as_str().to_owned(),
            access_evaluation_endpoint: identifier.endpoint(EVALUATION_PATH),
            access_evaluations_endpoint: Some(identifier.endpoint(EVALUATIONS_PATH)),
            search_subject_endpoint: None,
            search_action_endpoint: None,
            search_resource_endpoint: None,
            capabilities: None,
            signed_metadata: None,
        };
        let routes = Router::new()
            .route(&format!("{base}{EVALUATION_PATH}"), post(evaluation::<P>))
            .route(&format!("{base}{EVALUATIONS_PATH}"), post(evaluations::<P>));
        Self {
            pdp,
            identifier,
            limits: Limits::default(),
            metadata,
            routes,
        }
    }

    pub fn limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }

    pub fn capability(mut self, urn: impl Into<String>) -> Self {
        self.metadata
            .capabilities
            .get_or_insert_with(Vec::new)
            .push(urn.into());
        self
    }

    pub fn metadata(&self) -> &PdpMetadata {
        &self.metadata
    }

    pub fn build(self) -> Router {
        let metadata = Arc::new(self.metadata);
        let well_known = self.identifier.well_known_path();
        let shared = Arc::new(Shared {
            pdp: self.pdp,
            limits: self.limits,
        });
        self.routes
            .route(
                &well_known,
                get(move || {
                    let metadata = Arc::clone(&metadata);
                    async move { metadata_response(&metadata) }
                }),
            )
            .layer(DefaultBodyLimit::max(self.limits.max_body_bytes))
            .layer(PropagateRequestIdLayer::x_request_id())
            .with_state(shared)
    }

    fn base_route(&self, path: &str) -> (String, String) {
        (
            format!("{}{path}", self.identifier.base_path()),
            self.identifier.endpoint(path),
        )
    }
}

impl<P: SubjectSearch> PdpRouter<P> {
    pub fn subject_search(mut self) -> Self {
        let (route, endpoint) = self.base_route(SEARCH_SUBJECT_PATH);
        self.metadata.search_subject_endpoint = Some(endpoint);
        self.routes = self.routes.route(&route, post(search_subject::<P>));
        self
    }
}

impl<P: ResourceSearch> PdpRouter<P> {
    pub fn resource_search(mut self) -> Self {
        let (route, endpoint) = self.base_route(SEARCH_RESOURCE_PATH);
        self.metadata.search_resource_endpoint = Some(endpoint);
        self.routes = self.routes.route(&route, post(search_resource::<P>));
        self
    }
}

impl<P: ActionSearch> PdpRouter<P> {
    pub fn action_search(mut self) -> Self {
        let (route, endpoint) = self.base_route(SEARCH_ACTION_PATH);
        self.metadata.search_action_endpoint = Some(endpoint);
        self.routes = self.routes.route(&route, post(search_action::<P>));
        self
    }
}

async fn evaluation<P: Pdp>(
    State(shared): SharedState<P>,
    AuthzenJson(request): AuthzenJson<EvaluationRequest>,
) -> Response {
    match shared.pdp.evaluate(request.view()).await {
        Ok(decision) => Json(decision).into_response(),
        Err(error) => pdp_error_response(&error),
    }
}

async fn evaluations<P: Pdp>(
    State(shared): SharedState<P>,
    AuthzenJson(request): AuthzenJson<EvaluationsRequest>,
) -> Response {
    match evaluate_batch(&shared.pdp, &request, &shared.limits).await {
        Ok(response) => Json(response).into_response(),
        Err(BatchError::Pdp(error)) => pdp_error_response(&error),
        Err(error) => text_response(StatusCode::BAD_REQUEST, error.to_string()),
    }
}

async fn search_subject<P: SubjectSearch>(
    State(shared): SharedState<P>,
    AuthzenJson(request): AuthzenJson<SubjectSearchRequest>,
) -> Response {
    match shared.pdp.search_subjects(&request).await {
        Ok(response) => Json(response).into_response(),
        Err(error) => pdp_error_response(&error),
    }
}

async fn search_resource<P: ResourceSearch>(
    State(shared): SharedState<P>,
    AuthzenJson(request): AuthzenJson<ResourceSearchRequest>,
) -> Response {
    match shared.pdp.search_resources(&request).await {
        Ok(response) => Json(response).into_response(),
        Err(error) => pdp_error_response(&error),
    }
}

async fn search_action<P: ActionSearch>(
    State(shared): SharedState<P>,
    AuthzenJson(request): AuthzenJson<ActionSearchRequest>,
) -> Response {
    match shared.pdp.search_actions(&request).await {
        Ok(response) => Json(response).into_response(),
        Err(error) => pdp_error_response(&error),
    }
}

fn metadata_response(metadata: &PdpMetadata) -> Response {
    let mut response = Json(metadata).into_response();
    response.headers_mut().insert(
        CACHE_CONTROL,
        HeaderValue::from_static(METADATA_CACHE_CONTROL),
    );
    response
}

fn pdp_error_response<E: PdpError>(error: &E) -> Response {
    match error.kind() {
        ErrorKind::BadRequest => text_response(StatusCode::BAD_REQUEST, error.to_string()),
        ErrorKind::Internal => {
            tracing::error!(error = %error, "pdp request failed");
            text_response(
                StatusCode::INTERNAL_SERVER_ERROR,
                "internal error".to_owned(),
            )
        }
    }
}

fn text_response(status: StatusCode, message: String) -> Response {
    (
        status,
        [(
            CONTENT_TYPE,
            HeaderValue::from_static("text/plain; charset=utf-8"),
        )],
        message,
    )
        .into_response()
}

struct AuthzenJson<T>(T);

impl<S, T> FromRequest<S> for AuthzenJson<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = Response;

    async fn from_request(request: Request, state: &S) -> Result<Self, Self::Rejection> {
        match Json::<T>::from_request(request, state).await {
            Ok(Json(value)) => Ok(Self(value)),
            Err(rejection) => Err(json_rejection_response(&rejection)),
        }
    }
}

fn json_rejection_response(rejection: &JsonRejection) -> Response {
    let status = match rejection.status() {
        StatusCode::PAYLOAD_TOO_LARGE => StatusCode::PAYLOAD_TOO_LARGE,
        _ => StatusCode::BAD_REQUEST,
    };
    text_response(status, rejection.body_text())
}
