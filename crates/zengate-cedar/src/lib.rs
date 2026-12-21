#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use std::str::FromStr;

use cedar_policy::{
    Authorizer, Context, Entities, EntityId, EntityTypeName, EntityUid, PolicySet, Request, Schema,
};
use serde_json::Value;
use thiserror::Error;
use zengate_pdp::{ErrorKind, Pdp, PdpError};
use zengate_types::{Decision, EvaluationRef};

const ACTION_TYPE: &str = "Action";

#[derive(Debug, Error)]
pub enum CedarError {
    #[error("{field} type {value:?} is not a valid Cedar entity type")]
    InvalidEntityType { field: &'static str, value: String },
    #[error("namespace {0:?} is not a valid Cedar namespace")]
    InvalidNamespace(String),
    #[error("context is not valid for Cedar: {0}")]
    InvalidContext(String),
    #[error("request does not match the Cedar schema: {0}")]
    InvalidRequest(String),
}

impl PdpError for CedarError {
    fn kind(&self) -> ErrorKind {
        ErrorKind::BadRequest
    }
}

#[derive(Debug)]
pub struct CedarPdp {
    authorizer: Authorizer,
    policies: PolicySet,
    entities: Entities,
    schema: Option<Schema>,
    namespace: Option<String>,
}

impl CedarPdp {
    pub fn new(policies: PolicySet, entities: Entities) -> Self {
        Self {
            authorizer: Authorizer::new(),
            policies,
            entities,
            schema: None,
            namespace: None,
        }
    }

    #[must_use]
    pub fn with_schema(mut self, schema: Schema) -> Self {
        self.schema = Some(schema);
        self
    }

    pub fn with_namespace(mut self, namespace: &str) -> Result<Self, CedarError> {
        EntityTypeName::from_str(&format!("{namespace}::{ACTION_TYPE}"))
            .map_err(|_| CedarError::InvalidNamespace(namespace.to_owned()))?;
        self.namespace = Some(namespace.to_owned());
        Ok(self)
    }

    pub fn request(&self, evaluation: EvaluationRef<'_>) -> Result<Request, CedarError> {
        let principal =
            self.entity_uid("subject", &evaluation.subject.kind, &evaluation.subject.id)?;
        let action = self.entity_uid("action", ACTION_TYPE, &evaluation.action.name)?;
        let resource = self.entity_uid(
            "resource",
            &evaluation.resource.kind,
            &evaluation.resource.id,
        )?;
        let context = match evaluation.context {
            None => Context::empty(),
            Some(context) => Context::from_json_value(
                Value::Object(context.clone()),
                self.schema.as_ref().map(|schema| (schema, &action)),
            )
            .map_err(|error| CedarError::InvalidContext(error.to_string()))?,
        };
        Request::new(principal, action, resource, context, self.schema.as_ref())
            .map_err(|error| CedarError::InvalidRequest(error.to_string()))
    }

    pub fn decide(&self, request: &Request) -> Decision {
        let response = self
            .authorizer
            .is_authorized(request, &self.policies, &self.entities);
        let errors = response.diagnostics().errors().count();
        if errors > 0 {
            tracing::warn!(errors, "cedar policy evaluation errors, denying");
            return Decision::deny();
        }
        match response.decision() {
            cedar_policy::Decision::Allow => Decision::permit(),
            cedar_policy::Decision::Deny => Decision::deny(),
        }
    }

    fn entity_uid(
        &self,
        field: &'static str,
        kind: &str,
        id: &str,
    ) -> Result<EntityUid, CedarError> {
        let qualified = match &self.namespace {
            Some(namespace) => format!("{namespace}::{kind}"),
            None => kind.to_owned(),
        };
        let type_name =
            EntityTypeName::from_str(&qualified).map_err(|_| CedarError::InvalidEntityType {
                field,
                value: kind.to_owned(),
            })?;
        Ok(EntityUid::from_type_name_and_id(
            type_name,
            EntityId::new(id),
        ))
    }
}

impl Pdp for CedarPdp {
    type Error = CedarError;

    async fn evaluate(&self, evaluation: EvaluationRef<'_>) -> Result<Decision, CedarError> {
        self.request(evaluation)
            .map(|request| self.decide(&request))
    }
}
