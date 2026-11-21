//! pim-git: a [`Journal`] stored as git objects under `refs/pim/`.
//!
//! The wire format is grite's WAL layout (see grite `docs/git-wal.md`),
//! partitioned per namespace:
//!
//! * `refs/pim/<ns>/wal` — one commit per [`Journal::append`]. The commit's
//!   tree holds only `meta.json` and the chunk for *this* append at
//!   `events/YYYY/MM/DD/<event-id>.bin`; earlier chunks live in the parent
//!   commits, nothing accumulates.
//! * `refs/pim/<ns>/snapshots/<unix_ms>` — optional, monotonic optimisation
//!   refs. A snapshot commit holds `snapshot.cbor` (canonical CBOR of every
//!   iota up to `wal_head`) and `meta.json` naming that `wal_head`.
//!   [`GitJournal::replay`] uses the newest snapshot it can anchor in the
//!   WAL chain and only decodes the chunks after it.
//!
//! Chunk bytes: ASCII magic `GRITECNK`, a little-endian `u16` version (1), a
//! one-byte codec length and the codec `cbor-v1`, then the payload: a
//! canonical CBOR array of the iotas (serde encoding of [`Iota`], map keys in
//! RFC 7049 §3.9 order). The event id — the chunk filename — is the
//! BLAKE2b-256 of that payload, lowercase hex.
//!
//! No working-tree file is ever written; the repository may be bare.

use std::path::Path;

use blake2::digest::consts::U32;
use blake2::{Blake2b, Digest};
use gix::ObjectId;
use gix::bstr::{BStr, ByteSlice};
use gix::objs::tree::{Entry, EntryKind};
use pim_core::{Error, Iota, Journal, Namespace, Result};
use serde::{Deserialize, Serialize};

pub mod authority;
mod shape;
mod sync;

pub use authority::{GitCommandJournal, qualify_filesystem};
pub use shape::{GitShape, TenantJournal};
pub use sync::{MAX_SYNC_ATTEMPTS, NamespaceSync, PullOutcome, SyncReport};

/// Prefix of every reference this crate owns.
pub const REF_PREFIX: &str = "refs/pim/";

/// Magic bytes at the start of every chunk.
pub const CHUNK_MAGIC: &[u8; 8] = b"GRITECNK";
/// Chunk format version.
pub const CHUNK_VERSION: u16 = 1;
/// Chunk payload codec identifier.
pub const CHUNK_CODEC: &str = "cbor-v1";

const META_FORMAT: &str = "pim-wal";
const SNAPSHOT_FORMAT: &str = "pim-snapshot";
const FORMAT_VERSION: u32 = 1;
const AUTHOR_NAME: &str = "pim";
const AUTHOR_EMAIL: &str = "pim@local";

/// `meta.json` of a WAL commit.
#[derive(Debug, Serialize, Deserialize)]
struct WalMeta {
    format: String,
    version: u32,
    ns: String,
    count: usize,
    chunk: String,
}

/// `meta.json` of a snapshot commit.
#[derive(Debug, Serialize, Deserialize)]
struct SnapshotMeta {
    format: String,
    version: u32,
    ns: String,
    count: usize,
    wal_head: String,
}

/// A journal whose namespaces are WAL chains of commits under `refs/pim/`.
pub struct GitJournal {
    repo: gix::Repository,
}

impl std::fmt::Debug for GitJournal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GitJournal")
            .field("git_dir", &self.repo.git_dir())
            .finish()
    }
}

fn git_err(e: impl std::fmt::Display) -> Error {
    Error::git(e)
}

fn wal_err(e: impl std::fmt::Display) -> Error {
    Error::Wal(e.to_string())
}

impl GitJournal {
    /// Open an existing repository (bare or not).
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let repo = gix::open(path.as_ref().to_path_buf()).map_err(Error::git_environment)?;
        Ok(GitJournal { repo })
    }

    /// Create a bare repository at `path` and open it.
    pub fn init_bare(path: impl AsRef<Path>) -> Result<Self> {
        let repo = gix::init_bare(path.as_ref()).map_err(Error::git_environment)?;
        Ok(GitJournal { repo })
    }

    /// Create a non-bare repository at `path` and open it. The WAL never
    /// touches the working tree.
    pub fn init(path: impl AsRef<Path>) -> Result<Self> {
        let repo = gix::init(path.as_ref()).map_err(Error::git_environment)?;
        Ok(GitJournal { repo })
    }

    /// Wrap an already-open repository.
    pub fn from_repo(repo: gix::Repository) -> Self {
        GitJournal { repo }
    }

    /// The prefix under which every pim reference lives.
    pub fn ref_prefix() -> &'static str {
        REF_PREFIX
    }

    /// The underlying repository.
    pub fn repo(&self) -> &gix::Repository {
        &self.repo
    }

    /// Full name of the WAL ref for `ns`.
    pub fn wal_ref(ns: &Namespace) -> Result<String> {
        validate_namespace(ns)?;
        Ok(format!("{REF_PREFIX}{ns}/wal"))
    }

    /// Full name of the snapshot ref for `ns` at `unix_ms`.
    pub fn snapshot_ref(ns: &Namespace, unix_ms: u64) -> Result<String> {
        validate_namespace(ns)?;
        Ok(format!("{REF_PREFIX}{ns}/snapshots/{unix_ms}"))
    }

    /// Commit id of the WAL head of `ns`, if the namespace has any append.
    pub fn wal_head(&self, ns: &Namespace) -> Result<Option<ObjectId>> {
        self.ref_target(&Self::wal_ref(ns)?)
    }

    /// The chunk ids (BLAKE2b-256 hex of each append's payload) of `ns`,
    /// oldest first. Issue 2.4's push-rebase diffs on these.
    pub fn event_ids(&self, ns: &Namespace) -> Result<Vec<String>> {
        let mut out = Vec::new();
        for id in self.wal_commits(ns, None)? {
            let meta = self.read_wal_meta(id)?;
            out.push(chunk_id_from_path(&meta.chunk)?);
        }
        Ok(out)
    }

    /// Write a snapshot of every iota of `ns` up to the current WAL head
    /// under `refs/pim/<ns>/snapshots/<unix_ms>`. Returns the snapshot
    /// commit, or `None` when the namespace has no WAL.
    pub fn snapshot(&self, ns: &Namespace) -> Result<Option<ObjectId>> {
        let Some(head) = self.wal_head(ns)? else {
            return Ok(None);
        };
        let iotas = self.replay_full(ns)?;
        let payload = canonical_cbor(&iotas)?;
        let meta = SnapshotMeta {
            format: SNAPSHOT_FORMAT.into(),
            version: FORMAT_VERSION,
            ns: ns.to_string(),
            count: iotas.len(),
            wal_head: head.to_string(),
        };
        let meta_json = serde_json::to_vec(&meta).map_err(wal_err)?;
        let tree = self.write_tree(vec![
            self.blob_entry("meta.json", &meta_json)?,
            self.blob_entry("snapshot.cbor", &payload)?,
        ])?;

        // Pick a timestamp that is not already taken.
        let mut unix_ms = now_ms();
        loop {
            let name = Self::snapshot_ref(ns, unix_ms)?;
            if self.ref_target(&name)?.is_none() {
                let message = format!("pim snapshot ns={ns} count={}", iotas.len());
                let id = self.commit(&name, &message, tree, None)?;
                return Ok(Some(id));
            }
            unix_ms += 1;
        }
    }

    /// Snapshot refs of `ns` as `(unix_ms, commit id)`, oldest first.
    pub fn snapshots(&self, ns: &Namespace) -> Result<Vec<(u64, ObjectId)>> {
        validate_namespace(ns)?;
        let prefix = format!("{REF_PREFIX}{ns}/snapshots/");
        let mut out = Vec::new();
        for r in self.refs_with_prefix(&prefix)? {
            let (name, id) = r;
            let Some(ms) = name.strip_prefix(&prefix) else {
                continue;
            };
            if let Ok(ms) = ms.parse::<u64>() {
                out.push((ms, id));
            }
        }
        out.sort();
        Ok(out)
    }

    // ---- internals ------------------------------------------------------

    fn ref_target(&self, name: &str) -> Result<Option<ObjectId>> {
        let Some(r) = self.repo.try_find_reference(name).map_err(git_err)? else {
            return Ok(None);
        };
        Ok(r.target().try_id().map(ToOwned::to_owned))
    }

    /// `(full name, direct target)` of every reference under `prefix`.
    fn refs_with_prefix(&self, prefix: &str) -> Result<Vec<(String, ObjectId)>> {
        let platform = self.repo.references().map_err(git_err)?;
        let iter = platform
            .prefixed(BStr::new(prefix.as_bytes()))
            .map_err(git_err)?;
        let mut out = Vec::new();
        for r in iter {
            let r = r.map_err(git_err)?;
            let name = r.name().as_bstr().to_str_lossy().into_owned();
            if let Some(id) = r.target().try_id() {
                out.push((name, id.to_owned()));
            }
        }
        Ok(out)
    }

    /// Commits of the WAL chain of `ns`, oldest first, stopping *after*
    /// `stop_at` (exclusive) when given. Returns `None` if `stop_at` is not
    /// an ancestor of the head.
    fn wal_commits_until(
        &self,
        ns: &Namespace,
        stop_at: Option<ObjectId>,
    ) -> Result<Option<Vec<ObjectId>>> {
        let mut chain = Vec::new();
        let mut cursor = self.wal_head(ns)?;
        while let Some(id) = cursor {
            if Some(id) == stop_at {
                chain.reverse();
                return Ok(Some(chain));
            }
            chain.push(id);
            let commit = self.repo.find_commit(id).map_err(git_err)?;
            cursor = commit.parent_ids().next().map(|p| p.detach());
        }
        if stop_at.is_some() {
            return Ok(None);
        }
        chain.reverse();
        Ok(Some(chain))
    }

    fn wal_commits(&self, ns: &Namespace, stop_at: Option<ObjectId>) -> Result<Vec<ObjectId>> {
        self.wal_commits_until(ns, stop_at)?
            .ok_or_else(|| Error::Wal("snapshot wal_head is not in the WAL chain".into()))
    }

    fn read_blob_at(&self, commit: ObjectId, path: &str) -> Result<Vec<u8>> {
        let commit = self.repo.find_commit(commit).map_err(git_err)?;
        let tree = commit.tree().map_err(git_err)?;
        let entry = tree
            .lookup_entry_by_path(path)
            .map_err(git_err)?
            .ok_or_else(|| Error::Wal(format!("commit {} has no {path}", commit.id)))?;
        let mut blob = self.repo.find_blob(entry.id()).map_err(git_err)?;
        Ok(blob.take_data())
    }

    fn read_wal_meta(&self, commit: ObjectId) -> Result<WalMeta> {
        let bytes = self.read_blob_at(commit, "meta.json")?;
        let meta: WalMeta = serde_json::from_slice(&bytes).map_err(wal_err)?;
        if meta.format != META_FORMAT || meta.version != FORMAT_VERSION {
            return Err(Error::Wal(format!(
                "unsupported wal commit format {}/{}",
                meta.format, meta.version
            )));
        }
        Ok(meta)
    }

    fn read_chunk(&self, commit: ObjectId) -> Result<Vec<Iota>> {
        let meta = self.read_wal_meta(commit)?;
        let bytes = self.read_blob_at(commit, &meta.chunk)?;
        let iotas = decode_chunk(&bytes)?;
        if iotas.len() != meta.count {
            return Err(Error::Wal(format!(
                "chunk {} holds {} iotas, meta.json says {}",
                meta.chunk,
                iotas.len(),
                meta.count
            )));
        }
        Ok(iotas)
    }

    /// Every iota of `ns` by walking the whole WAL (no snapshot), in append
    /// order.
    fn replay_full(&self, ns: &Namespace) -> Result<Vec<Iota>> {
        let mut out = Vec::new();
        for id in self.wal_commits(ns, None)? {
            out.extend(self.read_chunk(id)?);
        }
        Ok(out)
    }

    /// Every iota of `ns` in append order, using the newest usable snapshot.
    fn replay_unsorted(&self, ns: &Namespace) -> Result<Vec<Iota>> {
        for (_, snap) in self.snapshots(ns)?.into_iter().rev() {
            let meta_bytes = self.read_blob_at(snap, "meta.json")?;
            let meta: SnapshotMeta = serde_json::from_slice(&meta_bytes).map_err(wal_err)?;
            if meta.format != SNAPSHOT_FORMAT || meta.version != FORMAT_VERSION {
                continue;
            }
            let Ok(wal_head) = ObjectId::from_hex(meta.wal_head.as_bytes()) else {
                continue;
            };
            let Some(tail) = self.wal_commits_until(ns, Some(wal_head))? else {
                // Snapshot anchored outside the current chain; try an older one.
                continue;
            };
            let payload = self.read_blob_at(snap, "snapshot.cbor")?;
            let mut out: Vec<Iota> = serde_cbor_2::from_slice(&payload).map_err(wal_err)?;
            if out.len() != meta.count {
                return Err(Error::Wal(format!(
                    "snapshot {snap} holds {} iotas, meta.json says {}",
                    out.len(),
                    meta.count
                )));
            }
            for id in tail {
                out.extend(self.read_chunk(id)?);
            }
            return Ok(out);
        }
        self.replay_full(ns)
    }

    fn blob_entry(&self, name: &str, bytes: &[u8]) -> Result<Entry> {
        let oid = self.repo.write_blob(bytes).map_err(git_err)?.detach();
        Ok(Entry {
            mode: EntryKind::Blob.into(),
            filename: name.into(),
            oid,
        })
    }

    fn write_tree(&self, mut entries: Vec<Entry>) -> Result<ObjectId> {
        entries.sort();
        let tree = gix::objs::Tree { entries };
        Ok(self.repo.write_object(&tree).map_err(git_err)?.detach())
    }

    /// Build the nested tree `dirs[0]/dirs[1]/.../<leaf>` and return the
    /// entry for `dirs[0]` to place in the parent.
    fn nested_tree(&self, dirs: &[&str], leaf: Entry) -> Result<Entry> {
        let Some((first, rest)) = dirs.split_first() else {
            return Ok(leaf);
        };
        let child = self.nested_tree(rest, leaf)?;
        let oid = self.write_tree(vec![child])?;
        Ok(Entry {
            mode: EntryKind::Tree.into(),
            filename: (*first).into(),
            oid,
        })
    }

    fn commit(
        &self,
        reference: &str,
        message: &str,
        tree: ObjectId,
        parent: Option<ObjectId>,
    ) -> Result<ObjectId> {
        let time = gix::date::Time::now_utc().to_string();
        let sig = gix::actor::SignatureRef {
            name: AUTHOR_NAME.into(),
            email: AUTHOR_EMAIL.into(),
            time: &time,
        };
        let id = self
            .repo
            .commit_as(sig, sig, reference, message, tree, parent)
            .map_err(git_err)?;
        Ok(id.detach())
    }
}

impl Journal for GitJournal {
    fn append(&mut self, ns: &Namespace, iotas: &[Iota]) -> Result<()> {
        let wal_ref = Self::wal_ref(ns)?;
        if iotas.is_empty() {
            return Ok(());
        }
        if let Some(stray) = iotas.iter().find(|i| &i.ns != ns) {
            return Err(Error::InvalidArgs(format!(
                "iota namespace {} does not match journal namespace {ns}",
                stray.ns
            )));
        }
        let payload = canonical_cbor(iotas)?;
        let event_id = event_id_hex(&payload);
        let chunk = encode_chunk_payload(&payload);
        let (y, m, d) = civil_from_ms(iotas[0].at);
        let chunk_path = format!("events/{y:04}/{m:02}/{d:02}/{event_id}.bin");

        let meta = WalMeta {
            format: META_FORMAT.into(),
            version: FORMAT_VERSION,
            ns: ns.to_string(),
            count: iotas.len(),
            chunk: chunk_path.clone(),
        };
        let meta_json = serde_json::to_vec(&meta).map_err(wal_err)?;

        let leaf = self.blob_entry(&format!("{event_id}.bin"), &chunk)?;
        let y = format!("{y:04}");
        let m = format!("{m:02}");
        let d = format!("{d:02}");
        let events = self.nested_tree(&["events", &y, &m, &d], leaf)?;
        let tree = self.write_tree(vec![self.blob_entry("meta.json", &meta_json)?, events])?;

        let parent = self.wal_head(ns)?;
        let message = format!("pim append ns={ns} count={}", iotas.len());
        self.commit(&wal_ref, &message, tree, parent)?;
        Ok(())
    }

    fn replay(&self, ns: &Namespace) -> Result<Vec<Iota>> {
        validate_namespace(ns)?;
        let mut out = self.replay_unsorted(ns)?;
        pim_core::journal::sort_iotas(&mut out);
        Ok(out)
    }

    fn namespaces(&self) -> Result<Vec<Namespace>> {
        let mut out = Vec::new();
        for (name, _) in self.refs_with_prefix(REF_PREFIX)? {
            let Some(rest) = name.strip_prefix(REF_PREFIX) else {
                continue;
            };
            if let Some(ns) = rest.strip_suffix("/wal")
                && !ns.contains('/')
            {
                out.push(Namespace::new(ns));
            }
        }
        out.sort();
        out.dedup();
        Ok(out)
    }
}

// ---- encoding -------------------------------------------------------------

/// Canonical CBOR of `iotas`: the serde encoding with every map's keys in
/// RFC 7049 §3.9 order (done by round-tripping through [`serde_cbor_2::Value`],
/// whose `Ord` is that order).
pub fn canonical_cbor(iotas: &[Iota]) -> Result<Vec<u8>> {
    let value = serde_cbor_2::value::to_value(iotas).map_err(wal_err)?;
    serde_cbor_2::to_vec(&value).map_err(wal_err)
}

/// BLAKE2b-256 of `payload`, lowercase hex: the event id / chunk filename.
pub fn event_id_hex(payload: &[u8]) -> String {
    let digest = Blake2b::<U32>::digest(payload);
    hex::encode(digest)
}

/// Chunk header (`GRITECNK`, version, codec) followed by `payload`.
pub fn encode_chunk_payload(payload: &[u8]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(8 + 2 + 1 + CHUNK_CODEC.len() + payload.len());
    buf.extend_from_slice(CHUNK_MAGIC);
    buf.extend_from_slice(&CHUNK_VERSION.to_le_bytes());
    buf.push(CHUNK_CODEC.len() as u8);
    buf.extend_from_slice(CHUNK_CODEC.as_bytes());
    buf.extend_from_slice(payload);
    buf
}

/// Encode `iotas` as a complete chunk. Returns `(chunk bytes, event id)`.
pub fn encode_chunk(iotas: &[Iota]) -> Result<(Vec<u8>, String)> {
    let payload = canonical_cbor(iotas)?;
    let id = event_id_hex(&payload);
    Ok((encode_chunk_payload(&payload), id))
}

/// Split a chunk into its CBOR payload, validating the header.
pub fn chunk_payload(data: &[u8]) -> Result<&[u8]> {
    let header_len = 8 + 2 + 1;
    if data.len() < header_len || &data[..8] != CHUNK_MAGIC {
        return Err(Error::Wal("chunk: bad magic".into()));
    }
    let version = u16::from_le_bytes([data[8], data[9]]);
    if version != CHUNK_VERSION {
        return Err(Error::Wal(format!("chunk: unsupported version {version}")));
    }
    let codec_len = data[10] as usize;
    let codec_end = header_len + codec_len;
    if data.len() < codec_end || &data[header_len..codec_end] != CHUNK_CODEC.as_bytes() {
        return Err(Error::Wal("chunk: unsupported codec".into()));
    }
    Ok(&data[codec_end..])
}

/// Decode a chunk into iotas.
pub fn decode_chunk(data: &[u8]) -> Result<Vec<Iota>> {
    serde_cbor_2::from_slice(chunk_payload(data)?).map_err(wal_err)
}

fn chunk_id_from_path(path: &str) -> Result<String> {
    path.rsplit('/')
        .next()
        .and_then(|f| f.strip_suffix(".bin"))
        .map(str::to_owned)
        .ok_or_else(|| Error::Wal(format!("malformed chunk path {path}")))
}

/// Reject namespaces that cannot be a single ref-name component:
/// `[A-Za-z0-9._-]+`, no leading `.`, not ending in `.lock`.
pub fn validate_namespace(ns: &Namespace) -> Result<()> {
    let s = ns.as_str();
    let ok = !s.is_empty()
        && !s.starts_with('.')
        && !s.ends_with(".lock")
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    if ok {
        Ok(())
    } else {
        Err(Error::InvalidArgs(format!(
            "namespace {s:?} is not a valid ref component ([A-Za-z0-9._-]+, no leading '.', not ending in '.lock')"
        )))
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// `(year, month, day)` in UTC for a unix-millisecond timestamp. Non-positive
/// values use the current time.
fn civil_from_ms(at: i64) -> (i64, u32, u32) {
    let ms = if at > 0 { at } else { now_ms() as i64 };
    // Howard Hinnant's days-to-civil algorithm.
    let z = ms.div_euclid(86_400_000) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_dates() {
        assert_eq!(civil_from_ms(1), (1970, 1, 1));
        assert_eq!(civil_from_ms(86_400_000), (1970, 1, 2));
        assert_eq!(civil_from_ms(951_782_400_000), (2000, 2, 29));
        assert_eq!(civil_from_ms(1_700_000_000_000), (2023, 11, 14));
    }

    #[test]
    fn namespace_validation() {
        for ok in ["local", "a.b", "A-1_x"] {
            validate_namespace(&Namespace::new(ok)).unwrap();
        }
        for bad in ["", ".hidden", "x.lock", "a/b", "sp ace", "ü"] {
            assert!(validate_namespace(&Namespace::new(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn chunk_header_roundtrip() {
        let chunk = encode_chunk_payload(b"\x80");
        assert!(chunk.starts_with(CHUNK_MAGIC));
        assert_eq!(chunk_payload(&chunk).unwrap(), b"\x80");
        assert!(chunk_payload(b"nope").is_err());
    }
}
