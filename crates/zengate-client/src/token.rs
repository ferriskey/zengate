use std::fmt;

use zeroize::Zeroizing;

#[derive(Clone)]
pub struct BearerToken(Zeroizing<String>);

impl BearerToken {
    pub fn new(token: impl Into<String>) -> Self {
        Self(Zeroizing::new(token.into()))
    }

    pub fn expose_secret(&self) -> &str {
        self.0.as_str()
    }

    pub(crate) fn header_value(&self) -> String {
        format!("Bearer {}", self.expose_secret())
    }
}

impl fmt::Debug for BearerToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("BearerToken(***)")
    }
}
