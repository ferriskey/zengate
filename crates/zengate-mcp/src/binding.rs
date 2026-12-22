use std::error::Error;
use std::fmt;

use http::request::Parts;
use serde_json::Value;
use zengate_types::{Action, Context, EvaluationRequest, Properties, Resource, Subject};

use crate::operation::Operation;

#[derive(Debug, Clone, PartialEq)]
pub struct Caller {
    pub subject: Subject,
    pub context: Option<Context>,
}

impl Caller {
    pub fn new(subject: Subject) -> Self {
        Self {
            subject,
            context: None,
        }
    }

    pub fn with_context(mut self, context: Context) -> Self {
        self.context = Some(context);
        self
    }
}

pub trait Identify: Send + Sync + 'static {
    fn identify(&self, request: &Parts) -> Option<Caller>;
}

impl<F> Identify for F
where
    F: Fn(&Parts) -> Option<Caller> + Send + Sync + 'static,
{
    fn identify(&self, request: &Parts) -> Option<Caller> {
        self(request)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Binding {
    server: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidServer(String);

impl fmt::Display for InvalidServer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid mcp server name {:?}: it must be non-empty and must not contain '/'",
            self.0
        )
    }
}

impl Error for InvalidServer {}

impl Binding {
    pub fn new(server: impl Into<String>) -> Result<Self, InvalidServer> {
        let server = server.into();
        if server.is_empty() || server.contains('/') {
            return Err(InvalidServer(server));
        }
        Ok(Self { server })
    }

    pub fn server(&self) -> &str {
        &self.server
    }

    pub fn target(&self, operation: &Operation) -> Option<(Action, Resource)> {
        let (action, kind, key, value) = match operation {
            Operation::CallTool { name } => ("call_tool", "tool", "tool", name),
            Operation::ReadResource { uri } => ("read_resource", "resource", "uri", uri),
            Operation::GetPrompt { name } => ("get_prompt", "prompt", "name", name),
            Operation::Protocol | Operation::Unknown { .. } => return None,
        };
        let mut properties = Properties::new();
        properties.insert("server".to_owned(), Value::String(self.server.clone()));
        properties.insert(key.to_owned(), Value::String(value.clone()));
        let resource =
            Resource::new(kind, format!("{}/{value}", self.server)).with_properties(properties);
        Some((Action::new(action), resource))
    }

    pub fn evaluation(&self, caller: &Caller, operation: &Operation) -> Option<EvaluationRequest> {
        let (action, resource) = self.target(operation)?;
        let request = EvaluationRequest::new(caller.subject.clone(), action, resource);
        Some(match &caller.context {
            Some(context) => request.with_context(context.clone()),
            None => request,
        })
    }
}
