---
type: Plan
okf_spec: OKF-PLAN
description: 'Encryption-at-rest and key-based access control for pim stores: per-namespace
  envelope encryption of journal payloads (age recipients), signed iotas with a signed
  ACL in _config, key/acl verbs'
id: plan-003-james-dixson-8e42f8
author: james-dixson
created: '2026-10-24'
status: scoping
---
# Plan: Encryption-at-rest and key-based access control for pim stores: per-namespace envelope encryption of journal payloads (age recipients), signed iotas with a signed ACL in _config, key/acl verbs

**ID:** plan-003-james-dixson-8e42f8
**Author:** james-dixson
**Created:** 2026-10-24
**Status:** scoping
## Objective
Make a pim store optionally **encrypted at rest** so that without an accepted key neither the
DAG nor the `_config` bindings are inspectable, and give the store a key-based access model:
a set of accepted keys, read permission per namespace via envelope-wrapped data keys, and
write permission enforced by signatures checked against a signed ACL. Encryption is a
per-store property chosen at `init`; a store is either encrypted or not. The approach is
backend-agnostic (sqlite and git alike) and uses the `settings.codec` seam reserved by
plan-002 (S8), so no journal migration is needed to turn it on for new stores.

**Status: scoping stub.** Captures the design direction agreed on 2026-10-22; experiments
and epics are to be drafted after plan-002 lands.

## Motivation
pim stores will hold rules, provenance claims and work history for projects that are not all
public, and the git backend is designed to sync through ordinary remotes — which means the
journal will sit on hosts the operator does not control. plan-002 makes the store
self-describing (bindings and AppSpecs inside the journal); that is also exactly the content
that should not be readable by whoever can read the repository. The operator's requirement:
accepted keys; RBAC-like permissions over key management, the DAG and the config bindings
(read vs write); the store encrypted under a random key that any accepted key can unwrap;
encryption optional; a storage-technology constraint is acceptable if needed (it is not —
approach B needs none).

## Upstream Issues
| Issue | Title | Disposition | Notes | Resolved By |
|-------|-------|-------------|-------|-------------|

no-upstream-issues: `gh issue list --repo dixson3/pim --state open --limit 10` returned `[]` on 2026-10-22.

## Investigation Findings
_None yet._ Candidate experiments for the INVESTIGATE phase:

| Exp | Question |
| :-- | :-- |
| EXP-001 | `age` crate (MIT/Apache): wrap a 32-byte DEK for N recipients (X25519, ssh-ed25519, ssh-rsa, passphrase); unwrap with each; size/time per wrap; identity loading from file / `SSH_AUTH_SOCK` |
| EXP-002 | Payload codec seam: encrypt each iota `op` payload (or each grite CBOR chunk) with XChaCha20-Poly1305 under a per-namespace DEK; leave `(ns, lamport, replica, target)` clear; measure journal size and rebuild time at 10k iotas vs plaintext, on both backends |
| EXP-003 | Signed iotas: ed25519 signature over the canonical iota bytes; verification on `rebuild` and `sync`; cost at 10k; what a rejected (unauthorised) iota does to merge — skip vs halt |
| EXP-004 | ACL and keyring bootstrap: where the keyring lives so it is readable before anything else is decryptable (cleartext-but-signed header vs wrapped under the `_config` DEK); admin-key rotation; first-key chicken-and-egg at `init --encrypt` |
| EXP-005 | Metadata leakage: namespace names in `refs/pim/<ns>/` and the sqlite `ns` column — HMAC(ns) with the clear map inside `_config`; what else leaks (commit times, replica ids, node-id hashes) and whether that is acceptable for "not inspectable" |
| EXP-006 | Revocation: DEK rotation on revoke — forward-only (new iotas under new DEK) vs re-encrypt history; cost and the honest statement of what a revoked key can still read |

## Approach
Approach **B** from the 2026-10-22 options analysis: application-layer envelope encryption.

- **DEK per namespace** (and one for `_config`): random 256-bit; AEAD (XChaCha20-Poly1305) over
  each payload; ordering keys clear so merge/ordering are unchanged.
- **Accepted keys = recipients.** Each DEK wrapped once per recipient allowed to read that
  namespace, using `age` (X25519, ssh keys, passphrase). Grant read = add a wrap; revoke read =
  rotate the DEK.
- **Write permission by signature.** Every iota carries an ed25519 signature by the writer's
  key; an ACL in `_config` (`key id → {read: [ns…], write: [ns…], admin}`) is itself signed by
  an admin key; `rebuild`/`sync` reject iotas whose signer lacks write on the namespace.
  Honest limit: in a local-only store this prevents a key from producing *accepted history*,
  not from touching the file.
- **Namespace names** stored as HMAC under the `_config` DEK with the clear map inside
  `_config` (pending EXP-005).
- **Key presentation:** `--identity <file>` / `PIM_IDENTITY` / ssh-agent / OS keychain; never
  the secret on the command line.
- **Per store, at init:** `pim init --encrypt --recipient <pubkey>…`; `settings.codec =
  "age-v1"`; plan-002's `open()` already refuses unknown codecs, so an old binary fails closed.
- **Out of scope (operator decision):** SQLCipher / whole-file encryption; mixed
  encrypted/plaintext namespaces in one store.
- **Core impact:** a `Codec` hook in the journal backends (`encode(ns, bytes)/decode`), a
  `signature` field on `Iota`, and a `pim-crypto` crate; ADR 0001 (journal is truth) holds —
  the truth is ciphertext. Verbs: `pim key list|add|rm|rotate`, `pim acl grant|revoke|show`,
  `pim init --encrypt`.

Depends on plan-002 (`_config`, `settings.codec`, single `config.rs` read/write path).

## Epics
_To be drafted after INVESTIGATE._

## Gates
### Start Gate (mandatory)
- Type: human
- Approvers: operator

## Risks & Mitigations
| # | Risk | Severity | Mitigation |
| :-- | :-- | :-- | :-- |
| R1 | Local-only RBAC is read-side only; a holder of the DEK can still corrupt the file | med | state it in the ADR; integrity via AEAD + signatures makes corruption detectable, not preventable |
| R2 | Keyring/ACL bootstrap circularity at `init --encrypt` | med | EXP-004 before drafting |
| R3 | `age` has no signing; two primitives (age + ed25519) to manage | low | one `pim-crypto` crate owns both; keys derived from one identity where possible |

## Success Criteria
| # | Criterion | Verification | Discharged-by |
| :-- | :-- | :-- | :-- |
| SC1 | An encrypted store's journal and `_config` are unreadable without an accepted identity | manual: to be made clause-form at drafting | tbd |
