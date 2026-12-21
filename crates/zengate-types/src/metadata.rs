use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;
use url::Url;

pub const WELL_KNOWN_PATH: &str = "/.well-known/authzen-configuration";

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum MetadataError {
    #[error("{field} is not a valid URL")]
    InvalidUrl { field: &'static str },
    #[error("{field} must use https")]
    NotHttps { field: &'static str },
    #[error("{field} must not contain a query, a fragment or credentials")]
    ForbiddenComponent { field: &'static str },
    #[error("policy_decision_point does not match the identifier used for discovery")]
    IdentifierMismatch,
}

#[derive(Clone, PartialEq, Eq)]
pub struct PdpIdentifier {
    raw: Box<str>,
    url: Url,
}

impl PdpIdentifier {
    pub fn parse(value: &str) -> Result<Self, MetadataError> {
        let field = "policy_decision_point";
        let url = parse_https(value, field)?;
        if url.query().is_some() || url.fragment().is_some() || has_credentials(&url) {
            return Err(MetadataError::ForbiddenComponent { field });
        }
        Ok(Self {
            raw: value.into(),
            url,
        })
    }

    pub fn as_str(&self) -> &str {
        &self.raw
    }

    pub fn base_path(&self) -> &str {
        self.url.path().trim_end_matches('/')
    }

    pub fn endpoint(&self, path: &str) -> String {
        format!("{}{path}", self.raw.trim_end_matches('/'))
    }

    pub fn well_known_path(&self) -> String {
        format!("{WELL_KNOWN_PATH}{}", self.base_path())
    }

    pub fn well_known_url(&self) -> Url {
        let mut url = self.url.clone();
        url.set_path(&self.well_known_path());
        url
    }
}

impl fmt::Debug for PdpIdentifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("PdpIdentifier").field(&self.raw).finish()
    }
}

impl fmt::Display for PdpIdentifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.raw)
    }
}

impl FromStr for PdpIdentifier {
    type Err = MetadataError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PdpMetadata {
    pub policy_decision_point: String,
    pub access_evaluation_endpoint: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access_evaluations_endpoint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search_subject_endpoint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search_action_endpoint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub search_resource_endpoint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capabilities: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signed_metadata: Option<String>,
}

impl PdpMetadata {
    pub fn validate(&self, expected: &PdpIdentifier) -> Result<(), MetadataError> {
        if self.policy_decision_point != expected.as_str() {
            return Err(MetadataError::IdentifierMismatch);
        }
        parse_https(
            &self.access_evaluation_endpoint,
            "access_evaluation_endpoint",
        )?;
        let optional = [
            (
                &self.access_evaluations_endpoint,
                "access_evaluations_endpoint",
            ),
            (&self.search_subject_endpoint, "search_subject_endpoint"),
            (&self.search_action_endpoint, "search_action_endpoint"),
            (&self.search_resource_endpoint, "search_resource_endpoint"),
        ];
        for (value, field) in optional {
            if let Some(value) = value {
                parse_https(value, field)?;
            }
        }
        Ok(())
    }
}

fn parse_https(value: &str, field: &'static str) -> Result<Url, MetadataError> {
    let url = Url::parse(value).map_err(|_| MetadataError::InvalidUrl { field })?;
    if url.scheme() != "https" {
        return Err(MetadataError::NotHttps { field });
    }
    Ok(url)
}

fn has_credentials(url: &Url) -> bool {
    !url.username().is_empty() || url.password().is_some()
}
