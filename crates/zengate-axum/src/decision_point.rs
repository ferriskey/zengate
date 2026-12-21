use std::error::Error;
use std::future::Future;

use zengate_types::{Decision, EvaluationRequest};

pub trait DecisionPoint: Send + Sync + 'static {
    type Error: Error + Send + Sync + 'static;

    fn decide(
        &self,
        request: &EvaluationRequest,
    ) -> impl Future<Output = Result<Decision, Self::Error>> + Send;
}

#[cfg(feature = "client")]
impl<T> DecisionPoint for zengate_client::Client<T>
where
    T: zengate_client::Transport + 'static,
{
    type Error = zengate_client::ClientError;

    fn decide(
        &self,
        request: &EvaluationRequest,
    ) -> impl Future<Output = Result<Decision, Self::Error>> + Send {
        self.evaluate(request)
    }
}

#[cfg(feature = "pdp")]
#[derive(Debug, Clone)]
pub struct Local<P>(pub P);

#[cfg(feature = "pdp")]
impl<P: zengate_pdp::Pdp> DecisionPoint for Local<P> {
    type Error = P::Error;

    fn decide(
        &self,
        request: &EvaluationRequest,
    ) -> impl Future<Output = Result<Decision, Self::Error>> + Send {
        self.0.evaluate(request.view())
    }
}
