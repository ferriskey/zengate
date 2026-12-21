# Prior art

Reviewed on 2026-12-21 before starting zengate.

## Name check

`cargo search zengate` returns no match. The crates.io API returns
"does not exist" for `zengate` and for every planned sub-crate:
`zengate-types`, `zengate-client`, `zengate-pdp`, `zengate-cedar`,
`zengate-axum`, `zengate-mcp`, `zengate-conformance`.

## authzen-rs 0.2.2

- Source: <https://github.com/cooronx/authzen-rs>, MIT, single crate.
- Released 2026-07-23. 1 star, 0 forks, 2 open issues at review time.
- MSRV 1.85, edition 2024. Reviewed from the published 0.2.2 tarball.

### What it covers

| Area | Coverage |
|---|---|
| Models | `Subject`, `Resource`, `Action`, `Decision`, `EvaluationRequest`, `EvaluationsRequest` with defaults and `evaluations_semantic`, subject/resource/action search requests, `PageRequest`/`PageResponse`, `PdpMetadata`. Validation methods on each type. |
| Client | `reqwest` HTTPS client with bearer token, metadata discovery, evaluation, evaluations, the three searches, and a paginator that keeps the query fixed across pages. |
| PDP traits | `PolicyDecisionPoint` (evaluate, default `evaluations` loop that turns per-item errors into deny), `SubjectSearch`, `ResourceSearch`, `ActionSearch`. All built on `async-trait`. |
| Tower | PEP layer (`AuthZenLayer`) with a request mapper, timeout, audit hook, 401/403/5xx mapping. PDP HTTP services for each endpoint and a metadata service, with a 4 MiB body limit and `X-Request-ID` handling. |
| Tooling | release-plz, GitHub CI, dependabot. |

### What it does not cover

- No policy engine. The README states that binding to a policy engine is out of scope. There is no Cedar adapter.
- No MCP binding (no mapping of MCP tool calls or resources to AuthZEN requests).
- No conformance suite: tests are unit and integration tests of the crate itself, not a reusable harness that checks a third-party PDP against the spec.
- No axum-specific router. The Tower services work under axum, but wiring routes and metadata is left to the caller.
- No `#![forbid(unsafe_code)]` (the code has no `unsafe`, but nothing enforces it).
- No cargo-deny configuration, no SECURITY.md.
- Signed metadata (`signed_metadata`) is kept as a raw string, never verified.
- Traits use `async-trait` and `Clone + 'static` bounds on the PDP.

## Other crates found

| Crate | Version | Scope |
|---|---|---|
| `openidauthzen` | 0.1.0-alpha.1 | PDP and PEP types with a `reqwest` client. Alpha. |
| `visado-authzen` | 0.6.0 | Evaluation client only, with an agent-delegation profile. |
| `authzen` (tlowerison) | 0.1.0-alpha.0 | Unrelated framework (diesel, OPA). Predates the OpenID spec. |

## Decision

No existing crate covers PDP kit + Cedar adapter + MCP binding + conformance
suite. zengate proceeds. `authzen-rs` overlaps with `zengate-types` and
`zengate-client`; zengate differs by shipping a policy engine adapter,
an MCP binding, a conformance harness, and no `async-trait`.
