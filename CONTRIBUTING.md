# Contributing

## Developer Certificate of Origin

Every commit must be signed off under the
[Developer Certificate of Origin 1.1](https://developercertificate.org/).
Sign off with:

```sh
git commit -s
```

This adds `Signed-off-by: Your Name <you@example.com>` to the commit message.
The name and email must match the commit author. CI rejects a pull request
that has a commit without it.

To sign off commits already on your branch:

```sh
git rebase --signoff main
```

## Checks

Run before opening a pull request:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-features --locked
cargo deny check
```

## Rules

- No `unsafe`. Every crate has `#![forbid(unsafe_code)]`.
- Fail closed: an error, a missing field or an unknown value is a deny or a
  `4xx`/`5xx`, never an allow.
- MSRV is 1.89 (set by `cedar-policy`). Raising it is a minor version bump.
- Releases go through release-plz. Do not run `cargo publish` by hand.
