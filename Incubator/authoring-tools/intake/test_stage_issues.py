# MIT, Copyright (c) 2026 James Dixson.
import importlib.util
import json
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

MODULE = Path(__file__).with_name("stage_issues.py")
SPEC = importlib.util.spec_from_file_location("stage_issues", MODULE)
assert SPEC is not None and SPEC.loader is not None
STAGE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(STAGE)


class IntakeTests(unittest.TestCase):
    def test_warning_prefixed_json(self):
        result = subprocess.CompletedProcess([], 0, 'warning: harmless\n{"id":"test-1"}', '')
        with patch.object(STAGE.subprocess, "run", return_value=result):
            self.assertEqual(STAGE.bd("show", "test-1"), {"id": "test-1"})

    def test_zero_exit_error_json_fails(self):
        result = subprocess.CompletedProcess([], 0, '{"error":"broken"}', '')
        with patch.object(STAGE.subprocess, "run", return_value=result), self.assertRaisesRegex(RuntimeError, "broken"):
            STAGE.bd("status")

    def test_non_json_fails(self):
        result = subprocess.CompletedProcess([], 0, "not JSON", '')
        with patch.object(STAGE.subprocess, "run", return_value=result), self.assertRaisesRegex(RuntimeError, "no JSON"):
            STAGE.bd("status")

    def test_invalid_manifest_reports_path(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "bad.json"
            path.write_text("invalid")
            with self.assertRaisesRegex(ValueError, "bad.json"):
                STAGE.load(path)

    def test_unreceipted_existing_title_prevents_creation(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "items.json"
            receipt = Path(temp) / "receipt.json"
            path.write_text(json.dumps([{"key": "item", "title": "Existing", "body": "Body", "priority": 2}]))
            argv = [str(MODULE), "--manifest", str(path), "--receipt", str(receipt)]
            with patch("sys.argv", argv), patch.object(STAGE, "bd", return_value=[{"title":"Existing"}]) as call:
                with self.assertRaisesRegex(ValueError, "Unreceipted matching title"):
                    STAGE.main()
                call.assert_called_once_with("list", "--all", "--json")
            self.assertFalse(receipt.exists())


if __name__ == "__main__":
    unittest.main()
