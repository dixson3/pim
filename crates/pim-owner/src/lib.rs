//! pim-owner: one private owner process per canonical persistent
//! pim-ladybug store, local discovery, and concurrent clients.
//!
//! # Ownership model
//!
//! * Exactly one **owner** per canonical physical store holds the store's
//!   **lifetime lock** and its single writable LadybugDB `Database` object
//!   ([`pim_ladybug::LadybugStore`]). Every current-state read and write from
//!   any client process goes through that owner; clients never open the
//!   database themselves (no independent, possibly stale, read handles).
//! * Each client connection is one [`pim_ladybug::Session`] on the owner's
//!   Database (one native connection) with the client's own writer replica,
//!   actor and app context. The number of connections is bounded. Write
//!   admission is serialized **per store** by the store's writer lock with a
//!   bounded wait (`db_busy`); independent stores have independent owners,
//!   processes and resource budgets. There is no global server.
//! * Memory-only stores are owned by their embedding process
//!   ([`pim_ladybug::LadybugStore::memory`]) and never spawn an owner.
//!
//! # Discovery ([`locate`])
//!
//! An explicit store directory wins. Otherwise the project-local store is
//! resolved through Git's **common directory**, so every linked worktree of
//! a repository shares `<git-common-dir>/pim/store`; the explicit isolation
//! override selects a per-worktree `<git-dir>/pim/isolated-store` instead.
//! The canonical (symlink-resolved) store directory identifies the store;
//! aliases reach the same owner.
//!
//! # Files and locks (per canonical store; [`paths::StorePaths`])
//!
//! ```text
//! <store>/owner/startup.lock    flock: serializes owner startup / probes
//! <store>/owner/lifetime.lock   flock: held by the live owner for its life
//! <store>/owner/endpoint.json   written only by the lifetime-lock holder
//! <store>/owner/owner.log       stderr of auto-started owners
//! <runtime>/<sha256(canonical)[..32]>.sock   the private Unix socket
//! <state>/claims/<store_uuid>.json           physical identity -> location
//! ```
//!
//! Locks live outside the replaceable database files and are never
//! unlinked. **Lock order** (fixed): `startup.lock` → `lifetime.lock` →
//! in-process maintenance gate → store writer lock. No code path holds one
//! store's lock while acquiring another store's lock (relocation checks only
//! *probe* the other location and release before locking this one).
//!
//! The runtime directory (`$PIM_OWNER_RUNTIME_DIR`, default
//! `/tmp/pim-owner-<uid>`) and state directory (`$PIM_OWNER_STATE_DIR`,
//! default `$XDG_STATE_HOME/pim/owner` or `~/.local/state/pim/owner`) must
//! be owned by the current user with mode `0700`; the socket is `0600` and
//! every accepted peer's uid must equal the owner's (OS-user access
//! control). No TCP listener exists.
//!
//! # Startup, staleness and liveness ([`client`], [`owner`])
//!
//! An owner starts by taking `startup.lock` (bounded wait), then
//! `lifetime.lock` without waiting; a held lifetime lock means another live
//! owner: the newcomer exits with [`OwnerError::AlreadyOwned`]. Holding the
//! lifetime lock *proves* no live holder exists, so only then are a stale
//! endpoint file and socket removed. The owner opens the store, binds the
//! socket, writes the endpoint (new random **generation**), records the
//! identity claim and releases `startup.lock`.
//!
//! A client reads the endpoint and performs the handshake, checking
//! protocol version, store UUID, canonical location, generation and native
//! engine identity. A reachable socket or PID is never treated as
//! ownership. If no owner answers, the client probes the lifetime lock under
//! the startup lock: free ⇒ no live owner (stale endpoint) ⇒ start the
//! deliberately located owner executable (never a PATH lookup); held ⇒ a
//! live but unresponsive or mismatched owner ⇒ an error. A live owner is
//! never killed or replaced. Concurrent startups converge on one owner.
//!
//! # Identity, copies and moves
//!
//! The physical store UUID (envelope) is independent of journal/replica
//! identity. The state directory claims each UUID for one canonical
//! location. A store found at a different location than its claim is either
//! a **copy** (the claimed location still holds the same UUID): refused —
//! copies need a new identity via explicit export/import; or a **move**:
//! refused with a stale-endpoint/relocation error until the explicit
//! [`reconcile`](owner::reconcile) rebinds the claim (no identity mutation,
//! no store rewrite).
//!
//! # Protocol ([`wire`]) — version [`wire::PROTOCOL_VERSION`]
//!
//! Length-prefixed (u32 big-endian) JSON frames, bounded by the negotiated
//! maximum message size. The first request must be `hello`. Requests cover
//! status, per-session context, explicit transactions (`begin` / `apply` /
//! savepoints / `commit` / `rollback`), single-shot request-id commands
//! (`run`), request status, fallible graph reads, export, verify,
//! maintenance and shutdown. Errors carry stable codes. A lost connection
//! while a `commit`/`run` is outstanding is `commit_unknown` (distinct from a
//! rejection): query the request status or retry with the same request id —
//! an exact retry returns the committed outcome, a reused id with different
//! content conflicts. Caller timeouts never imply rollback of a committed
//! request.
//!
//! # Lifecycle
//!
//! Bounded startup, connection, message, writer-queue, transaction-idle and
//! RPC timeouts; idle exit after no connections for the idle timeout (never
//! while a transaction or admitted request is active); orderly shutdown
//! (`shutdown` request or SIGTERM/SIGINT) refuses new work with
//! `owner_stopping`, drains active transactions (bounded), checkpoints,
//! removes its endpoint and socket and releases its locks. Maintenance
//! (verify / verified rebuild, and the offline exclusive mode used for
//! restore/replacement) excludes clients through the same protocol.

pub mod cli;
pub mod client;
pub mod endpoint;
pub mod error;
pub mod identity;
pub mod locate;
pub mod lock;
pub mod owner;
pub mod paths;
pub mod wire;

pub use client::{Client, ClientOptions, RemoteSession};
pub use error::{OwnerError, Result};
pub use locate::{Locator, Resolved};
pub use owner::{OwnerConfig, ServeOutcome, serve};
pub use paths::{Runtime, StorePaths};
