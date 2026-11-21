#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.12"
# ///
"""Framing-only classifier for a LadybugDB v0.22.3 (storage 49) WAL with checksums.

PROTOTYPE / DIAGNOSTIC TOOL for plan `ladybugdb-wal-recovery-amendment`,
node `prove-recovery-design`. Not shipping code. Reads a file, never writes it.

Format (bundled lbug-src, wal.cpp writeHeader, local_wal.cpp, wal_record.cpp,
checksum_writer.cpp, common/checksum.cpp):

  header object : uuid(16) | enableChecksums(u8)        | checksum(u64)
  record object : length(u64) | type(u8) ... payload ... | checksum(u64)
                  checksum covers length + body (ChecksumWriter entry buffer)

Only framing, record type and checksum are interpreted; payloads are not.

Classification of the bytes after the last valid COMMIT (or CHECKPOINT) boundary:
  clean           file ends exactly at a commit boundary
  torn-tail       the tail is >=0 checksum-valid non-COMMIT records of one open
                  transaction, followed by at most one record object cut off by
                  EOF (length or body or checksum incomplete). Under the process-
                  death fault model this is an append that never finished.
  refuse:*        anything else: bad header, checksum mismatch on a complete
                  object, unknown type, length over bound, zero length, type 0,
                  a COMMIT/CHECKPOINT after a bad region, BEGIN inside an open
                  transaction, CHECKPOINT tail state, trailing zero fill.

Output: JSON on stdout. Exit 0 always for a successful scan (decision is in
the JSON); exit 2 on usage/IO error.

Author: James Dixson. MIT.
"""

from __future__ import annotations

import json
import struct
import sys
from pathlib import Path

M64 = (1 << 64) - 1
KNOWN = {1: "BEGIN", 2: "COMMIT", 13: "COPY_TABLE", 14: "CREATE_CATALOG_ENTRY",
         15: "CREATE_INDEX", 16: "DROP_CATALOG_ENTRY", 17: "ALTER_TABLE_ENTRY",
         18: "UPDATE_SEQUENCE", 19: "UPDATE_SEQUENCE_NAMED", 30: "TABLE_INSERTION",
         31: "NODE_DELETION", 32: "NODE_UPDATE", 33: "REL_DELETION",
         34: "REL_DETACH_DELETE", 35: "REL_UPDATE", 100: "LOAD_EXTENSION",
         254: "CHECKPOINT"}
HEADER_LEN = 16 + 1 + 8
MAX_RECORD = 1 << 30  # allocation bound for the classifier (1 GiB)


def _ck_word(x: int) -> int:
    return (x * 0xBF58476D1CE4E5B9) & M64


def _ck_rem(b: bytes) -> int:
    m, r = 0xC6A4A7935BD1E995, 47
    h = (0xE17A1465 ^ (len(b) * m)) & M64
    n = len(b) // 8
    for i in range(n):
        k = struct.unpack_from("<Q", b, i * 8)[0]
        k = (k * m) & M64
        k ^= k >> r
        k = (k * m) & M64
        h ^= k
        h = (h * m) & M64
    tail = b[n * 8:]
    if tail:
        for j in range(len(tail) - 1, -1, -1):
            h ^= tail[j] << (8 * j)
        h = (h * m) & M64
    h ^= h >> r
    h = (h * m) & M64
    h ^= h >> r
    return h


def checksum(b: bytes) -> int:
    res = 5381
    n = len(b) // 8
    words = struct.unpack_from(f"<{n}Q", b, 0) if n else ()
    for w in words:
        res ^= _ck_word(w)
    if len(b) % 8:
        res ^= _ck_rem(b[n * 8:])
    return res & M64


def scan(data: bytes) -> dict:
    out: dict = {"bytes": len(data), "records": 0, "commits": 0, "checkpoints": 0,
                 "last_boundary": None, "decision": None, "reason": None,
                 "tail_records": [], "types": {}}
    if len(data) == 0:
        out.update(decision="clean", last_boundary=0, reason="empty WAL")
        return out
    if len(data) < HEADER_LEN:
        out.update(decision="refuse:header", reason="file shorter than header")
        return out
    hdr = data[:17]
    if checksum(hdr) != struct.unpack_from("<Q", data, 17)[0]:
        out.update(decision="refuse:header", reason="header checksum mismatch")
        return out
    if data[16] != 1:
        out.update(decision="refuse:header", reason="WAL written without checksums")
        return out
    out["database_id"] = hdr[:16].hex()
    pos = HEADER_LEN
    boundary = HEADER_LEN
    open_txn = False
    tail: list[dict] = []
    while pos < len(data):
        rem = len(data) - pos
        if rem < 8:
            return _tail(out, data, boundary, tail, pos, "length field cut by EOF")
        (length,) = struct.unpack_from("<Q", data, pos)
        if length == 0 or length > MAX_RECORD:
            if data[pos:].count(0) == rem:
                out.update(decision="refuse:zero-fill", last_boundary=boundary,
                           reason=f"{rem} trailing zero bytes at {pos}")
                return out
            out.update(decision="refuse:length", last_boundary=boundary,
                       reason=f"invalid record length {length} at {pos}")
            return out
        end = pos + 8 + length + 8
        if end > len(data):
            if pos + 8 + 1 <= len(data) and data[pos + 8] not in KNOWN:
                out.update(decision="refuse:type", last_boundary=boundary,
                           reason=f"unknown type {data[pos + 8]} in cut record at {pos}")
                return out
            return _tail(out, data, boundary, tail, pos,
                         f"record of length {length} cut by EOF ({rem} bytes present)")
        entry = data[pos:pos + 8 + length]
        (ck,) = struct.unpack_from("<Q", data, pos + 8 + length)
        if checksum(entry) != ck:
            out.update(decision="refuse:checksum", last_boundary=boundary,
                       reason=f"checksum mismatch on complete record at {pos}",
                       later_commit_after_bad=_later_commit(data, end))
            return out
        rtype = data[pos + 8]
        name = KNOWN.get(rtype)
        if name is None:
            out.update(decision="refuse:type", last_boundary=boundary,
                       reason=f"unknown record type {rtype} at {pos}")
            return out
        out["records"] += 1
        out["types"][name] = out["types"].get(name, 0) + 1
        if name == "BEGIN":
            if open_txn:
                out.update(decision="refuse:structure", last_boundary=boundary,
                           reason=f"BEGIN inside open transaction at {pos}")
                return out
            open_txn = True
            tail = [{"offset": pos, "type": name, "bytes": end - pos}]
        elif name == "COMMIT":
            open_txn = False
            out["commits"] += 1
            boundary = end
            tail = []
        elif name == "CHECKPOINT":
            if open_txn:
                out.update(decision="refuse:structure", last_boundary=boundary,
                           reason=f"CHECKPOINT inside open transaction at {pos}")
                return out
            out["checkpoints"] += 1
            boundary = end
            tail = []
        else:
            if not open_txn:
                # auto-commit statements log BEGIN implicitly (LocalWAL::addNewWALRecord)
                out.update(decision="refuse:structure", last_boundary=boundary,
                           reason=f"{name} outside a transaction at {pos}")
                return out
            tail.append({"offset": pos, "type": name, "bytes": end - pos})
        pos = end
    out["last_boundary"] = boundary
    if boundary == len(data):
        out.update(decision="clean", reason="ends at a COMMIT/CHECKPOINT boundary")
    else:
        out.update(decision="torn-tail", reason="open transaction without COMMIT at EOF",
                   tail_records=tail, discard_bytes=len(data) - boundary)
    return out


def records(data: bytes) -> list[tuple[int, int, int]]:
    """(offset, end, type) for each complete checksum-valid record of a clean prefix."""
    out, pos = [], HEADER_LEN
    while pos + 8 <= len(data):
        (length,) = struct.unpack_from("<Q", data, pos)
        end = pos + 16 + length
        if length == 0 or length > MAX_RECORD or end > len(data):
            break
        if checksum(data[pos:pos + 8 + length]) != struct.unpack_from("<Q", data, pos + 8 + length)[0]:
            break
        out.append((pos, end, data[pos + 8]))
        pos = end
    return out


def commit_ends(data: bytes) -> list[int]:
    """End offsets of each COMMIT record (index 0 is the header end)."""
    return [HEADER_LEN] + [e for (_, e, t) in records(data) if t == 2]


def _later_commit(data: bytes, start: int) -> bool:
    """Best effort: does any checksum-valid COMMIT object start after `start`?"""
    for p in range(start, max(start, len(data) - 25)):
        (ln,) = struct.unpack_from("<Q", data, p)
        if (
            1 <= ln <= 64
            and p + 16 + ln <= len(data)
            and data[p + 8] == 2
            and checksum(data[p:p + 8 + ln]) == struct.unpack_from("<Q", data, p + 8 + ln)[0]
        ):
            return True
    return False


def _tail(out, data, boundary, tail, pos, why):
    cut = data[pos:]
    if cut and cut.count(0) == len(cut) and len(cut) >= 8:
        out.update(decision="refuse:zero-fill", last_boundary=boundary,
                   reason=f"{len(cut)} trailing zero bytes at {pos}")
        return out
    out.update(decision="torn-tail", last_boundary=boundary, reason=why,
               tail_records=tail + [{"offset": pos, "type": "CUT", "bytes": len(cut)}],
               discard_bytes=len(data) - boundary)
    return out


def main(argv: list[str]) -> int:
    if len(argv) != 2:
        print("usage: walscan.py WALFILE", file=sys.stderr)
        return 2
    p = Path(argv[1])
    try:
        data = p.read_bytes()
    except OSError as e:
        print(f"walscan: {e}", file=sys.stderr)
        return 2
    res = scan(data)
    res["path"] = str(p)
    print(json.dumps(res, sort_keys=True))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
