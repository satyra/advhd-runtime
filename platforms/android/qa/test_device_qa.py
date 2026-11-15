"""Offline safety regressions. Every subprocess call in these tests is mocked."""

import importlib.util
import io
import json
from pathlib import Path
import subprocess
import tempfile
import tarfile
import unittest
from unittest.mock import patch

import device_qa


class DeviceQATest(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.config_path = self.root / "config.json"
        self.config = dict(adb="adb-test", ldconsole="ld-test", instance_index="10", instance_name="qa-instance",
                           adb_serial="emulator-9998", ro_serialno="test-device", package="org.example.probe",
                           evidence_dir="evidence", run_prefix="testrun-")
        self.write_config()
        self.qa = device_qa.DeviceQA(self.config_path)
        self.qa.base.mkdir()
        self.state = dict(scope=self.qa.scope, run_id="a" * 32, identity=self.qa.identity, prefs_stable=True,
                          prefs={}, archives={}, apk=[], test_apk_paths=[], test_apk_sha256=[],
                          inventory={key: [] for key in (
                              "game_listing", "resource_hash", "resource_stat", "external_listing", "external_hash",
                              "external_stat", "private_listing", "private_hash", "cache_hash", "tmp_listing")})
        self.save_baseline()
        self.subprocess = patch.object(device_qa.subprocess, "run", side_effect=self.respond).start()
        self.addCleanup(patch.stopall)
        self.device_outputs = {}
        self.instrumentation = b"CASE passed\nINSTRUMENTATION_CODE: -1\n"

    def write_config(self):
        self.config_path.write_text(json.dumps(self.config))

    def save_baseline(self):
        (self.qa.base / "baseline.json").write_text(json.dumps(self.state))

    def respond(self, args, **kwargs):
        command = tuple(map(str, args))
        if command == ("ld-test", "list2"):
            output = b"10,qa-instance,0,0,1,12,13\n"
        elif command == ("ld-test", "adb", "--index", "10", "--command", "shell getprop ro.serialno"):
            output = b"test-device\n"
        elif command == ("adb-test", "-s", "emulator-9998", "shell", "getprop", "ro.serialno"):
            output = b"test-device\n"
        elif command[:7] == ("adb-test", "-s", "emulator-9998", "shell", "am", "instrument", "-w"):
            output = self.instrumentation
        else:
            output = self.device_outputs.get(command, b"")
        return subprocess.CompletedProcess(command, 0, output, b"")

    def commands(self):
        return [tuple(map(str, call.args[0])) for call in self.subprocess.call_args_list]

    def mutations(self):
        return [command for command in self.commands()
                if any(word in command for word in ("push", "install", "uninstall", "rm", "cp", "force-stop", "instrument", "-xf"))]

    def test_import_has_no_subprocess_side_effects(self):
        module = importlib.util.spec_from_file_location("device_qa_import_test", Path(device_qa.__file__))
        self.subprocess.reset_mock()
        module.loader.exec_module(importlib.util.module_from_spec(module))
        self.subprocess.assert_not_called()

    def test_identity_mismatch_blocks_push(self):
        source = self.root / "input.txt"
        source.write_text("input")
        original = self.respond

        def mismatch(args, **kwargs):
            result = original(args, **kwargs)
            if args[-3:] == ("shell", "getprop", "ro.serialno"):
                result.stdout = b"another-device\n"
            return result

        self.subprocess.side_effect = mismatch
        with self.assertRaisesRegex(RuntimeError, "identities disagree"):
            self.qa.push(source)
        self.assertEqual(self.mutations(), [])
        self.assertFalse(list(self.qa.base.glob("owned-*")))

    def test_duplicate_or_misnamed_instance_blocks_mutation(self):
        original = self.respond

        def duplicate(args, **kwargs):
            result = original(args, **kwargs)
            if tuple(args) == ("ld-test", "list2"):
                result.stdout += b"11,qa-instance,0,0,1,12,13\n"
            return result

        self.subprocess.side_effect = duplicate
        with self.assertRaisesRegex(RuntimeError, "one running"):
            self.qa.claim("private", "test")
        self.assertEqual(self.mutations(), [])

    def test_gbk_listing_with_another_chinese_instance(self):
        self.config["ldconsole_encoding"] = "gbk"
        self.write_config()
        qa = device_qa.DeviceQA(self.config_path)
        original = self.respond

        def encoded_listing(args, **kwargs):
            result = original(args, **kwargs)
            if tuple(args) == ("ld-test", "list2"):
                result.stdout = "1,别的实例,0,0,1,1,2\n10,qa-instance,0,0,1,12,13\n".encode("gbk")
            return result

        self.subprocess.side_effect = encoded_listing
        self.assertEqual(qa.guard()["instance"], "qa-instance")
        self.assertEqual(self.mutations(), [])

    def test_gbk_target_chinese_name_matches_exactly(self):
        self.config.update(ldconsole_encoding="gbk", instance_name="超分与游戏专用实例")
        self.write_config()
        qa = device_qa.DeviceQA(self.config_path)
        original = self.respond

        def encoded_listing(args, **kwargs):
            result = original(args, **kwargs)
            if tuple(args) == ("ld-test", "list2"):
                result.stdout = "1,别的实例,0,0,1,1,2\n10,超分与游戏专用实例,0,0,1,12,13\n".encode("gbk")
            return result

        self.subprocess.side_effect = encoded_listing
        self.assertEqual(qa.guard()["instance"], "超分与游戏专用实例")
        qa.instance = "超分与游戏专用实列"
        with self.assertRaisesRegex(RuntimeError, "one running"):
            qa.guard()
        self.assertEqual(self.mutations(), [])

    def test_wrong_listing_encoding_rejects_claim_before_write(self):
        self.config["ldconsole_encoding"] = "utf-8"
        self.write_config()
        qa = device_qa.DeviceQA(self.config_path)
        original = self.respond

        def encoded_listing(args, **kwargs):
            result = original(args, **kwargs)
            if tuple(args) == ("ld-test", "list2"):
                result.stdout = "1,别的实例,0,0,1,1,2\n10,qa-instance,0,0,1,12,13\n".encode("gbk")
            return result

        self.subprocess.side_effect = encoded_listing
        with self.assertRaises(UnicodeDecodeError):
            qa.claim("private", "fixture")
        self.assertEqual(self.mutations(), [])
        self.assertFalse(list(self.qa.base.glob("owned-*")))

    def test_baseline_file_cannot_be_claimed_even_with_receipt(self):
        self.state["inventory"]["private_listing"] = ["files/fixture"]
        self.save_baseline()
        device_qa.write_json(self.qa.base / "owned-private-fixture", dict(run_id=self.state["run_id"], path="files/fixture"))
        with self.assertRaisesRegex(RuntimeError, "baseline path"):
            self.qa.claim("private", "fixture")
        self.assertEqual(self.mutations(), [])

    def test_current_unowned_file_cannot_be_claimed(self):
        self.device_outputs[("adb-test", "-s", self.qa.serial, "shell", "run-as", self.qa.package,
                             "find", "files", "-mindepth", "1", "-maxdepth", "1")] = b"files/fixture\n"
        with self.assertRaisesRegex(RuntimeError, "Untracked device path"):
            self.qa.claim("private", "fixture")
        self.assertFalse((self.qa.base / "owned-private-fixture").exists())

    def test_own_receipt_allows_repeat_claim(self):
        self.assertEqual(self.qa.claim("private", "fixture"), "files/fixture")
        self.assertEqual(self.qa.claim("private", "fixture"), "files/fixture")
        self.assertEqual(device_qa.read_json(self.qa.base / "owned-private-fixture"),
                         dict(run_id=self.state["run_id"], path="files/fixture"))

    def test_old_run_prefix_cannot_reuse_backup(self):
        self.config["run_prefix"] = "other-round-"
        self.write_config()
        other = device_qa.DeviceQA(self.config_path)
        with self.assertRaisesRegex(RuntimeError, "different run"):
            other.restore()
        self.subprocess.assert_not_called()

    def test_copied_backup_rejected_at_different_evidence_path(self):
        self.config["evidence_dir"] = "different"
        self.write_config()
        other = device_qa.DeviceQA(self.config_path)
        other.base.mkdir()
        (other.base / "baseline.json").write_text(json.dumps(self.state))
        with self.assertRaisesRegex(RuntimeError, "different run"):
            other.claim("private", "fixture")
        self.subprocess.assert_not_called()

    def test_old_run_ownership_receipt_rejected(self):
        device_qa.write_json(self.qa.base / "owned-private-fixture", dict(run_id="b" * 32, path="files/fixture"))
        with self.assertRaisesRegex(RuntimeError, "ownership receipt"):
            self.qa.claim("private", "fixture")
        self.assertEqual(self.mutations(), [])

    def test_legacy_baseline_is_read_only(self):
        self.state.pop("scope")
        self.state.pop("run_id")
        self.save_baseline()
        self.assertEqual(self.qa.baseline(legacy=True), self.state)
        with self.assertRaisesRegex(RuntimeError, "different run"):
            self.qa.claim("private", "fixture")
        self.assertEqual(self.mutations(), [])

    def test_phase_marker_with_real_failure_is_rejected_and_recorded(self):
        self.instrumentation = b"AUDIO_LIFECYCLE\npreparing-stop failed\nINSTRUMENTATION_RESULT: error=assertion\nINSTRUMENTATION_CODE: 0\n"
        with self.assertRaisesRegex(RuntimeError, "did not match"):
            self.qa.phase("testrun-red", {}, "AUDIO_LIFECYCLE")
        result = device_qa.read_json(self.qa.base / "testrun-red" / "result.json")
        self.assertFalse(result["passed"])
        self.assertEqual((self.qa.base / "testrun-red" / "instrumentation.log").read_bytes(), self.instrumentation)

    def test_phase_success_and_explicit_expected_failure(self):
        result = self.qa.phase("testrun-green", {"mode": True}, "CASE")
        self.assertFalse(result["expected_failure"])
        self.instrumentation = b"CASE failed\nINSTRUMENTATION_CODE: 0\n"
        result = self.qa.phase("testrun-red", {}, "CASE", expected_failure=True)
        self.assertTrue(result["expected_failure"])

    def test_phase_crash_never_matches_expected_failure(self):
        self.instrumentation = b"CASE failed\nProcess crashed.\nINSTRUMENTATION_CODE: 0\n"
        with self.assertRaisesRegex(RuntimeError, "did not match"):
            self.qa.phase("testrun-crash", {}, "CASE", expected_failure=True)

    def test_instrumentation_result_parser(self):
        cases = (
            (b"CASE passed\nINSTRUMENTATION_CODE: -1\n", False, True),
            (b"CASE passed\nINSTRUMENTATION_RESULT: error=broken\nINSTRUMENTATION_CODE: -1\n", False, False),
            (b"CASE passed\nINSTRUMENTATION_CODE: 0\n", False, False),
            (b"CASE\npreparing-stop failed\nINSTRUMENTATION_CODE: -1\n", False, False),
            (b"CASE passed\n", False, False),
            (b"CASE failed\nINSTRUMENTATION_CODE: 0\n", True, True),
            (b"CASE passed\nINSTRUMENTATION_CODE: -1\n", True, False),
            (b"INSTRUMENTATION_FAILED: no runner\nCASE failed\nINSTRUMENTATION_CODE: 0\n", True, False),
        )
        for output, expected_failure, expected in cases:
            with self.subTest(output=output):
                self.assertEqual(device_qa.check_instrumentation(subprocess.CompletedProcess([], 0, output),
                                                                "CASE", expected_failure), expected)

    def test_cleanup_rejects_out_of_scope_receipt_before_any_mutation(self):
        device_qa.write_json(self.qa.base / "owned-private-fixture",
                             dict(run_id=self.state["run_id"], path="shared_prefs"))
        with self.assertRaisesRegex(RuntimeError, "ownership receipt"):
            self.qa.cleanup()
        self.assertEqual(self.mutations(), [])

    def test_cleanup_rejects_traversal_receipt_before_any_mutation(self):
        device_qa.write_json(self.qa.base / "owned-private-..", dict(run_id=self.state["run_id"], path="files/.."))
        with self.assertRaisesRegex(RuntimeError, "Unsafe path"):
            self.qa.cleanup()
        self.assertEqual(self.mutations(), [])

    def test_push_hash_is_verified(self):
        source = self.root / "input.bin"
        source.write_bytes(b"test input")
        remote = f"{self.qa.tmp}/{self.qa.prefix}{device_qa.file_sha(source)[:12]}-{source.name}"
        self.device_outputs[("adb-test", "-s", self.qa.serial, "shell", "sha256sum", remote)] = ("0" * 64 + "  input\n").encode()
        with self.assertRaisesRegex(RuntimeError, "Remote input hash differs"):
            self.qa.push(source)

    def test_cleanup_removes_only_claimed_path(self):
        self.qa.claim("private", "fixture")
        self.qa.cleanup()
        removed = [command for command in self.commands() if "rm" in command]
        self.assertEqual(removed, [("adb-test", "-s", self.qa.serial, "shell", "run-as", self.qa.package,
                                    "rm", "-rf", "files/fixture")])

    def test_installation_receipt_belongs_to_current_run(self):
        device_qa.write_json(self.qa.base / f"install-{self.qa.package}-{'c' * 32}.json",
                             dict(run_id="b" * 32, package=self.qa.package, sha256="d" * 64))
        with self.assertRaisesRegex(RuntimeError, "installation receipt"):
            self.qa.receipts(self.qa.package, self.state)

    def test_preference_backup_corruption_blocks_restore_before_device_write(self):
        (self.qa.base / "prefs").mkdir()
        (self.qa.base / "prefs" / "settings.xml").write_bytes(b"corrupted")
        self.state["prefs"] = {"settings.xml": device_qa.sha(b"original")}
        self.save_baseline()
        with self.assertRaisesRegex(RuntimeError, "preference backup"):
            self.qa.restore()
        self.subprocess.assert_not_called()

    def test_cache_restore_rejects_unowned_files(self):
        entry = "0" * 64 + "  cache/unowned.file\n"
        self.device_outputs[("adb-test", "-s", self.qa.serial, "shell",
                             f"run-as {self.qa.package} find cache code_cache -type f -exec sha256sum {{}} \\;")] = entry.encode()
        with self.assertRaisesRegex(RuntimeError, "Unowned cache files"):
            self.qa.restore()
        self.assertFalse(any("-xf" in command for command in self.commands()))

    def test_cache_archive_traversal_rejected(self):
        content = b"original"
        archive = self.qa.base / "cache.tar"
        with tarfile.open(archive, "w") as output:
            info = tarfile.TarInfo("cache/../../shared_prefs/settings.xml")
            info.size = len(content)
            output.addfile(info, io.BytesIO(content))
        self.state["archives"]["cache.tar"] = dict(sha256=device_qa.file_sha(archive))
        self.state["inventory"]["cache_hash"] = [device_qa.sha(content) + "  cache/item"]
        self.save_baseline()
        with self.assertRaisesRegex(RuntimeError, "unsafe entry"):
            self.qa.restore()
        self.assertFalse(any("-xf" in command or "push" in command for command in self.commands()))

    def test_install_sha_mismatch_blocks_device_write(self):
        apk = self.root / "test.apk"
        apk.write_bytes(b"APK input")
        with self.assertRaisesRegex(RuntimeError, "Local APK hash"):
            self.qa.install(apk, test=True, expected_sha="0" * 64)
        self.assertEqual(self.mutations(), [])

    def test_unregistered_test_apk_is_never_uninstalled(self):
        path = "/data/app/test/base.apk"
        self.device_outputs[("adb-test", "-s", self.qa.serial, "shell", f"pm path {self.qa.test_package} || true")] = ("package:" + path).encode()
        self.device_outputs[("adb-test", "-s", self.qa.serial, "shell", "sha256sum", path)] = ("0" * 64 + "  base.apk").encode()
        with self.assertRaisesRegex(RuntimeError, "outside this run"):
            self.qa.cleanup()
        self.assertEqual(self.mutations(), [])

    def test_backup_captures_scoped_verified_state(self):
        (self.qa.base / "baseline.json").unlink()
        self.qa.base.rmdir()
        original = self.respond
        archives = {}
        for name in ("private.tar", "cache.tar"):
            data = io.BytesIO()
            with tarfile.open(fileobj=data, mode="w") as archive:
                directory = tarfile.TarInfo("shared_prefs" if name == "private.tar" else "cache")
                directory.type = tarfile.DIRTYPE
                archive.addfile(directory)
            archives[name] = data.getvalue()
        apk = b"production APK fixture"
        remote = "/data/app/production/base.apk"

        def backup_response(args, **kwargs):
            result = original(args, **kwargs)
            command = tuple(map(str, args))
            if command[-1:] == (f"pm path {self.qa.package} || true",):
                result.stdout = ("package:" + remote).encode()
            elif command[-2:] == ("sha256sum", remote):
                result.stdout = (device_qa.sha(apk) + "  base.apk").encode()
            elif len(command) > 3 and command[3] == "pull":
                Path(command[-1]).write_bytes(apk)
            elif "tar" in command:
                result.stdout = archives["private.tar" if "shared_prefs" in command else "cache.tar"]
            elif command[-1:] == (f"find {self.qa.game} -maxdepth 1 -type f -exec sha256sum {{}} \\;",):
                result.stdout = ("0" * 64 + "  " + self.qa.game + "/synthetic.arc").encode()
            return result

        self.subprocess.side_effect = backup_response
        result = self.qa.backup()
        state = self.qa.baseline()
        self.assertEqual(state["scope"], self.qa.scope)
        self.assertEqual(result["run_id"], state["run_id"])
        self.assertEqual(state["apk"][0]["sha256"], device_qa.sha(apk))
        self.assertEqual(device_qa.file_sha(self.qa.base / "cache.tar"), state["archives"]["cache.tar"]["sha256"])

    def test_existing_round_directory_cannot_be_backed_up_again(self):
        with self.assertRaises(FileExistsError):
            self.qa.backup()
        self.assertEqual(self.mutations(), [])


if __name__ == "__main__":
    unittest.main()
