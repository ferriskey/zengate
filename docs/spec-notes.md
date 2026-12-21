# Spec notes

Points where the Authorization API 1.0 Final text (11 January 2026) is
ambiguous or contradicts itself, and the choice zengate makes.

| Spec location | Issue | zengate choice |
|---|---|---|
| 8.2.2 vs Figure 19 (8.3) | 8.2.2 makes `page.next_token` REQUIRED whenever `page` is present. Figure 19 has a `page` without `next_token`. | Reading: a missing `next_token` is read as `""` (last page). Writing: `next_token` is always emitted. |
| 8.2.1 vs 9.1.2 | 8.2.1 says `supported_capabilities`; 9.1.2 defines the metadata parameter as `capabilities`. | `capabilities`. |
| 7.1 | Merge of top-level defaults with an item is described as "overrides", with no deep merge. | Per-key replacement: an item's `subject` replaces the default `subject` as a whole. |
| 7.1.2.1.1 | The `deny_on_first_deny` example response puts `{"code": "200", "reason": "deny_on_first_deny"}` in the context of the last item. No normative text requires it. | The router returns the decision produced by the `Pdp`, with no extra context. |
| 7.2.1 / Figure 31 | Per-item error shape `context.error = {status, message}` is an example, not a schema. | Same shape. `status` is 400 or 500 from `PdpError::kind`. Internal error messages are replaced with `internal error`. |
| 10.1.4 figures | Status lines read `HTTP/1.1 OK`, with no code. | `200 OK`. |
| 9.1.2 `signed_metadata` | Must be verified when supported. | Kept as a raw string, never verified, never trusted. |
