use std::error::Error;
use std::fmt;
use std::future::Future;
use std::mem;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use axum::Json;
use axum::body::Body;
use axum::response::{IntoResponse, Response};
use http::request::Parts;
use http::{Method, Request, StatusCode};
use http_body_util::LengthLimitError;
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;
use tower::{Layer, Service};
use zengate_axum::DecisionPoint;

use crate::binding::{Binding, Caller, Identify};
use crate::operation::Operation;

pub const FORBIDDEN: i64 = -32003;
const PARSE_ERROR: i64 = -32700;
const INVALID_REQUEST: i64 = -32600;
const DEFAULT_MAX_BODY_BYTES: usize = 4 * 1024 * 1024;
const DEFAULT_MAX_EVALUATIONS: usize = 100;

#[derive(Debug, Clone)]
struct Config {
    binding: Binding,
    allowed: Vec<String>,
    max_body_bytes: usize,
    max_evaluations: usize,
}

pub struct McpGuardLayer<D, I> {
    decision_point: Arc<D>,
    identify: Arc<I>,
    config: Arc<Config>,
}

impl<D: DecisionPoint, I: Identify> McpGuardLayer<D, I> {
    pub fn new(decision_point: D, binding: Binding, identify: I) -> Self {
        Self {
            decision_point: Arc::new(decision_point),
            identify: Arc::new(identify),
            config: Arc::new(Config {
                binding,
                allowed: Vec::new(),
                max_body_bytes: DEFAULT_MAX_BODY_BYTES,
                max_evaluations: DEFAULT_MAX_EVALUATIONS,
            }),
        }
    }

    pub fn allow_method(mut self, method: impl Into<String>) -> Self {
        Arc::make_mut(&mut self.config).allowed.push(method.into());
        self
    }

    pub fn max_body_bytes(mut self, max_body_bytes: usize) -> Self {
        Arc::make_mut(&mut self.config).max_body_bytes = max_body_bytes;
        self
    }

    pub fn max_evaluations(mut self, max_evaluations: usize) -> Self {
        Arc::make_mut(&mut self.config).max_evaluations = max_evaluations;
        self
    }
}

impl<D, I> Clone for McpGuardLayer<D, I> {
    fn clone(&self) -> Self {
        Self {
            decision_point: Arc::clone(&self.decision_point),
            identify: Arc::clone(&self.identify),
            config: Arc::clone(&self.config),
        }
    }
}

impl<D, I> fmt::Debug for McpGuardLayer<D, I> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("McpGuardLayer")
            .field("server", &self.config.binding.server())
            .finish_non_exhaustive()
    }
}

impl<S, D, I> Layer<S> for McpGuardLayer<D, I> {
    type Service = McpGuard<S, D, I>;

    fn layer(&self, inner: S) -> Self::Service {
        McpGuard {
            inner,
            decision_point: Arc::clone(&self.decision_point),
            identify: Arc::clone(&self.identify),
            config: Arc::clone(&self.config),
        }
    }
}

pub struct McpGuard<S, D, I> {
    inner: S,
    decision_point: Arc<D>,
    identify: Arc<I>,
    config: Arc<Config>,
}

impl<S: Clone, D, I> Clone for McpGuard<S, D, I> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            decision_point: Arc::clone(&self.decision_point),
            identify: Arc::clone(&self.identify),
            config: Arc::clone(&self.config),
        }
    }
}

impl<S, D, I> fmt::Debug for McpGuard<S, D, I> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("McpGuard")
            .field("server", &self.config.binding.server())
            .finish_non_exhaustive()
    }
}

impl<S, D, I> Service<Request<Body>> for McpGuard<S, D, I>
where
    S: Service<Request<Body>> + Clone + Send + 'static,
    S::Response: IntoResponse,
    S::Future: Send + 'static,
    D: DecisionPoint,
    I: Identify,
{
    type Response = Response;
    type Error = S::Error;
    type Future = Pin<Box<dyn Future<Output = Result<Response, S::Error>> + Send>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, request: Request<Body>) -> Self::Future {
        let ready = self.inner.clone();
        let mut inner = mem::replace(&mut self.inner, ready);
        let decision_point = Arc::clone(&self.decision_point);
        let identify = Arc::clone(&self.identify);
        let config = Arc::clone(&self.config);
        Box::pin(async move {
            if request.method() != Method::POST {
                return Ok(inner.call(request).await?.into_response());
            }
            let (parts, body) = request.into_parts();
            let bytes = match axum::body::to_bytes(body, config.max_body_bytes).await {
                Ok(bytes) => bytes,
                Err(error) if is_length_limit(&error) => {
                    return Ok(StatusCode::PAYLOAD_TOO_LARGE.into_response());
                }
                Err(_) => return Ok(StatusCode::BAD_REQUEST.into_response()),
            };
            let message = match Message::parse(&bytes) {
                Ok(message) => message,
                Err(code) => return Ok(rejected(code)),
            };
            let gate = Gate {
                decision_point: &*decision_point,
                identify: &*identify,
                config: &config,
                parts: &parts,
            };
            if gate.permits(&message).await {
                drop(message);
                let request = Request::from_parts(parts, Body::from(bytes));
                Ok(inner.call(request).await?.into_response())
            } else {
                Ok(forbidden(&message))
            }
        })
    }
}

fn is_length_limit(error: &axum::Error) -> bool {
    let mut source: Option<&(dyn Error + 'static)> = Some(error);
    while let Some(error) = source {
        if error.is::<LengthLimitError>() {
            return true;
        }
        source = error.source();
    }
    false
}

#[derive(Debug, Deserialize)]
struct Envelope<'a> {
    #[serde(borrow)]
    id: Option<&'a RawValue>,
    method: Option<String>,
    #[serde(borrow)]
    params: Option<&'a RawValue>,
}

#[derive(Debug)]
struct Message<'a> {
    batch: bool,
    items: Vec<Envelope<'a>>,
}

impl<'a> Message<'a> {
    fn parse(bytes: &'a [u8]) -> Result<Self, i64> {
        let raw: &RawValue = serde_json::from_slice(bytes).map_err(|_| PARSE_ERROR)?;
        let text = raw.get();
        let (batch, items) = if text.starts_with('[') {
            let items: Vec<&RawValue> = serde_json::from_str(text).map_err(|_| INVALID_REQUEST)?;
            (true, items)
        } else {
            (false, vec![raw])
        };
        let items = items
            .into_iter()
            .map(|item| {
                if !item.get().starts_with('{') {
                    return Err(INVALID_REQUEST);
                }
                serde_json::from_str::<Envelope<'a>>(item.get()).map_err(|_| INVALID_REQUEST)
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { batch, items })
    }
}

struct Gate<'a, D, I> {
    decision_point: &'a D,
    identify: &'a I,
    config: &'a Config,
    parts: &'a Parts,
}

impl<D: DecisionPoint, I: Identify> Gate<'_, D, I> {
    async fn permits(&self, message: &Message<'_>) -> bool {
        let mut operations = Vec::new();
        for item in &message.items {
            let Some(method) = item.method.as_deref() else {
                continue;
            };
            let operation = if self.config.allowed.iter().any(|allowed| allowed == method) {
                Operation::Protocol
            } else {
                Operation::classify(method, item.params.map(RawValue::get))
            };
            if operation.needs_authorization() {
                operations.push((method, operation));
            }
        }
        if operations.is_empty() {
            return true;
        }
        if operations.len() > self.config.max_evaluations {
            tracing::debug!(
                count = operations.len(),
                max = self.config.max_evaluations,
                "too many operations in one message, denying"
            );
            return false;
        }
        let caller = self.identify.identify(self.parts);
        for (method, operation) in &operations {
            if !self.decide(caller.as_ref(), operation, method).await {
                return false;
            }
        }
        true
    }

    async fn decide(&self, caller: Option<&Caller>, operation: &Operation, method: &str) -> bool {
        let server = self.config.binding.server();
        let Some(caller) = caller else {
            tracing::debug!(%method, %server, "no caller identified, denying");
            return false;
        };
        let Some(evaluation) = self.config.binding.evaluation(caller, operation) else {
            tracing::debug!(%method, %server, "method not authorizable, denying");
            return false;
        };
        match self.decision_point.decide(&evaluation).await {
            Ok(decision) if decision.is_permit() => true,
            Ok(_) => {
                tracing::debug!(%method, %server, "pdp denied");
                false
            }
            Err(error) => {
                tracing::warn!(%error, %method, %server, "pdp evaluation failed, denying");
                false
            }
        }
    }
}

#[derive(Debug, Serialize)]
struct RpcError<'a> {
    jsonrpc: &'static str,
    id: &'a RawValue,
    error: ErrorBody,
}

#[derive(Debug, Serialize)]
struct ErrorBody {
    code: i64,
    message: &'static str,
}

fn rpc_error<'a>(id: &'a RawValue, code: i64, message: &'static str) -> RpcError<'a> {
    RpcError {
        jsonrpc: "2.0",
        id,
        error: ErrorBody { code, message },
    }
}

fn rejected(code: i64) -> Response {
    let message = if code == PARSE_ERROR {
        "Parse error"
    } else {
        "Invalid Request"
    };
    (
        StatusCode::BAD_REQUEST,
        Json(rpc_error(RawValue::NULL, code, message)),
    )
        .into_response()
}

fn forbidden(message: &Message<'_>) -> Response {
    let errors: Vec<RpcError<'_>> = message
        .items
        .iter()
        .filter(|item| item.method.is_some())
        .filter_map(|item| item.id)
        .map(|id| rpc_error(id, FORBIDDEN, "Forbidden"))
        .collect();
    match (message.batch, errors.as_slice()) {
        (_, []) => StatusCode::ACCEPTED.into_response(),
        (false, [error]) => Json(error).into_response(),
        _ => Json(errors).into_response(),
    }
}
