use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Operation {
    CallTool { name: String },
    ReadResource { uri: String },
    GetPrompt { name: String },
    Protocol,
    Unknown { method: String },
}

const PROTOCOL_METHODS: [&str; 12] = [
    "initialize",
    "ping",
    "logging/setLevel",
    "tools/list",
    "resources/list",
    "resources/templates/list",
    "prompts/list",
    "resources/unsubscribe",
    "notifications/initialized",
    "notifications/cancelled",
    "notifications/progress",
    "notifications/roots/list_changed",
];

#[derive(Debug, Deserialize)]
struct Params {
    name: Option<String>,
    uri: Option<String>,
    #[serde(rename = "ref")]
    reference: Option<Reference>,
}

#[derive(Debug, Deserialize)]
struct Reference {
    #[serde(rename = "type")]
    kind: Option<String>,
    name: Option<String>,
    uri: Option<String>,
}

fn object<'a, T: Deserialize<'a>>(json: &'a str) -> Option<T> {
    json.trim_start()
        .starts_with('{')
        .then(|| serde_json::from_str(json).ok())
        .flatten()
}

impl Operation {
    pub fn classify(method: &str, params: Option<&str>) -> Self {
        let unknown = || Self::Unknown {
            method: method.to_owned(),
        };
        if PROTOCOL_METHODS.contains(&method) {
            return Self::Protocol;
        }
        let Some(params) = params.and_then(object::<Params>) else {
            return unknown();
        };
        let operation = match method {
            "tools/call" => params.name.map(|name| Self::CallTool { name }),
            "resources/read" | "resources/subscribe" => {
                params.uri.map(|uri| Self::ReadResource { uri })
            }
            "prompts/get" => params.name.map(|name| Self::GetPrompt { name }),
            "completion/complete" => {
                params
                    .reference
                    .and_then(|reference| match reference.kind.as_deref() {
                        Some("ref/prompt") => reference.name.map(|name| Self::GetPrompt { name }),
                        Some("ref/resource") => reference.uri.map(|uri| Self::ReadResource { uri }),
                        _ => None,
                    })
            }
            _ => None,
        };
        operation.unwrap_or_else(unknown)
    }

    pub fn needs_authorization(&self) -> bool {
        !matches!(self, Self::Protocol)
    }
}
