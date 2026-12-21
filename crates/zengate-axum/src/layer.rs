use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll};

use axum::body::Body;
use axum::extract::{FromRequestParts, RawPathParams};
use axum::response::{IntoResponse, Response};
use http::{Request, StatusCode};
use tower::{Layer, Service};

use crate::decision_point::DecisionPoint;
use crate::mapper::{Mapper, RequestView};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Denial {
    Unmapped,
    Denied,
    Failed,
}

fn forbidden(_: Denial) -> Response {
    StatusCode::FORBIDDEN.into_response()
}

pub struct PepLayer<D, M> {
    decision_point: Arc<D>,
    mapper: Arc<M>,
    on_denial: fn(Denial) -> Response,
}

impl<D: DecisionPoint, M: Mapper> PepLayer<D, M> {
    pub fn new(decision_point: D, mapper: M) -> Self {
        Self {
            decision_point: Arc::new(decision_point),
            mapper: Arc::new(mapper),
            on_denial: forbidden,
        }
    }

    pub fn on_denial(mut self, on_denial: fn(Denial) -> Response) -> Self {
        self.on_denial = on_denial;
        self
    }
}

impl<D, M> Clone for PepLayer<D, M> {
    fn clone(&self) -> Self {
        Self {
            decision_point: Arc::clone(&self.decision_point),
            mapper: Arc::clone(&self.mapper),
            on_denial: self.on_denial,
        }
    }
}

impl<D, M> fmt::Debug for PepLayer<D, M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PepLayer").finish_non_exhaustive()
    }
}

impl<S, D, M> Layer<S> for PepLayer<D, M> {
    type Service = Pep<S, D, M>;

    fn layer(&self, inner: S) -> Self::Service {
        Pep {
            inner,
            decision_point: Arc::clone(&self.decision_point),
            mapper: Arc::clone(&self.mapper),
            on_denial: self.on_denial,
        }
    }
}

pub struct Pep<S, D, M> {
    inner: S,
    decision_point: Arc<D>,
    mapper: Arc<M>,
    on_denial: fn(Denial) -> Response,
}

impl<S: Clone, D, M> Clone for Pep<S, D, M> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            decision_point: Arc::clone(&self.decision_point),
            mapper: Arc::clone(&self.mapper),
            on_denial: self.on_denial,
        }
    }
}

impl<S, D, M> fmt::Debug for Pep<S, D, M> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Pep").finish_non_exhaustive()
    }
}

impl<S, D, M> Service<Request<Body>> for Pep<S, D, M>
where
    S: Service<Request<Body>> + Clone + Send + 'static,
    S::Response: IntoResponse,
    S::Future: Send + 'static,
    D: DecisionPoint,
    M: Mapper,
{
    type Response = Response;
    type Error = S::Error;
    type Future = Pin<Box<dyn Future<Output = Result<Response, S::Error>> + Send>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, request: Request<Body>) -> Self::Future {
        let ready = self.inner.clone();
        let mut inner = std::mem::replace(&mut self.inner, ready);
        let decision_point = Arc::clone(&self.decision_point);
        let mapper = Arc::clone(&self.mapper);
        let on_denial = self.on_denial;
        Box::pin(async move {
            let (mut parts, body) = request.into_parts();
            let params = RawPathParams::from_request_parts(&mut parts, &())
                .await
                .ok();
            let Some(evaluation) = mapper.map(&RequestView::new(&parts, params.as_ref())) else {
                tracing::debug!(path = %parts.uri.path(), "request not mapped to an evaluation, denying");
                return Ok(on_denial(Denial::Unmapped));
            };
            drop(params);
            match decision_point.decide(&evaluation).await {
                Ok(decision) if decision.is_permit() => {
                    parts.extensions.insert(decision);
                    let response = inner.call(Request::from_parts(parts, body)).await?;
                    Ok(response.into_response())
                }
                Ok(_) => {
                    tracing::debug!(
                        action = %evaluation.action.name,
                        resource_type = %evaluation.resource.kind,
                        "pdp denied"
                    );
                    Ok(on_denial(Denial::Denied))
                }
                Err(error) => {
                    tracing::warn!(%error, "pdp evaluation failed, denying");
                    Ok(on_denial(Denial::Failed))
                }
            }
        })
    }
}
