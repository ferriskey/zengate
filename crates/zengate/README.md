# zengate

Rust toolkit for the [OpenID AuthZEN Authorization API 1.0](https://openid.net/specs/authorization-api-1_0.html)
(Final, 11 January 2026).

This crate re-exports the zengate crates behind feature flags.

| Feature | Module | Crate | Status |
|---|---|---|---|
| always on | `zengate::types` | `zengate-types` | usable |
| `pdp` | `zengate::pdp` | `zengate-pdp` | usable |
| `cedar` | `zengate::cedar` | `zengate-cedar` | usable, evaluation only |
| `client` | `zengate::client` | `zengate-client` | usable |
| `axum` | `zengate::axum` | `zengate-axum` | usable |
| `mcp` | `zengate::mcp` | `zengate-mcp` | usable, listings not filtered |
| `conformance` | `zengate::conformance` | `zengate-conformance` | spec fixtures; the harness needs the `harness` feature of `zengate-conformance` |
| `full` | all of the above | | |

```toml
[dependencies]
zengate = { version = "0.0.1", features = ["cedar"] }
```
