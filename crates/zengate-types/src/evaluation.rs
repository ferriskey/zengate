use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use thiserror::Error;

use crate::entity::{Action, Context, Decision, Resource, Subject};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvaluationRequest {
    pub subject: Subject,
    pub action: Action,
    pub resource: Resource,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<Context>,
}

impl EvaluationRequest {
    pub fn new(subject: Subject, action: Action, resource: Resource) -> Self {
        Self {
            subject,
            action,
            resource,
            context: None,
        }
    }

    #[must_use]
    pub fn with_context(mut self, context: Context) -> Self {
        self.context = Some(context);
        self
    }

    pub fn view(&self) -> EvaluationRef<'_> {
        EvaluationRef {
            subject: &self.subject,
            action: &self.action,
            resource: &self.resource,
            context: self.context.as_ref(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EvaluationRef<'a> {
    pub subject: &'a Subject,
    pub action: &'a Action,
    pub resource: &'a Resource,
    pub context: Option<&'a Context>,
}

impl EvaluationRef<'_> {
    pub fn to_owned_request(&self) -> EvaluationRequest {
        EvaluationRequest {
            subject: self.subject.clone(),
            action: self.action.clone(),
            resource: self.resource.clone(),
            context: self.context.cloned(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvaluationsSemantic {
    #[default]
    ExecuteAll,
    DenyOnFirstDeny,
    PermitOnFirstPermit,
}

impl EvaluationsSemantic {
    pub fn stops_after(self, decision: &Decision) -> bool {
        match self {
            Self::ExecuteAll => false,
            Self::DenyOnFirstDeny => !decision.decision,
            Self::PermitOnFirstPermit => decision.decision,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvaluationsOptions {
    #[serde(default)]
    pub evaluations_semantic: EvaluationsSemantic,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvaluationItem {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<Subject>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<Action>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource: Option<Resource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<Context>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct EvaluationsRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<Subject>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<Action>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resource: Option<Resource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<Context>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evaluations: Option<Vec<EvaluationItem>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub options: Option<EvaluationsOptions>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ResolveError {
    #[error("evaluation {index} has no {field} and the request has no default {field}")]
    MissingField { index: usize, field: &'static str },
    #[error("request has no {field}")]
    MissingSingleField { field: &'static str },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedEvaluations<'a> {
    Single(EvaluationRef<'a>),
    Batch(Vec<EvaluationRef<'a>>),
}

impl EvaluationsRequest {
    pub fn semantic(&self) -> EvaluationsSemantic {
        self.options
            .as_ref()
            .map(|options| options.evaluations_semantic)
            .unwrap_or_default()
    }

    pub fn len(&self) -> usize {
        self.evaluations.as_ref().map_or(0, Vec::len)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn resolve(&self) -> Result<ResolvedEvaluations<'_>, ResolveError> {
        let items = match self.evaluations.as_deref() {
            None | Some([]) => return self.resolve_single().map(ResolvedEvaluations::Single),
            Some(items) => items,
        };
        items
            .iter()
            .enumerate()
            .map(|(index, item)| self.resolve_item(index, item))
            .collect::<Result<Vec<_>, _>>()
            .map(ResolvedEvaluations::Batch)
    }

    fn resolve_single(&self) -> Result<EvaluationRef<'_>, ResolveError> {
        let missing = |field| ResolveError::MissingSingleField { field };
        Ok(EvaluationRef {
            subject: self.subject.as_ref().ok_or(missing("subject"))?,
            action: self.action.as_ref().ok_or(missing("action"))?,
            resource: self.resource.as_ref().ok_or(missing("resource"))?,
            context: self.context.as_ref(),
        })
    }

    fn resolve_item<'a>(
        &'a self,
        index: usize,
        item: &'a EvaluationItem,
    ) -> Result<EvaluationRef<'a>, ResolveError> {
        let missing = |field| ResolveError::MissingField { index, field };
        Ok(EvaluationRef {
            subject: item
                .subject
                .as_ref()
                .or(self.subject.as_ref())
                .ok_or(missing("subject"))?,
            action: item
                .action
                .as_ref()
                .or(self.action.as_ref())
                .ok_or(missing("action"))?,
            resource: item
                .resource
                .as_ref()
                .or(self.resource.as_ref())
                .ok_or(missing("resource"))?,
            context: item.context.as_ref().or(self.context.as_ref()),
        })
    }
}

#[must_use]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum EvaluationsResponse {
    Batch { evaluations: Vec<Decision> },
    Single(Decision),
}

impl EvaluationsResponse {
    pub fn decisions(&self) -> &[Decision] {
        match self {
            Self::Batch { evaluations } => evaluations,
            Self::Single(decision) => std::slice::from_ref(decision),
        }
    }
}
