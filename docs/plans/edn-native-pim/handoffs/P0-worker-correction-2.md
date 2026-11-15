# P0 worker correction 2 (controller review)

Controller re-ran the process oracle, the number probe and the issue oracle. All exited 0 and produced byte-identical output, and the sketch blake2b-256 matched. Correction 1 is accepted. One restoration-semantics gap remains. Same ownership override as before. Edit only `contracts.md` and `fixture-matrix.md`.

**Deterministic diagnostic precedence for restore (C11.3/C11.5).** As written, a single bad input can legitimately produce more than one code:

- C11.3 maps a trailer digest mismatch to both `digest_mismatch` and `partial_document`.
- A removed trailing event fails both the count check and the trailer digest.
- O-12 ("restored over the original") could be either `restore_conflict` or `destination_not_empty` under C11.5.

Add one explicit, total **check order** for `restore`, so that every input yields exactly one first error. Suggested order (adjust if you have reasons, and state them):

1. syntax/envelope/role
2. trailer present and count equal → `partial_document`
3. strict event decode → `unknown_event_field`
4. section ns → `namespace_mismatch`
5. stamp uniqueness/order
6. per-event digest → `digest_mismatch`
7. trailer digest → `digest_mismatch`
8. identity recomputation → `identity_mismatch`
9. closure → `incomplete_closure`
10. destination comparison: empty → restore; identical set → `already_restored`; any shared `(ns, lamport, replica)` stamp with different content → `restore_conflict` (takes precedence); otherwise non-empty → `destination_not_empty`

Then make O-12, O-13, O-14 and O-16 each name exactly one expected code under that order. Split O-12 into two rows if the two variants are distinct inputs.

Also record in C11.3 whether validation stops at the first error or collects all of them. Consistent with §D, the first error in this order is the reported one.

Re-run your link/whitespace check, and reply briefly with the files changed, the order adopted and the exit statuses.
