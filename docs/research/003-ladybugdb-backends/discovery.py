# /// script
# requires-python = ">=3.14"
# dependencies = ["ladybug==0.22.3", "edn-format==0.7.5"]
# ///
"""Explicit start/connect protocol spike; starts only temporary test owners.
Author: James Dixson (dixson3). SPDX-License-Identifier: MIT.
"""

import fcntl
import json
import os
import signal
import subprocess
import sys
import tempfile
from pathlib import Path

from probe import Owner, canonical, request


def connect(root):
    root = Path(root).resolve()
    root.mkdir(parents=True, exist_ok=True)
    descriptor = root / "endpoint.json"
    with (root / "startup.lock").open("a+b") as gate:
        fcntl.flock(gate, fcntl.LOCK_EX)
        if descriptor.exists():
            endpoint = json.loads(descriptor.read_text())
            try:
                health = request(endpoint["port"], {"health": True})[0]
            except OSError:
                health = None
            if health is not None:
                if (
                    health.get("root") != str(root)
                    or health.get("store_id") != (root / "store-id").read_text()
                    or health.get("nonce") != endpoint["nonce"]
                ):
                    raise ValueError("endpoint_identity_mismatch")
                return endpoint
        owner = Owner(root, "b")
        try:
            temporary = descriptor.with_suffix(".tmp")
            temporary.write_text(canonical(owner.ready))
            os.replace(temporary, descriptor)
        except OSError:
            owner.stop()
            raise
        # Detach only AFTER discovery evidence exists for scratch cleanup.
        owner.detach()
        return owner.ready


def stop(endpoint):
    # Only callers from this scratch test. Identity is not authentication.
    try:
        health = request(endpoint["port"], {"health": True})[0]
    except OSError:
        return
    if health.get("nonce") != endpoint["nonce"]:
        return  # A stopped endpoint's port was reused; never kill its replacement.
    assert health["pid"] == endpoint["pid"]
    assert health["root"] == endpoint["root"]
    assert health["store_id"] == endpoint["store_id"]
    os.kill(health["pid"], signal.SIGKILL)
    with (Path(endpoint["root"]) / "owner.lock").open("a+b") as gate:
        fcntl.flock(gate, fcntl.LOCK_EX)


def main():
    if len(sys.argv) > 1:
        print(canonical(connect(sys.argv[1])))
        return
    results = {}
    active = []
    # Stop owners before deleting any scratch files, even on assertion failure.
    with tempfile.TemporaryDirectory(prefix="pim-discovery-") as scratch:
        root = Path(scratch)
        try:
            store = root / "repo"
            store.mkdir()
            alias = root / "worktree-store-alias"
            alias.symlink_to(store, target_is_directory=True)
            processes = [
                subprocess.Popen(
                    [sys.executable, __file__, str(store if i % 2 else alias)],
                    stdout=subprocess.PIPE,
                    stderr=subprocess.PIPE,
                    text=True,
                )
                for i in range(8)
            ]
            endpoints = []
            failures = []
            for proc in processes:
                out, err = proc.communicate(timeout=30)
                if proc.returncode:
                    failures.append(err)
                else:
                    endpoints.append(json.loads(out))
            assert not failures, failures
            first = endpoints[0]
            active.append(first)
            assert all(e == first for e in endpoints)
            results["eight_short_lived_clients_and_alias_connect_one_owner"] = True
            request(first["port"], {"id": "init", "op": {"creates": ["counter"]}})
            second = connect(root / "other-repo")
            active.append(second)
            assert (
                second["pid"] != first["pid"]
                and second["store_id"] != first["store_id"]
            )
            results["different_stores_have_independent_owners"] = True
            descriptor = store / "endpoint.json"
            for wrong in (second, {**first, "nonce": "stale-generation"}):
                descriptor.write_text(canonical(wrong))
                try:
                    connect(store)
                except ValueError as error:
                    assert str(error) == "endpoint_identity_mismatch"
                else:
                    raise AssertionError("wrong endpoint accepted")
            results["live_wrong_store_endpoint_refused"] = True
            results["same_store_wrong_generation_refused"] = True
            descriptor.write_text(canonical(first))
            stop(first)
            active.remove(first)
            replacement = connect(store)
            active.append(replacement)
            assert replacement["store_id"] == first["store_id"]
            assert replacement["nonce"] != first["nonce"]
            assert request(replacement["port"], {"read": True})[0]["nodes"] == [
                ["counter", "", 0]
            ]
            results["dead_owner_restarted_from_stale_descriptor"] = True
        finally:
            # Also collect a published owner if its launching client failed before
            # reporting readiness to this parent. Only inspect this test's directory.
            published = [
                json.loads(p.read_text()) for p in root.glob("*/endpoint.json")
            ]
            unique = {e["nonce"]: e for e in [*active, *published]}
            errors = []
            for endpoint in unique.values():
                try:
                    stop(endpoint)
                except (OSError, AssertionError) as error:
                    errors.append(str(error))
            assert not errors, errors
    out = Path(__file__).parent / "receipts/discovery.json"
    out.write_text(json.dumps(results, indent=2) + "\n")
    print(canonical(results))


if __name__ == "__main__":
    main()
