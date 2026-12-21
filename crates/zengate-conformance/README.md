# zengate-conformance

Conformance material for OpenID AuthZEN Authorization API 1.0 implementations:
the spec's JSON examples as fixtures, and an HTTP harness that runs black-box
checks against any PDP.

## Fixtures

`spec` holds every JSON example of the Final specification
(<https://openid.net/specs/authorization-api-1_0.html>, 11 January 2026),
copied byte for byte from the published HTML. Each constant names its
section and figure. HTTP headers are stripped; only the JSON bodies remain.

```rust
use zengate_conformance::spec::{ALL, ExampleKind, S6_1_1_FIG14_EVALUATION_REQUEST};

assert_eq!(S6_1_1_FIG14_EVALUATION_REQUEST.kind, ExampleKind::EvaluationRequest);
assert_eq!(ALL.len(), 48);
```

## Harness

Enabled by the `harness` feature. The harness discovers the PDP through
`/.well-known/authzen-configuration`, then sends real requests to the
endpoints the metadata advertises.

```sh
cargo install zengate-conformance --features harness
ZENGATE_TOKEN=... zengate-conformance https://pdp.example.com
```

| Flag | Effect |
|---|---|
| `--probe <file>` | evaluation request used as the valid probe (default: section 6.1.1, figure 14) |
| `--allow-http` | accept `http://` for local runs; `transport.https` still fails |
| `--json` | print the report as JSON |

`ZENGATE_TOKEN` is sent as a bearer token. When it is set, the harness also
checks that the PDP answers 401 without it.

Exit status: 0 when every MUST check passes, 1 when one fails, 2 on usage
error.

### Checks

| Id | Level | Section | What it checks |
|---|---|---|---|
| `metadata.discovery` | SHOULD | 9.2 | metadata document is served |
| `metadata.identifier` | MUST | 9.2.3 | `policy_decision_point` equals the identifier |
| `transport.https` | MUST | 11.1 | identifier and endpoints use https |
| `evaluation.decision` | MUST | 6.2 | valid probe returns 200 with a boolean `decision` |
| `evaluation.request_id` | MUST | 10.1.3 | `X-Request-ID` is echoed |
| `evaluation.missing_field` | MUST | 10.1.1 | a request without `resource` is a 400 |
| `evaluation.malformed_json` | MUST | 10.1.1 | malformed JSON is a 400 |
| `evaluation.unknown_members` | MUST | 10.1.1 | unknown members are ignored |
| `evaluation.unknown_subject_denied` | SHOULD | 5.5 | an unknown subject is denied |
| `evaluations.count` | MUST | 7.2 | one decision per evaluation, in order |
| `evaluations.single` | MUST | 7.1 | no `evaluations` array behaves like evaluation |
| `evaluations.short_circuit` | MUST | 7.1.2.1 | `deny_on_first_deny` and `permit_on_first_permit` stop at the right decision |
| `evaluations.unknown_semantic` | SHOULD | 7.1.2.1 | an unknown semantic is a 400 |
| `search.subject` | MUST | 8.4 | response shape and pagination |
| `search.resource` | MUST | 8.5 | response shape and pagination |
| `search.action` | MUST | 8.6 | response shape and pagination |
| `auth.unauthenticated` | MUST | 11.3 | 401 without a token |

Endpoints missing from the metadata are skipped, not failed. Without
metadata, only the default evaluation path is checked.

As a library:

```rust,no_run
use std::time::Duration;
use zengate_conformance::harness::{Harness, HttpTransport, Options};

# async fn run() -> Result<(), Box<dyn std::error::Error>> {
let transport = HttpTransport::new(false, Duration::from_secs(10))?;
let report = Harness::new(transport, "https://pdp.example.com", Options::new()?)
    .run()
    .await;
println!("{report}");
assert!(report.is_conformant());
# Ok(())
# }
```
