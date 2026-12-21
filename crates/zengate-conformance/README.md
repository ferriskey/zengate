# zengate-conformance

Conformance material for OpenID AuthZEN Authorization API 1.0 implementations.

Status: fixtures only. The HTTP harness that runs against a third-party PDP
is not written yet.

`spec` holds every JSON example of the Final specification
(<https://openid.net/specs/authorization-api-1_0.html>, 11 January 2026),
copied byte for byte from the published HTML. Each constant names its
section and figure. HTTP headers are stripped; only the JSON bodies remain.

```rust
use zengate_conformance::spec::{ALL, ExampleKind, S6_1_1_FIG14_EVALUATION_REQUEST};

assert_eq!(S6_1_1_FIG14_EVALUATION_REQUEST.kind, ExampleKind::EvaluationRequest);
assert_eq!(ALL.len(), 48);
```
