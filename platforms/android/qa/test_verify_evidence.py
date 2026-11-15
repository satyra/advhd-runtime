"""Synthetic evidence only. Run with python -m unittest discover -s platforms/android/qa."""

import contextlib
import hashlib
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

import verify_evidence


class VerifyEvidenceTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name) / "evidence"
        self.root.mkdir()
        self.manifest = Path(self.directory.name) / "manifest.json"

    def artifact(self, name, content, **checks):
        path = self.root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(content)
        return {"path": name, "sha256": hashlib.sha256(content).hexdigest(), "size": len(content), **checks}

    def write_manifest(self, artifacts):
        self.manifest.write_text(json.dumps({
            "version": 1,
            "reference": "Synthetic expectations for the verifier tests, without a media oracle claim.",
            "artifacts": artifacts,
        }), encoding="utf-8")

    def run_verify(self, artifact):
        self.write_manifest([artifact])
        return verify_evidence.verify_evidence(self.root, self.manifest)

    def test_success_nested_json_text_and_streamed_binary(self):
        movie = {"movie": [{"frames": 3957, "pcm_frames": 6337531, "last_frame_sha256": "a" * 64}],
                 "passed": True, "preferences_unchanged": True, "cleanup": {"differences": []}}
        artifacts = [
            self.artifact("reports/movie.json", json.dumps(movie).encode(), json=[
                {"path": ["movie", 0, "frames"], "equals": 3957},
                {"path": ["movie", 0, "pcm_frames"], "equals": 6337531},
                {"path": ["movie", 0, "last_frame_sha256"], "equals": "a" * 64},
                {"path": ["passed"], "equals": True},
                {"path": ["preferences_unchanged"], "equals": True},
                {"path": ["cleanup", "differences"], "equals": []},
            ]),
            self.artifact("run.log", b"SAVE passed\n", text={"contains": ["SAVE passed"], "excludes": ["FAIL"]}),
            self.artifact("frame.bin", b"\x00\xff" * 600_000),
        ]
        self.write_manifest(artifacts)
        self.assertEqual(verify_evidence.verify_evidence(self.root, self.manifest), 3)

    def test_tamper_and_missing_artifact(self):
        artifact = self.artifact("run.log", b"passed")
        self.write_manifest([artifact])
        (self.root / "run.log").write_bytes(b"failed")
        with self.assertRaisesRegex(ValueError, "SHA-256"):
            verify_evidence.verify_evidence(self.root, self.manifest)
        (self.root / "run.log").unlink()
        with self.assertRaisesRegex(ValueError, "cannot resolve artifact"):
            verify_evidence.verify_evidence(self.root, self.manifest)

    def test_size_mismatch(self):
        artifact = self.artifact("run.log", b"passed")
        artifact["size"] += 1
        with self.assertRaisesRegex(ValueError, "size expected"):
            self.run_verify(artifact)

    def test_text_checks(self):
        for checks, message in [
            ({"contains": ["PASS"]}, "missing required marker"),
            ({"excludes": ["FAIL"]}, "prohibited token"),
            ({"contains": [""]}, "nonempty strings"),
        ]:
            with self.subTest(checks=checks), self.assertRaisesRegex(ValueError, message):
                self.run_verify(self.artifact("run.log", b"FAIL", text=checks))

    def test_json_missing_paths_and_exact_numeric_value(self):
        for path, expected in [(["frames"], 3958), (["absent"], 3957), (["items", -1], 1),
                               (["items", True], 1), (["items", 3], 1), (["items", "0"], 1)]:
            with self.subTest(path=path), self.assertRaisesRegex(ValueError, "JSON path"):
                self.run_verify(self.artifact("stats.json", b'{"frames":3957,"items":[1]}',
                                             json=[{"path": path, "equals": expected}]))

    def test_json_boolean_and_numeric_types(self):
        for actual, expected in [(False, 0), (0, False), (True, 1), ({"flag": False}, {"flag": 0}),
                                 ([False], [0]), (1, 1.0), (None, "null")]:
            with self.subTest(actual=actual, expected=expected), self.assertRaisesRegex(ValueError, "expected"):
                self.run_verify(self.artifact("value.json", json.dumps(actual).encode(),
                                             json=[{"path": [], "equals": expected}]))

    def test_json_decimal_does_not_round_into_an_expected_value(self):
        for actual, expected in [("1.0000000000000000001", 1.0), ("9007199254740993", 9007199254740992)]:
            with self.subTest(actual=actual), self.assertRaisesRegex(ValueError, "expected"):
                self.run_verify(self.artifact("number.json", actual.encode(), json=[{"path": [], "equals": expected}]))

    def test_invalid_paths_and_missing_digest(self):
        artifact = self.artifact("run.log", b"passed")
        for name in ["../run.log", "/run.log", "C:/run.log", "C:run.log", "dir/../run.log", "dir//run.log",
                     "dir/./run.log", "dir\\run.log", ""]:
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "invalid relative"):
                self.run_verify({**artifact, "path": name})
        del artifact["sha256"]
        with self.assertRaisesRegex(ValueError, "missing fields"):
            self.run_verify(artifact)

    def test_symlink_cannot_escape_root(self):
        outside = Path(self.directory.name) / "outside.log"
        outside.write_bytes(b"passed")
        link = self.root / "link.log"
        try:
            link.symlink_to(outside)
        except OSError as error:
            self.skipTest(f"symlink creation is unavailable: {error}")
        artifact = {"path": "link.log", "sha256": hashlib.sha256(b"passed").hexdigest()}
        with self.assertRaisesRegex(ValueError, "escapes evidence root"):
            self.run_verify(artifact)

    def test_internal_symlink_is_verified(self):
        artifact = self.artifact("actual.log", b"passed")
        try:
            (self.root / "link.log").symlink_to(self.root / "actual.log")
        except OSError as error:
            self.skipTest(f"symlink creation is unavailable: {error}")
        self.assertEqual(self.run_verify({**artifact, "path": "link.log"}), 1)

    @unittest.skipUnless(sys.platform == "win32", "Windows junction boundary")
    def test_directory_junction_cannot_escape_root(self):
        outside = Path(self.directory.name) / "outside"
        outside.mkdir()
        (outside / "run.log").write_bytes(b"passed")
        junction = self.root / "junction"
        result = subprocess.run(["cmd", "/c", "mklink", "/J", str(junction), str(outside)], capture_output=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.addCleanup(os.rmdir, junction)
        artifact = {"path": "junction/run.log", "sha256": hashlib.sha256(b"passed").hexdigest()}
        with self.assertRaisesRegex(ValueError, "escapes evidence root"):
            self.run_verify(artifact)

    def test_duplicate_keys_and_invalid_json_constants_fail(self):
        for content in [b'{"passed":true,"passed":false}', b'{"value":NaN}']:
            with self.subTest(content=content), self.assertRaises(ValueError):
                self.run_verify(self.artifact("invalid.json", content, json=[{"path": [], "equals": {}}]))

    def test_manifest_unknown_field_and_empty_artifacts_fail(self):
        self.write_manifest([])
        with self.assertRaisesRegex(ValueError, "nonempty array"):
            verify_evidence.verify_evidence(self.root, self.manifest)
        self.write_manifest([self.artifact("run.log", b"passed", typo={})])
        with self.assertRaisesRegex(ValueError, "unknown fields"):
            verify_evidence.verify_evidence(self.root, self.manifest)

    def test_cli_failure_is_nonzero_and_does_not_modify_artifact(self):
        artifact = self.artifact("run.log", b"FAIL", text={"contains": ["PASS"]})
        self.write_manifest([artifact])
        before = (self.root / "run.log").read_bytes()
        result = subprocess.run([sys.executable, str(Path(verify_evidence.__file__)), "--root", str(self.root),
                                 "--manifest", str(self.manifest)], capture_output=True, text=True)
        self.assertEqual(result.returncode, 1)
        self.assertIn("missing required marker", result.stderr)
        self.assertEqual((self.root / "run.log").read_bytes(), before)
        artifact["text"] = {"contains": ["FAIL"]}
        self.write_manifest([artifact])
        output = io.StringIO()
        with contextlib.redirect_stdout(output):
            self.assertEqual(verify_evidence.main(["--root", str(self.root), "--manifest", str(self.manifest)]), 0)
        self.assertIn("Verified 1", output.getvalue())


if __name__ == "__main__":
    unittest.main()
