use serde_json::{Map, Value, json};
use zengate_types::{
    Decision, EvaluationsRequest, EvaluationsResponse, ResolveError, ResolvedEvaluations,
};

use crate::pdp::{ErrorKind, Pdp, PdpError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub max_body_bytes: usize,
    pub max_evaluations: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_body_bytes: 256 * 1024,
            max_evaluations: 100,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum BatchError<E> {
    #[error(transparent)]
    Resolve(#[from] ResolveError),
    #[error("request has {count} evaluations, the limit is {limit}")]
    TooManyEvaluations { count: usize, limit: usize },
    #[error("evaluation failed")]
    Pdp(#[source] E),
}

pub async fn evaluate_batch<P: Pdp>(
    pdp: &P,
    request: &EvaluationsRequest,
    limits: &Limits,
) -> Result<EvaluationsResponse, BatchError<P::Error>> {
    let count = request.len();
    if count > limits.max_evaluations {
        return Err(BatchError::TooManyEvaluations {
            count,
            limit: limits.max_evaluations,
        });
    }
    let items = match request.resolve()? {
        ResolvedEvaluations::Single(single) => {
            return pdp
                .evaluate(single)
                .await
                .map(EvaluationsResponse::Single)
                .map_err(BatchError::Pdp);
        }
        ResolvedEvaluations::Batch(items) => items,
    };
    let semantic = request.semantic();
    let mut evaluations = Vec::with_capacity(items.len());
    for item in items {
        let decision = match pdp.evaluate(item).await {
            Ok(decision) => decision,
            Err(error) => failure_decision(&error),
        };
        let stop = semantic.stops_after(&decision);
        evaluations.push(decision);
        if stop {
            break;
        }
    }
    Ok(EvaluationsResponse::Batch { evaluations })
}

pub(crate) fn failure_decision<E: PdpError>(error: &E) -> Decision {
    let kind = error.kind();
    let message = match kind {
        ErrorKind::BadRequest => error.to_string(),
        ErrorKind::Internal => {
            tracing::error!(error = %error, "evaluation failed");
            "internal error".to_owned()
        }
    };
    let mut context = Map::new();
    context.insert(
        "error".to_owned(),
        json!({ "status": kind.status(), "message": Value::String(message) }),
    );
    Decision::deny().with_context(context)
}
