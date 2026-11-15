"""Guarded QA of a dedicated AdvHD Android instance. Import has no device side effects."""

import argparse
from datetime import datetime
import hashlib
import io
import json
import os
from pathlib import Path, PurePosixPath
import re
import shlex
import subprocess
import tarfile
from uuid import uuid4


SAFE_NAME = re.compile(r"[A-Za-z0-9_.-]+\Z")
PACKAGE = re.compile(r"[A-Za-z][A-Za-z0-9_]*(?:\.[A-Za-z][A-Za-z0-9_]*)+\Z")
DIGEST = re.compile(r"[0-9a-f]{64}\Z")
KINDS = ("private", "external", "tmp")


def require(condition, message):
    if not condition:
        raise RuntimeError(message)


def safe_name(name):
    return SAFE_NAME.fullmatch(name) and name not in (".", "..")


def sha(data):
    return hashlib.sha256(data).hexdigest()


def file_sha(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def write_new(path, data):
    with path.open("xb") as target:
        target.write(data)


def write_json(path, value):
    write_new(path, (json.dumps(value, ensure_ascii=False, indent=2) + "\n").encode())


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8"))


def check_instrumentation(result, marker, expected_failure):
    output = result.stdout.decode(errors="replace")
    codes = re.findall(r"^INSTRUMENTATION_CODE:\s*(-?\d+)\s*$", output, re.MULTILINE)
    transport_error = re.search(
        r"process crashed|INSTRUMENTATION_FAILED|INSTRUMENTATION_ABORTED|FATAL EXCEPTION"
        r"|^INSTRUMENTATION_STATUS:\s*(?:Error|shortMsg|longMsg)\s*[=:]"
        r"|^INSTRUMENTATION_STATUS_CODE:\s*-[1-9]", output, re.IGNORECASE | re.MULTILINE)
    test_error = re.search(
        r"\b(?:failed|failure)\b|^INSTRUMENTATION_RESULT:\s*(?:error|shortMsg|longMsg)\s*[=:]",
        output, re.IGNORECASE | re.MULTILINE)
    if result.returncode != 0 or transport_error or marker not in output:
        return False
    if expected_failure:
        return codes == ["0"] and test_error is not None
    return codes == ["-1"] and test_error is None


class DeviceQA:
    def __init__(self, config_path):
        config = read_json(config_path)
        self.adb_bin = config["adb"]
        self.ld_bin = config["ldconsole"]
        self.ld_encoding = config.get("ldconsole_encoding", "mbcs" if os.name == "nt" else "utf-8")
        self.index = str(config["instance_index"])
        self.instance = config["instance_name"]
        self.serial = config["adb_serial"]
        self.device_id = config["ro_serialno"]
        self.package = config["package"]
        self.test_package = self.package + ".test"
        self.runner = f"{self.test_package}/{self.package}.SaveRotationInstrumentation"
        self.base = (config_path.parent / config["evidence_dir"]).resolve()
        self.prefix = config["run_prefix"]
        require(self.index.isdecimal() and self.instance and "," not in self.instance, "Invalid LDPlayer instance")
        require(re.fullmatch(r"[A-Za-z0-9_.:-]+", self.serial) and safe_name(self.device_id), "Invalid device identities")
        require(PACKAGE.fullmatch(self.package), "Invalid Android package name")
        require(safe_name(self.prefix) and self.prefix.endswith("-"), "run_prefix must be a safe name ending in '-' ")
        self.external = f"/sdcard/Android/data/{self.package}/files"
        self.game = self.external + "/game"
        self.tmp = "/data/local/tmp"
        self.identity = dict(index=self.index, instance=self.instance, adb_serial=self.serial, ro_serialno=self.device_id)
        self.scope = dict(device=self.identity, package=self.package, run_prefix=self.prefix, evidence_dir=str(self.base))

    @staticmethod
    def run(*args):
        result = subprocess.run(args, stdout=subprocess.PIPE, stderr=subprocess.PIPE, check=False)
        require(result.returncode == 0, f"{args!r}: {result.stderr or result.stdout!r}")
        return result.stdout

    def adb(self, *args):
        return self.run(self.adb_bin, "-s", self.serial, *map(str, args))

    def guard(self):
        listing = self.run(self.ld_bin, "list2").decode(self.ld_encoding, errors="strict")
        rows = [line.split(",") for line in listing.splitlines()]
        matches = [row for row in rows if row[:1] == [self.index] or row[1:2] == [self.instance]]
        require(len(matches) == 1 and matches[0][:2] == [self.index, self.instance] and matches[0][4:5] == ["1"],
                f"Expected one running dedicated instance, found {matches!r}")
        ld_id = self.run(self.ld_bin, "adb", "--index", self.index, "--command", "shell getprop ro.serialno").strip()
        adb_id = self.adb("shell", "getprop", "ro.serialno").strip()
        require(ld_id == adb_id == self.device_id.encode(), f"Device identities disagree: {ld_id!r} / {adb_id!r}")
        return dict(self.identity, ld_row=matches[0])

    def lines(self, *args):
        return sorted(self.adb(*args).decode().splitlines())

    def prefs(self):
        names = self.lines("exec-out", "run-as", self.package, "ls", "-1A", "shared_prefs")
        require(all(safe_name(name) for name in names), f"Unexpected preference names: {names!r}")
        return {name: self.adb("exec-out", "run-as", self.package, "cat", f"shared_prefs/{name}") for name in names}

    def package_paths(self, package):
        entries = self.lines("shell", f"pm path {package} || true")
        require(all(re.fullmatch(r"package:/[A-Za-z0-9_./=+~-]+\.apk", entry) for entry in entries),
                f"Unexpected APK paths: {entries!r}")
        return [entry.removeprefix("package:") for entry in entries]

    def remote_sha(self, path):
        digest = self.adb("shell", "sha256sum", shlex.quote(path)).decode().split()[0]
        require(DIGEST.fullmatch(digest), f"Invalid remote SHA-256: {path}")
        return digest

    def top(self, path, private=False):
        prefix = ("run-as", self.package) if private else ()
        return self.lines("shell", *prefix, "find", path, "-mindepth", "1", "-maxdepth", "1")

    def cache_hashes(self):
        return self.lines("shell", f"run-as {self.package} find cache code_cache -type f -exec sha256sum {{}} \\;")

    def inventory(self):
        return {
            "game_listing": self.top(self.game),
            "resource_hash": self.lines("shell", f"find {self.game} -maxdepth 1 -type f -exec sha256sum {{}} \\;"),
            "resource_stat": self.lines("shell", f"find {self.game} -maxdepth 1 -type f -exec stat -c '%n|%s|%Y|%a|%u|%g' {{}} \\;"),
            "external_listing": self.top(self.external),
            "external_hash": self.lines("shell", f"find {self.external} -maxdepth 1 -type f -exec sha256sum {{}} \\;"),
            "external_stat": self.lines("shell", f"find {self.external} -maxdepth 1 -type f -exec stat -c '%n|%s|%Y|%a|%u|%g' {{}} \\;"),
            "private_listing": self.top("files", private=True),
            "private_hash": self.lines("shell", f"run-as {self.package} find files -type f -exec sha256sum {{}} \\;"),
            "cache_hash": self.cache_hashes(),
            "tmp_listing": self.top(self.tmp),
        }

    def backup(self):
        identity = self.guard()
        self.base.mkdir(parents=True, exist_ok=False)
        running_start = self.adb("shell", f"pidof {self.package} || true").decode().strip()
        initial_prefs = self.prefs()
        (self.base / "prefs").mkdir()
        for name, content in initial_prefs.items():
            write_new(self.base / "prefs" / name, content)
        archives = {}
        for name, dirs in (("private.tar", ("shared_prefs", "files")), ("cache.tar", ("cache", "code_cache"))):
            data = self.adb("exec-out", "run-as", self.package, "tar", "-cf", "-", *dirs)
            with tarfile.open(fileobj=io.BytesIO(data)) as archive:
                members = archive.getnames()
                if name == "private.tar":
                    tar_prefs = {member.name.removeprefix("shared_prefs/"): archive.extractfile(member).read()
                                 for member in archive if member.name.startswith("shared_prefs/") and member.isfile()}
            write_new(self.base / name, data)
            archives[name] = dict(sha256=sha(data), members=members)
        apk_paths = self.package_paths(self.package)
        require(apk_paths, "Production APK is missing")
        apk_entries = []
        (self.base / "apk").mkdir()
        for index, remote in enumerate(apk_paths):
            target = self.base / "apk" / f"{index}-{PurePosixPath(remote).name}"
            self.adb("pull", remote, target)
            digest = file_sha(target)
            require(digest == self.remote_sha(remote), f"APK changed while copying: {remote}")
            apk_entries.append(dict(path=remote, local=target.name, sha256=digest))
        snapshot = self.inventory()
        require(snapshot["resource_hash"], "Game resources could not be inventoried")
        test_paths = self.package_paths(self.test_package)
        test_apk_digests = [self.remote_sha(path) for path in test_paths]
        running_finish = self.adb("shell", f"pidof {self.package} || true").decode().strip()
        require(self.guard() == identity, "Dedicated device identity changed during backup")
        final_prefs = self.prefs()
        stable = initial_prefs == tar_prefs == final_prefs
        state = dict(scope=self.scope, run_id=uuid4().hex, identity=identity,
                     captured=datetime.now().astimezone().isoformat(), running_start=running_start,
                     running_finish=running_finish, prefs={name: sha(data) for name, data in initial_prefs.items()},
                     prefs_at_finish={name: sha(data) for name, data in final_prefs.items()}, prefs_stable=stable,
                     archives=archives, apk=apk_entries, test_apk_paths=test_paths,
                     test_apk_sha256=test_apk_digests, inventory=snapshot)
        write_json(self.base / "baseline.json", state)
        require(stable, "Preferences changed during live backup; captured baseline is not eligible for restoration")
        return dict(backup=str(self.base), identity=identity, run_id=state["run_id"], prefs_stable=stable)

    def baseline(self, *, legacy=False):
        state = read_json(self.base / "baseline.json")
        require(state.get("prefs_stable"), "Backup did not capture stable preferences")
        require(all(state["identity"].get(name) == value for name, value in self.identity.items()),
                "Backup belongs to a different device identity")
        if legacy:
            require("scope" not in state and "run_id" not in state, "Use normal check for a scoped backup")
            require(all(path.startswith(self.game + "/") for path in state["inventory"]["game_listing"]),
                    "Legacy backup belongs to a different package")
        else:
            require(state.get("scope") == self.scope and re.fullmatch(r"[0-9a-f]{32}", state.get("run_id", "")),
                    "Backup belongs to a different run or has no run scope")
        return state

    def owned_path(self, kind, name):
        require(kind in KINDS and safe_name(name), f"Unsafe path component: {kind}/{name!r}")
        if kind in ("external", "tmp"):
            require(name.startswith(self.prefix), f"Temporary device name lacks current prefix: {name}")
        roots = {"external": self.external, "tmp": self.tmp, "private": "files"}
        return f"{roots[kind]}/{name}"

    def ownership(self, kind, name, state):
        path = self.owned_path(kind, name)
        require(path not in state["inventory"][f"{kind}_listing"], f"Existing baseline path cannot be owned: {path}")
        marker = self.base / f"owned-{kind}-{name}"
        require(read_json(marker) == dict(run_id=state["run_id"], path=path), f"Invalid ownership receipt: {marker}")
        return path

    def claim(self, kind, name):
        state = self.baseline()
        self.guard()
        path = self.owned_path(kind, name)
        require(path not in state["inventory"][f"{kind}_listing"], f"Existing baseline path cannot be claimed: {path}")
        marker = self.base / f"owned-{kind}-{name}"
        if marker.exists():
            return self.ownership(kind, name, state)
        require(path not in self.top(path.rsplit("/", 1)[0], private=kind == "private"), f"Untracked device path exists: {path}")
        write_json(marker, dict(run_id=state["run_id"], path=path))
        return path

    def push(self, path):
        local = path.resolve(strict=True)
        digest = file_sha(local)
        remote = self.claim("tmp", f"{self.prefix}{digest[:12]}-{local.name}")
        self.guard()
        self.adb("push", local, remote)
        require(self.remote_sha(remote) == digest, f"Remote input hash differs: {remote}")
        return remote

    def receipts(self, package, state, *, legacy=False):
        receipts = []
        for path in sorted(self.base.glob(f"install-{package}-*.json")):
            if re.fullmatch(r"[0-9a-f]{32}", path.stem.removeprefix(f"install-{package}-")) is None:
                continue  # The target package's glob can also match similarly named packages.
            receipt = read_json(path)
            require(receipt.get("package") == package and DIGEST.fullmatch(receipt.get("sha256", ""))
                    and (legacy or receipt.get("run_id") == state["run_id"]), f"Invalid installation receipt: {path}")
            receipts.append(receipt["sha256"])
        return receipts

    def production_digests(self, state, *, legacy=False):
        original = []
        for item in state["apk"]:
            require(safe_name(item["local"]), "Unsafe original APK backup path")
            require(file_sha(self.base / "apk" / item["local"]) == item["sha256"], "Original APK backup SHA changed")
            original.append(item["sha256"])
        return [original, *([digest] for digest in self.receipts(self.package, state, legacy=legacy))]

    def install(self, path, *, test=False, expected_sha=None):
        state = self.baseline()
        target = self.test_package if test else self.package
        require(not test or not state["test_apk_paths"], "A test package existed before QA")
        local = path.resolve(strict=True)
        digest = file_sha(local)
        require(expected_sha is None or expected_sha.lower() == digest, f"Local APK hash differs: {local}")
        self.guard()
        current = [self.remote_sha(remote) for remote in self.package_paths(target)]
        allowed = [[], *([known] for known in self.receipts(target, state))] if test else self.production_digests(state)
        require(current in allowed, f"Will not replace a package outside this run: {target}")
        self.guard()
        installed = self.adb("install", "-r", *(("-t",) if test else ()), local)
        require(b"Success" in installed.splitlines(), f"Install failed: {installed!r}")
        paths = self.package_paths(target)
        require(len(paths) == 1 and self.remote_sha(paths[0]) == digest, f"Installed APK hash differs: {target}")
        write_json(self.base / f"install-{target}-{uuid4().hex}.json",
                   dict(run_id=state["run_id"], package=target, local=str(local), sha256=digest))
        return dict(package=target, sha256=digest)

    def phase(self, label, args, marker, *, expected_failure=False):
        require(safe_name(label) and label.startswith(self.prefix), f"Unsafe phase label: {label!r}")
        require(isinstance(args, dict) and all(safe_name(key) for key in args), "Invalid instrumentation argument names")
        require(all(isinstance(value, (str, int, bool)) and "\0" not in str(value) for value in args.values()),
                "Instrumentation values must be strings, integers or booleans")
        require(marker and not marker.isspace(), "An instrumentation marker is required")
        state = self.baseline()
        self.guard()
        phase_dir = self.base / label
        phase_dir.mkdir(exist_ok=False)
        self.adb("shell", "am", "force-stop", self.package)
        start = self.adb("shell", "date", "'+%m-%d %H:%M:%S'").decode().strip()
        arguments = [item for key, value in args.items()
                     for item in ("-e", key, shlex.quote(str(value).lower() if isinstance(value, bool) else str(value)))]
        self.guard()
        result = subprocess.run([self.adb_bin, "-s", self.serial, "shell", "am", "instrument", "-w", "-r", *arguments,
                                 self.runner], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, check=False)
        write_new(phase_dir / "instrumentation.log", result.stdout)
        write_new(phase_dir / "device.log", self.adb("logcat", "-d", "-T", start + ".000", "-v", "threadtime"))
        for name, data in self.prefs().items():
            write_new(phase_dir / name, data)
        remote_files = set(self.top(self.external))
        for receipt in self.base.glob(f"owned-external-{label}*"):
            name = receipt.name.removeprefix("owned-external-")
            remote = self.ownership("external", name, state)
            if remote in remote_files:
                write_new(phase_dir / name, self.adb("exec-out", "cat", remote))
        passed = check_instrumentation(result, marker, expected_failure)
        write_json(phase_dir / "result.json", dict(passed=passed, expected_failure=expected_failure,
                                                   adb_exit_code=result.returncode, marker=marker))
        require(passed, f"Phase result did not match expectations: {phase_dir / 'instrumentation.log'}")
        return dict(evidence=str(phase_dir), expected_failure=expected_failure)

    def restore(self):
        state = self.baseline()
        for name, digest in state["prefs"].items():
            require(safe_name(name) and file_sha(self.base / "prefs" / name) == digest,
                    f"Invalid preference backup: {name}")
        self.guard()
        self.adb("shell", "am", "force-stop", self.package)
        current = self.prefs()
        require(set(current) == set(state["prefs"]), "Preference files changed; restoration requires explicit ownership")
        for name, digest in state["prefs"].items():
            if sha(current[name]) == digest:
                continue
            remote = self.push(self.base / "prefs" / name)
            self.guard()
            self.adb("shell", "run-as", self.package, "cp", remote, f"shared_prefs/{name}")
        require({name: sha(data) for name, data in self.prefs().items()} == state["prefs"], "Preference restore verification failed")
        self.restore_cache(state)
        return dict(preferences_restored=True, cache_restored=True)

    @staticmethod
    def cache_entries(entries):
        paths = {}
        for entry in entries:
            digest, path = entry.split(None, 1)
            parts = path.split("/")
            require(DIGEST.fullmatch(digest) and parts[0] in ("cache", "code_cache") and len(parts) > 1
                    and all(safe_name(part) for part in parts) and path not in paths, f"Unsafe cache entry: {entry}")
            paths[path] = digest
        return paths

    def restore_cache(self, state):
        expected = state["inventory"]["cache_hash"]
        observed = self.cache_hashes()
        if observed == expected:
            return
        expected_paths = self.cache_entries(expected)
        observed_paths = self.cache_entries(observed)
        require(observed_paths.keys() <= expected_paths.keys(),
                f"Unowned cache files present: {observed_paths.keys() - expected_paths.keys()}")
        original = self.base / "cache.tar"
        require(file_sha(original) == state["archives"]["cache.tar"]["sha256"], "Local cache archive changed")
        with tarfile.open(original) as archive:
            members = archive.getmembers()
            require(all(m.name.split("/")[0] in ("cache", "code_cache")
                        and all(safe_name(part) for part in m.name.split("/"))
                        and (m.isdir() or m.isfile()) for m in members), "Cache archive has an unsafe entry")
            file_members = [m for m in members if m.isfile()]
            saved = {m.name: hashlib.file_digest(archive.extractfile(m), "sha256").hexdigest() for m in file_members}
            require(len(saved) == len(file_members) and saved == expected_paths, "Cache archive differs from baseline files")
        remote = self.push(original)
        self.guard()
        require(not self.lines("shell", "run-as", self.package, "find", "cache", "code_cache", "-type", "l"),
                "Cache contains symbolic links; refusing archive restoration")
        self.adb("shell", "run-as", self.package, "tar", "-xf", remote)
        require(self.cache_hashes() == expected, "Cache restore verification failed")

    def cleanup(self):
        state = self.baseline()
        self.guard()
        # Validate the whole deletion plan before rewriting preferences or removing any path.
        paths = [(kind, self.ownership(kind, marker.name.removeprefix(f"owned-{kind}-"), state))
                 for kind in KINDS for marker in sorted(self.base.glob(f"owned-{kind}-*"))]
        test_paths = self.package_paths(self.test_package)
        remove_test = not state["test_apk_paths"] and bool(test_paths)
        if remove_test:
            require(len(test_paths) == 1 and self.remote_sha(test_paths[0]) in self.receipts(self.test_package, state),
                    "Will not remove a test package outside this run")
        self.restore()
        # Restoration can itself claim temporary files for verified backups.
        paths = [(kind, self.ownership(kind, marker.name.removeprefix(f"owned-{kind}-"), state))
                 for kind in KINDS for marker in sorted(self.base.glob(f"owned-{kind}-*"))]
        for kind, path in paths:
            self.guard()
            if kind == "private":
                self.adb("shell", "run-as", self.package, "rm", "-rf", path)
            else:
                self.adb("shell", "rm", "-f", path)
        if remove_test:
            self.guard()
            require(self.package_paths(self.test_package) == test_paths and
                    self.remote_sha(test_paths[0]) in self.receipts(self.test_package, state), "Test APK changed before cleanup")
            require(b"Success" in self.adb("uninstall", self.test_package).splitlines(), "Test package uninstall failed")
        return self.check()

    def check(self, *, legacy=False):
        state = self.baseline(legacy=legacy)
        self.guard()
        after = self.inventory()
        differences = [key for key, value in after.items() if key != "tmp_listing" and value != state["inventory"][key]]
        original_tmp = set(state["inventory"]["tmp_listing"])
        lost_tmp = sorted(original_tmp - set(after["tmp_listing"]))
        round_tmp = [path for path in after["tmp_listing"] if path not in original_tmp
                     and PurePosixPath(path).name.startswith(self.prefix)]
        if lost_tmp or round_tmp:
            differences.append("tmp_listing")
        if {name: sha(data) for name, data in self.prefs().items()} != state["prefs"]:
            differences.append("prefs")
        test_paths = self.package_paths(self.test_package)
        if test_paths != state["test_apk_paths"] or (not legacy and test_paths and
                [self.remote_sha(path) for path in test_paths] != state["test_apk_sha256"]):
            differences.append("test_apk")
        actual_apk = [self.remote_sha(path) for path in self.package_paths(self.package)]
        if actual_apk not in self.production_digests(state, legacy=legacy):
            differences.append("production_apk")
        result = dict(differences=differences, missing_original_tmp=lost_tmp,
                      remaining_round_tmp=round_tmp, production_apk_sha256=actual_apk)
        write_json(self.base / f"check-{uuid4().hex}.json", result)
        require(not differences, f"Verification differences: {result}")
        return result


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--config", required=True, type=Path)
    commands = parser.add_subparsers(dest="command", required=True)
    for name in ("guard", "backup", "restore", "cleanup"):
        commands.add_parser(name)
    claim = commands.add_parser("claim")
    claim.add_argument("kind", choices=KINDS)
    claim.add_argument("name")
    push = commands.add_parser("push")
    push.add_argument("path", type=Path)
    install = commands.add_parser("install")
    install.add_argument("path", type=Path)
    install.add_argument("--test", action="store_true")
    install.add_argument("--sha256")
    phase = commands.add_parser("phase")
    phase.add_argument("label")
    phase.add_argument("--args-json", type=Path, required=True, help="JSON file containing the instrumentation argument object")
    phase.add_argument("--marker", required=True)
    phase.add_argument("--expected-failure", action="store_true", help="Require a diagnosed test cancellation (code 0)")
    check = commands.add_parser("check")
    check.add_argument("--legacy-read-only", action="store_true", help="Inspect an older unscoped backup without accepting it for writes")
    options = parser.parse_args(argv)
    tool = DeviceQA(options.config)
    if options.command == "claim":
        result = tool.claim(options.kind, options.name)
    elif options.command == "push":
        result = tool.push(options.path)
    elif options.command == "install":
        result = tool.install(options.path, test=options.test, expected_sha=options.sha256)
    elif options.command == "phase":
        result = tool.phase(options.label, read_json(options.args_json), options.marker, expected_failure=options.expected_failure)
    elif options.command == "check":
        result = tool.check(legacy=options.legacy_read_only)
    else:
        result = getattr(tool, options.command)()
    print(json.dumps(result, ensure_ascii=False))


if __name__ == "__main__":
    main()
