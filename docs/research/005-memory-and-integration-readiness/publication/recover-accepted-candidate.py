#!/usr/bin/env -S uv run --script
"""Recover the hash-verified documents-bindings candidate; James Dixson (dixson3)."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import stat
import subprocess
import tarfile
from datetime import UTC, datetime
from pathlib import Path

ROOT = Path('/Users/james/workspace/dixson3')
SOURCE = ROOT / 'pim-ladybugdb-option-b'
DEST = ROOT / 'pim-journal-authority-candidate'
PUBLICATION = ROOT / 'pim/docs/research/005-memory-and-integration-readiness/publication'
ATTEMPT = ROOT / 'pim/docs/plans/ladybugdb-journal-authority/execution/attempts/product@documents-bindings#1'
INVENTORY = ATTEMPT / 'artifacts/evidence/tree-post.sha256'
ARCHIVE = SOURCE / '.authority-evidence/baseline-source.tar.gz'
BASE = '1dcdd08d611a2c25b00b5d7a90a6d98a97b429c3'
INVENTORY_HASH = '6eb6547b4651a47dd310efab3192bbe0b7f7b54120563bf3d08425f55e73e9f0'
ARCHIVE_PATHS = {'crates/pim-ladybug/src/engine.rs', 'crates/pim-regression/Cargo.toml', 'crates/pim-regression/src/lib.rs'}
REVERSE_PATHS = {'crates/pim-core/src/authority.rs', 'crates/pim-core/src/error.rs', 'crates/pim-ladybug/src/store.rs', 'crates/pim-owner/src/error.rs'}
EXCLUDED = {'crates/pim-regression/src/authority_fixture.rs', 'crates/pim-regression/src/bin/pim-authority-measure.rs'}


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def git(*args: str) -> str:
    return subprocess.check_output(['git', '-C', str(DEST), *args], text=True)


def remove_region(text: str, start: str, end: str) -> str:
    assert text.count(start) == 1, start
    first = text.index(start)
    last = text.index(end, first)
    return text[:first] + text[last:]


def reverse(name: str, data: bytes) -> bytes:
    text = data.decode('utf-8')
    if name == 'crates/pim-core/src/authority.rs':
        text, count = re.subn(r'    /// The command exceeds the frozen command bound.*?    CommandTooLarge,\n', '', text, flags=re.S)
        assert count == 1
        start = text.index('/// Largest supported command, in mutations')
        end = text.index('\n}\n', text.index('pub fn command_too_large', start)) + 3
        assert text[end] == '\n'
        text = text[:start] + text[end + 1:]
        start = text.index('\n    /// Stable error-envelope code')
        end = text.index('\n    }', start) + 6
        text = text[:start] + text[end:]
        old = '\n    }\n\n}\n\n/// A held command-wide'
        assert text.count(old) == 1
        text = text.replace(old, '\n    }\n}\n\n/// A held command-wide')
    elif name.endswith('/error.rs'):
        prefix, outcome = ('Error::CommandOutcome', 'crate::authority::CommandOutcome') if '/pim-core/' in name else ('OwnerError::Command', 'pim_core::authority::CommandOutcome')
        old = f'{prefix}(o) => o.error_code(),'
        assert text.count(old) == 1
        text = text.replace(old, f'{prefix}(o) => match o.as_ref() {{\n                {outcome}::Rejected {{ .. }} => "command_rejected",\n                other => other.code(),\n            }},')
    elif name == 'crates/pim-ladybug/src/store.rs':
        text, count = re.subn(r'        use pim_core::authority::\{\n            MAX_COMMAND_MUTATIONS.*?        };\n', '', text, flags=re.S)
        assert count == 1
        text = remove_region(text, '        // Journal-authority command bound', '        for mut m in muts {')
        text = remove_region(text, '            if bounded {', '            t.overlay.fold')
        text = remove_region(text, '/// Bytes one staged event contributes', 'fn now_ms()')
        old = '        .checkpoint_threshold(i64::try_from(config.checkpoint_threshold_bytes).unwrap_or(i64::MAX))\n'
        assert text.count(old) == 1
        text = text.replace(old, '')
    else:
        raise ValueError(name)
    return text.encode('utf-8')


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--apply', action='store_true', required=True)
    parser.parse_args()
    assert DEST.resolve() == DEST and DEST != SOURCE
    assert git('rev-parse', 'HEAD').strip() == BASE
    assert git('branch', '--show-current').strip() == 'candidate/journal-authority'
    assert not git('status', '--porcelain=v1', '--untracked-files=all').strip(), 'Candidate must be clean'
    inventory_bytes = INVENTORY.read_bytes()
    assert digest(inventory_bytes) == INVENTORY_HASH
    try:
        result = json.loads((ATTEMPT / 'result.json').read_text())
    except (OSError, json.JSONDecodeError) as exc:
        raise RuntimeError('Cannot read accepted-stage result; refusing recovery') from exc
    assert result['outputs']['artifact_sha256']['evidence/tree-post.sha256'] == INVENTORY_HASH
    expected = {}
    for line in inventory_bytes.decode().splitlines():
        sha, name = line.split(None, 1)
        path = Path(name)
        assert not path.is_absolute() and '..' not in path.parts and '.git' not in path.parts
        assert name not in expected
        expected[name] = sha
    assert len(expected) == 1901 and not EXCLUDED.intersection(expected)
    payloads, provenance, before = {}, {}, {}
    for name, sha in expected.items():
        src = SOURCE / name
        assert src.is_file() and not src.is_symlink(), name
        data = src.read_bytes()
        mode = stat.S_IMODE(src.stat().st_mode)
        before[name] = {'sha256': digest(data), 'mode': mode}
        if digest(data) == sha:
            payloads[name] = (data, mode)
            provenance[name] = {'method': 'matching_current_file', 'source': str(src)}
        else:
            assert name in ARCHIVE_PATHS | REVERSE_PATHS, f'Unexpected mismatch: {name}'
    assert len(payloads) == 1894
    with tarfile.open(ARCHIVE, 'r:gz') as archive:
        members = {member.name.removeprefix('./'): member for member in archive.getmembers()}
        for name in sorted(ARCHIVE_PATHS):
            member = members[name]
            assert member.isfile()
            stream = archive.extractfile(member)
            assert stream is not None, name
            data = stream.read()
            assert digest(data) == expected[name], name
            mode = stat.S_IMODE(member.mode)
            assert (mode & 0o111) == (before[name]['mode'] & 0o111), name
            payloads[name] = (data, mode)
            provenance[name] = {'method': 'matching_archive_member', 'source': str(ARCHIVE), 'member': member.name}
    for name in sorted(REVERSE_PATHS):
        data = reverse(name, (SOURCE / name).read_bytes())
        assert digest(data) == expected[name], f'Reversal failed accepted hash: {name}'
        payloads[name] = (data, before[name]['mode'])
        provenance[name] = {'method': 'hash_verified_performance_reversal', 'source': str(SOURCE / name)}
    assert len(payloads) == 1901
    tracked = set(git('ls-files', '-z').split('\0')) - {''}
    removed = sorted(tracked - expected.keys())
    for name in sorted(tracked | expected.keys()):
        target = DEST / name
        assert target.resolve().is_relative_to(DEST) and '.git' not in Path(name).parts
        assert not target.is_symlink()
        for parent in target.parents:
            if parent == DEST:
                break
            assert not parent.is_symlink()
    # All source content and destination boundaries have passed before mutation.
    PUBLICATION.mkdir(parents=True, exist_ok=True)
    shutil.copy2(INVENTORY, PUBLICATION / 'accepted-tree-post.sha256')
    for name in removed:
        target = DEST / name
        if target.exists():
            assert target.is_file(), name
            target.unlink()
    for name, (data, mode) in payloads.items():
        target = DEST / name
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
        target.chmod(mode)
    fmt_log = PUBLICATION / 'candidate-cargo-fmt-check.log'
    with fmt_log.open('wb') as output:
        fmt = subprocess.run(['cargo', 'fmt', '--all', '--', '--check'], cwd=DEST, stdout=output, stderr=subprocess.STDOUT)
    actual_files = set()
    symlinks = []
    for directory, dirs, files in os.walk(DEST, followlinks=False):
        dirs[:] = [name for name in dirs if name != '.git']
        for name in dirs + files:
            path = Path(directory) / name
            if path.is_symlink():
                symlinks.append(str(path.relative_to(DEST)))
        for name in files:
            path = Path(directory) / name
            relative = str(path.relative_to(DEST))
            if relative != '.git':
                actual_files.add(relative)
    checks = []
    for name, sha in expected.items():
        path = DEST / name
        data = path.read_bytes()
        mode = stat.S_IMODE(path.stat().st_mode)
        checks.append({'path': name, 'expected_sha256': sha, 'actual_sha256': digest(data), 'hash_matches': digest(data) == sha, 'size_bytes': len(data), 'mode': oct(mode), 'expected_mode': oct(payloads[name][1]), 'mode_matches': mode == payloads[name][1], **provenance[name]})
    source_unchanged = all((SOURCE / name).is_file() and digest((SOURCE / name).read_bytes()) == state['sha256'] and stat.S_IMODE((SOURCE / name).stat().st_mode) == state['mode'] for name, state in before.items())
    raw = git('diff', '--raw', '--no-abbrev', '--no-renames').splitlines()
    mode_changes = []
    for line in raw:
        fields = line.split('\t', 1)
        metadata = fields[0].split()
        old, new = metadata[0].removeprefix(':'), metadata[1]
        if old != new and old != '000000' and new != '000000':
            mode_changes.append({'path': fields[1], 'old': old, 'new': new})
    stat_text = git('diff', '--stat', '--no-renames')
    (PUBLICATION / 'candidate-git-diff-stat.txt').write_text(stat_text)
    report = {
        'schema': 'pim-candidate-source-recovery/1', 'time_utc': datetime.now(UTC).isoformat(),
        'candidate': str(DEST), 'branch': git('branch', '--show-current').strip(), 'base_commit': BASE,
        'accepted_attempt': str(ATTEMPT), 'inventory_sha256': INVENTORY_HASH,
        'recovery_script_sha256': digest(Path(__file__).read_bytes()), 'archive_sha256': digest(ARCHIVE.read_bytes()),
        'counts': {'inventory': len(expected), 'copied_matching': 1894, 'archive_restored': 3, 'reversed': 4, 'hash_matches': sum(c['hash_matches'] for c in checks)},
        'removed_baseline_tracked_paths': removed, 'excluded_paths': sorted(EXCLUDED),
        'extras': sorted(actual_files - expected.keys()), 'missing': sorted(expected.keys() - actual_files),
        'symlinks': symlinks, 'files_over_50MB': [{'path': c['path'], 'size_bytes': c['size_bytes']} for c in checks if c['size_bytes'] > 50_000_000],
        'source_inventory_files_unchanged': source_unchanged,
        'mode_changes_existing_tracked': mode_changes,
        'cargo_fmt': {'command': ['cargo', 'fmt', '--all', '--', '--check'], 'exit_code': fmt.returncode, 'log': str(fmt_log), 'log_sha256': digest(fmt_log.read_bytes())},
        'git_diff_shortstat': git('diff', '--shortstat', '--no-renames').strip(),
        'git_diff_stat_file': str(PUBLICATION / 'candidate-git-diff-stat.txt'),
        'git_untracked_paths': git('ls-files', '--others', '--exclude-standard', '-z').strip('\0').split('\0'),
        'files': checks,
    }
    report['verified'] = all(c['hash_matches'] and c['mode_matches'] for c in checks) and not report['extras'] and not report['missing'] and not symlinks and source_unchanged and fmt.returncode == 0
    destination = PUBLICATION / 'candidate-source-recovery.json'
    destination.write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps({key: value for key, value in report.items() if key not in ['files', 'git_untracked_paths', 'removed_baseline_tracked_paths']}, indent=2))
    print(f'Removed baseline tracked paths: {len(removed)}; untracked candidate paths: {len(report["git_untracked_paths"])}')
    assert report['verified'], f'Unexpected discrepancy; see {destination}'


if __name__ == '__main__':
    main()
