"""Negative controls and confinement self-tests for probes/capture.py (plan-007 Issue 2.1).

Run: uv run --no-project python -m unittest discover -s probes -p 'test_*.py'

Real-bd tests mutate ONLY disposable sandboxes the harness creates under the system temp dir and
removes afterwards. No test targets a real database, not even to show that it is refused: the
refusals are exercised with decoy paths and fake binaries.
"""
from __future__ import annotations

import os
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import capture  # noqa: E402
from capture import InitFailed, IsolationError, Sandbox  # noqa: E402

HAVE_BD = shutil.which("bd") is not None
HOME_SENTINELS = ["~/.config/bd", "~/.config/beads", "~/.dolt", "~/.beads-planning", "~/.beads/formulas",
                  "~/.beads/shared-server"]


def scratch() -> Path:
    return Path(os.path.realpath(tempfile.mkdtemp(prefix="plan007-test-")))


class PreconditionRefusals(unittest.TestCase):
    """Fail-closed checks that run before any bd process exists."""

    def setUp(self):
        self.tmp = scratch()

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    def test_refuses_base_inside_git_work_tree(self):
        subprocess.run(["git", "init", "-q", str(self.tmp)], check=True)
        (self.tmp / "sub").mkdir()
        with self.assertRaises(IsolationError):
            Sandbox.create(base=self.tmp / "sub")
        self.assertEqual(sorted(p.name for p in (self.tmp / "sub").iterdir()), [])

    def test_refuses_base_below_beads_marker(self):
        for marker in capture.BEADS_MARKERS:
            with self.subTest(marker=marker):
                d = self.tmp / marker.strip(".") / "below"
                d.mkdir(parents=True)
                m = d.parent / marker
                m.mkdir() if marker != ".beads.gate.lock" else m.write_text("")
                with self.assertRaises(IsolationError):
                    Sandbox.create(base=d)

    def test_refuses_base_inside_operator_home(self):
        with self.assertRaises(IsolationError):
            capture.check_base(Path.home())

    def test_refuses_preexisting_destination(self):
        dest = self.tmp / "exists"
        dest.mkdir()
        (dest / "keep").write_text("x")
        with self.assertRaises(IsolationError):
            Sandbox.create_at(dest)
        self.assertEqual((dest / "keep").read_text(), "x")

    def test_refuses_routing_variables_and_outside_paths(self):
        sb = Sandbox.create(base=self.tmp)
        try:
            for k in ("BEADS_DIR", "BEADS_DB", "BD_SOCKET", "BEADS_DOLT_SERVER_HOST", "BEADS_DOLT_SHARED_SERVER",
                      "BD_OTEL_ENABLED", "BEADS_METRICS_ENDPOINT", "DOLT_REMOTE"):
                with self.subTest(var=k), self.assertRaises(IsolationError):
                    sb.env({k: "/elsewhere"})
            with self.assertRaises(IsolationError):
                sb.env({"BEADS_MAX_ROWS": "/outside/path"})
            self.assertEqual(sb.env({"BD_JSON_ENVELOPE": "1"})["BD_JSON_ENVELOPE"], "1")
            env = sb.env()
            self.assertTrue(all(not k.startswith(("BEADS_DIR", "BEADS_DB", "BEADS_DOLT", "DOLT_")) for k in env))
            for k, v in env.items():
                if v.startswith("/") and k != "PATH":
                    self.assertTrue(capture._within(v, str(sb.root)), k)
        finally:
            sb.cleanup()

    def test_argv_program_is_fixed_and_probe_tools_are_allowlisted(self):
        sb = Sandbox.create(base=self.tmp)
        try:
            with self.assertRaises(IsolationError):
                sb.run(["bd", "list"])
            with self.assertRaises(IsolationError):
                sb.probe_raw(["/bin/sh", "-c", "true"])
        finally:
            sb.cleanup()

    def test_cleanup_refuses_unmarked_directory(self):
        d = self.tmp / "unmarked"
        d.mkdir()
        sb = Sandbox.__new__(Sandbox)
        sb.root = d
        with self.assertRaises(IsolationError):
            sb.cleanup()
        self.assertTrue(d.exists())

    def test_failed_init_aborts_before_any_mutation(self):
        fake = self.tmp / "fakebin" / "bd"
        fake.parent.mkdir()
        fake.write_text("#!/bin/sh\necho fake-bd-called \"$@\" >&2\nexit 1\n")
        fake.chmod(0o755)
        sb = Sandbox.create(base=self.tmp, bd=str(fake))
        try:
            with self.assertRaises(InitFailed):
                sb.init()
            self.assertEqual([c.argv[1] for c in sb.calls], ["metrics", "init"])
        finally:
            sb.cleanup()

    def test_routing_outside_sandbox_fails_closed(self):
        sb = Sandbox.create(base=self.tmp)
        try:
            def fake_run(args, **kw):
                c = capture.Call(["bd", *args], 0, '{"path": "/elsewhere/.beads", "database_path": "/elsewhere/db"}', "", 0)
                sb.calls.append(c)
                return c
            sb.run = fake_run
            with self.assertRaises(IsolationError):
                sb.verify_routing()
        finally:
            sb.cleanup()


@unittest.skipUnless(sys.platform == "darwin" and shutil.which("sandbox-exec"), "requires macOS sandbox-exec")
class KernelConfinement(unittest.TestCase):
    """The sandbox profile itself, exercised with system tools against scratch targets we own."""

    def setUp(self):
        self.tmp = scratch()
        self.sb = Sandbox.create(base=self.tmp)
        self.outside = scratch()  # sibling scratch dir, outside the sandbox root

    def tearDown(self):
        self.sb.cleanup()
        shutil.rmtree(self.tmp, ignore_errors=True)
        shutil.rmtree(self.outside, ignore_errors=True)

    def test_write_outside_root_is_denied(self):
        target = self.outside / "canary"
        p = self.sb.probe_raw(["/usr/bin/touch", str(target)])
        self.assertNotEqual(p.returncode, 0)
        self.assertIn("Operation not permitted", p.stderr)
        self.assertFalse(target.exists())
        inside = self.sb.root / "work" / "ok"
        self.assertEqual(self.sb.probe_raw(["/usr/bin/touch", str(inside)]).returncode, 0)
        self.assertTrue(inside.exists())

    def test_network_is_denied_even_to_loopback(self):
        srv = socket.socket()
        srv.bind(("127.0.0.1", 0))
        srv.listen(4)
        port = srv.getsockname()[1]
        def serve():
            try:
                while True:
                    srv.accept()[0].close()
            except OSError:
                return
        threading.Thread(target=serve, daemon=True).start()
        try:
            unconfined = subprocess.run(["/usr/bin/nc", "-z", "-w", "2", "127.0.0.1", str(port)])
            self.assertEqual(unconfined.returncode, 0, "control: listener must be reachable unconfined")
            confined = self.sb.probe_raw(["/usr/bin/nc", "-v", "-z", "-w", "2", "127.0.0.1", str(port)])
            self.assertNotEqual(confined.returncode, 0)
            self.assertIn("Operation not permitted", confined.stderr)
        finally:
            srv.close()

    def test_unix_socket_connect_is_denied(self):
        path = str(self.outside / "s.sock")
        srv = socket.socket(socket.AF_UNIX)
        srv.bind(path)
        srv.listen(4)
        def serve():
            try:
                while True:
                    srv.accept()[0].close()
            except OSError:
                return
        threading.Thread(target=serve, daemon=True).start()
        try:
            argv = ["/usr/bin/nc", "-U", "-w", "1", path]
            unconfined = subprocess.run(argv, input="", capture_output=True, text=True)
            self.assertEqual(unconfined.returncode, 0, "control: unix listener reachable unconfined")
            # Differential control: the same profile minus `(deny network*)` must connect, so the
            # confined failure is attributable to the network denial (nc prints no message here).
            alt = self.sb.root / "alt-no-network-deny.sb"
            alt.write_text(self.sb.profile.read_text().replace("(deny network*)\n", ""))
            allowed = subprocess.run(["/usr/bin/sandbox-exec", "-f", str(alt), *argv], input="",
                                     capture_output=True, text=True)
            self.assertEqual(allowed.returncode, 0, "control: profile without network deny connects")
            confined = self.sb._exec(argv, self.sb.root / "work", "", 10)
            self.assertNotEqual(confined.returncode, 0)
        finally:
            srv.close()

    def test_real_home_is_unreadable(self):
        p = self.sb.probe_raw(["/bin/ls", capture.REAL_HOME])
        self.assertNotEqual(p.returncode, 0)
        self.assertIn("Operation not permitted", p.stderr)


@unittest.skipUnless(HAVE_BD and sys.platform == "darwin", "requires bd and macOS")
class RealBdRouting(unittest.TestCase):
    """Real bd, disposable stores only: routing is confined and inheritance does not leak."""

    def setUp(self):
        self.tmp = scratch()
        self.decoy = scratch()
        self.saved = {k: os.environ.get(k) for k in ("BEADS_DIR", "BEADS_DB", "BEADS_DOLT_SERVER_HOST", "BD_SOCKET")}

    def tearDown(self):
        for k, v in self.saved.items():
            if v is None:
                os.environ.pop(k, None)
            else:
                os.environ[k] = v
        shutil.rmtree(self.tmp, ignore_errors=True)
        shutil.rmtree(self.decoy, ignore_errors=True)

    def test_parent_routing_env_does_not_reach_bd(self):
        os.environ["BEADS_DIR"] = str(self.decoy / ".beads")
        os.environ["BEADS_DB"] = str(self.decoy / "db")
        os.environ["BEADS_DOLT_SERVER_HOST"] = "203.0.113.1"  # TEST-NET-3; network is denied regardless
        os.environ["BD_SOCKET"] = str(self.decoy / "sock")
        sb = Sandbox.create(base=self.tmp)
        try:
            info = sb.init()
            self.assertTrue(capture._within(info["path"], str(sb.root)))
            self.assertTrue(capture._within(info["database_path"], str(sb.root)))
            self.assertEqual(list(self.decoy.iterdir()), [], "decoy routing target must stay untouched")
        finally:
            sb.cleanup()

    def test_second_init_fails_closed(self):
        sb = Sandbox.create(base=self.tmp)
        try:
            sb.init()
            with self.assertRaises(InitFailed):
                sb.init()
        finally:
            sb.cleanup()

    def test_bd_writes_stay_inside_root_and_home_sentinels_unchanged(self):
        before = capture.sentinel_stats(HOME_SENTINELS)
        outside_before = sorted(p.name for p in self.tmp.iterdir())
        sb = Sandbox.create(base=self.tmp)
        try:
            sb.init()
            c = sb.run(["create", "confinement probe", "-t", "task", "--json"])
            self.assertEqual(c.exit, 0, c.stderr)
            state = sb.state()
            self.assertEqual([r["title"] for r in state], ["confinement probe"])
            listing = sb.fs_listing()
            self.assertIn("work/fx/.beads.gate.lock", listing)  # bd >= 1.3 lock lands in the sandbox
            self.assertIn("home/.config/bd/config.yaml", listing)  # per-user config redirected into the sandbox
            ps = subprocess.run(["/bin/ps", "-axo", "command"], capture_output=True, text=True).stdout
            self.assertNotIn(str(sb.root), ps, "no bd/dolt process may outlive its call (embedded mode)")
        finally:
            sb.cleanup()
        self.assertEqual(sorted(p.name for p in self.tmp.iterdir()), outside_before)
        self.assertEqual(capture.sentinel_stats(HOME_SENTINELS), before)


if __name__ == "__main__":
    unittest.main()
