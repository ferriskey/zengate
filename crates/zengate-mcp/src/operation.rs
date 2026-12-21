use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operation {
    CallTool { name: String },
    ReadResource { uri: String },
    GetPrompt { name: String },
    Protocol,
    Unknown { method: String },
}

const PROTOCOL_METHODS: [&str; 8] = [
    "initialize",
    "ping",
    "logging/setLevel",
    "tools/list",
    "resources/list",
    "resources/templates/list",
    "prompts/list",
    "resources/unsubscribe",
];

impl Operation {
    pub fn classify(method: &str, params: Option<&Value>) -> Self {
        let text = |key: &str| {
            params
                .and_then(|params| params.get(key))
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        let unknown = || Self::Unknown {
            method: method.to_owned(),
        };
        match method {
            "tools/call" => text("name").map_or_else(unknown, |name| Self::CallTool { name }),
            "resources/read" | "resources/subscribe" => {
                text("uri").map_or_else(unknown, |uri| Self::ReadResource { uri })
            }
            "prompts/get" => text("name").map_or_else(unknown, |name| Self::GetPrompt { name }),
            "completion/complete" => {
                let reference = params.and_then(|params| params.get("ref"));
                let field = |key: &str| {
                    reference
                        .and_then(|reference| reference.get(key))
                        .and_then(Value::as_str)
                        .map(str::to_owned)
                };
                match field("type").as_deref() {
                    Some("ref/prompt") => {
                        field("name").map_or_else(unknown, |name| Self::GetPrompt { name })
                    }
                    Some("ref/resource") => {
                        field("uri").map_or_else(unknown, |uri| Self::ReadResource { uri })
                    }
                    _ => unknown(),
                }
            }
            method if method.starts_with("notifications/") => Self::Protocol,
            method if PROTOCOL_METHODS.contains(&method) => Self::Protocol,
            _ => unknown(),
        }
    }

    pub fn needs_authorization(&self) -> bool {
        !matches!(self, Self::Protocol)
    }
}
