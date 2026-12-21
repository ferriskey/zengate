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
use serde_json::{Value, json};
use tower::{Layer, Service};
use zengate_axum::DecisionPoint;

use crate::binding::{Binding, Caller, Identify};
use crate::operation::Operation;

pub const FORBIDDEN: i64 = -32003;
const PARSE_ERROR: i64 = -32700;
const DEFAULT_MAX_BODY_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone)]
struct Config {
    binding: Binding,
    allowed: Vec<String>,
    max_body_bytes: usize,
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
            let Ok(bytes) = axum::body::to_bytes(body, config.max_body_bytes).await else {
                return Ok(StatusCode::PAYLOAD_TOO_LARGE.into_response());
            };
            let Ok(message) = serde_json::from_slice::<Value>(&bytes) else {
                let error = rpc_error(Value::Null, PARSE_ERROR, "Parse error");
                return Ok((StatusCode::BAD_REQUEST, Json(error)).into_response());
            };
            let gate = Gate {
                decision_point: &*decision_point,
                identify: &*identify,
                config: &config,
                parts: &parts,
            };
            if gate.permits(&message).await {
                let request = Request::from_parts(parts, Body::from(bytes));
                Ok(inner.call(request).await?.into_response())
            } else {
                Ok(forbidden(&message))
            }
        })
    }
}

struct Gate<'a, D, I> {
    decision_point: &'a D,
    identify: &'a I,
    config: &'a Config,
    parts: &'a Parts,
}

impl<D: DecisionPoint, I: Identify> Gate<'_, D, I> {
    async fn permits(&self, message: &Value) -> bool {
        let items = match message {
            Value::Array(items) => items.as_slice(),
            single => std::slice::from_ref(single),
        };
        let mut caller: Option<Option<Caller>> = None;
        for item in items {
            let Some(method) = item.get("method").and_then(Value::as_str) else {
                continue;
            };
            let operation = if self.config.allowed.iter().any(|allowed| allowed == method) {
                Operation::Protocol
            } else {
                Operation::classify(method, item.get("params"))
            };
            if !operation.needs_authorization() {
                continue;
            }
            let caller = caller.get_or_insert_with(|| self.identify.identify(self.parts));
            if !self.decide(caller.as_ref(), &operation, method).await {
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

fn rpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": { "code": code, "message": message },
    })
}

fn forbidden(message: &Value) -> Response {
    let error = |item: &Value| {
        let id = item.get("id")?;
        item.get("method")?;
        Some(rpc_error(id.clone(), FORBIDDEN, "Forbidden"))
    };
    let body = match message {
        Value::Array(items) => {
            let errors: Vec<Value> = items.iter().filter_map(error).collect();
            (!errors.is_empty()).then_some(Value::Array(errors))
        }
        single => error(single),
    };
    match body {
        Some(body) => Json(body).into_response(),
        None => StatusCode::ACCEPTED.into_response(),
    }
}
