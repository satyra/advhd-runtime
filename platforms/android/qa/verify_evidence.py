#!/usr/bin/env python3
"""Verify a local evidence manifest against its artifacts without modifying them.

Expected hashes and values come from the manifest. Reference descriptions are
provenance notes, not proof of an independent oracle. Verification is exact and
does not repair artifacts or apply pixel/numeric tolerances.
"""

import argparse
import hashlib
import json
import re
import sys
from decimal import Decimal
from pathlib import Path


def _unique_keys(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError(f"duplicate JSON key {key!r}")
        result[key] = value
    return result


def _reject_constant(value):
    raise ValueError(f"invalid JSON constant {value!r}")


def _parse_json(text, label):
    try:
        return json.loads(text, object_pairs_hook=_unique_keys, parse_float=Decimal, parse_constant=_reject_constant)
    except ValueError as error:
        raise ValueError(f"{label}: {error}") from error


def _check_keys(item, label, required, optional=()):
    if not isinstance(item, dict):
        raise ValueError(f"{label} must be a JSON object")
    missing = set(required) - item.keys()
    unknown = item.keys() - set(required) - set(optional)
    if missing or unknown:
        raise ValueError(f"{label}: missing fields {sorted(missing)!r}, unknown fields {sorted(unknown)!r}")
    if "reference" in item and (not isinstance(item["reference"], str) or not item["reference"].strip()):
        raise ValueError(f"{label}: reference must be a nonempty string")


def _resolve_artifact(root, name):
    if not isinstance(name, str) or "\\" in name or ":" in name or any(
        part in {"", ".", ".."} for part in name.split("/")
    ):
        raise ValueError(f"invalid relative artifact path: {name!r}")
    try:
        resolved = (root / name).resolve(strict=True)
    except (OSError, RuntimeError) as error:
        raise ValueError(f"cannot resolve artifact {name!r}: {error}") from error
    if not resolved.is_relative_to(root):
        raise ValueError(f"artifact escapes evidence root: {name!r}")
    if not resolved.is_file():
        raise ValueError(f"artifact is not a file: {name!r}")
    return resolved


def _read_artifact(path, needs_content):
    with path.open("rb") as source:
        if needs_content:
            content = source.read()
            return hashlib.sha256(content).hexdigest(), len(content), content
        digest = hashlib.sha256()
        size = 0
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(chunk)
            size += len(chunk)
        return digest.hexdigest(), size, None


def _check_markers(text, markers, label):
    _check_keys(markers, label, (), ("contains", "excludes"))
    for field in ("contains", "excludes"):
        tokens = markers.get(field, [])
        if not isinstance(tokens, list) or any(not isinstance(token, str) or not token for token in tokens):
            raise ValueError(f"{label}: {field} must be an array of nonempty strings")
        for token in tokens:
            if field == "contains" and token not in text:
                raise ValueError(f"{label}: missing required marker {token!r}")
            if field == "excludes" and token in text:
                raise ValueError(f"{label}: found prohibited token {token!r}")


def _json_at(document, path, label):
    if not isinstance(path, list):
        raise ValueError(f"{label}: JSON path must be an array")
    for part in path:
        if isinstance(part, str) and isinstance(document, dict) and part in document:
            document = document[part]
        elif type(part) is int and isinstance(document, list) and 0 <= part < len(document):
            document = document[part]
        else:
            raise ValueError(f"{label}: missing JSON path {path!r} at {part!r}")
    return document


def _exact_json_equal(actual, expected):
    if type(actual) is not type(expected):
        return False
    if isinstance(actual, dict):
        return actual.keys() == expected.keys() and all(
            _exact_json_equal(value, expected[key]) for key, value in actual.items()
        )
    if isinstance(actual, list):
        return len(actual) == len(expected) and all(_exact_json_equal(a, b) for a, b in zip(actual, expected))
    return actual == expected


def _check_json(text, checks, label):
    if not isinstance(checks, list) or not checks:
        raise ValueError(f"{label}: json must be a nonempty array of assertions")
    document = _parse_json(text, label)
    for check in checks:
        _check_keys(check, f"{label} JSON assertion", ("path", "equals"))
        actual = _json_at(document, check["path"], label)
        expected = check["equals"]
        if not _exact_json_equal(actual, expected):
            raise ValueError(f"{label}: JSON path {check['path']!r} expected {expected!r}, got {actual!r}")


def _verify_artifact(root, artifact, index):
    _check_keys(artifact, f"artifact {index}", ("path", "sha256"), ("size", "text", "json", "reference"))
    name = artifact["path"]
    path = _resolve_artifact(root, name)
    expected = artifact["sha256"]
    if not isinstance(expected, str) or not re.fullmatch(r"[0-9a-f]{64}", expected):
        raise ValueError(f"{name}: sha256 must be 64 lowercase hexadecimal characters")
    if "size" in artifact and (type(artifact["size"]) is not int or artifact["size"] < 0):
        raise ValueError(f"{name}: size must be a nonnegative integer")

    digest, size, content = _read_artifact(path, "text" in artifact or "json" in artifact)
    if digest != expected:
        raise ValueError(f"{name}: SHA-256 expected {expected}, got {digest}")
    if "size" in artifact and size != artifact["size"]:
        raise ValueError(f"{name}: size expected {artifact['size']}, got {size}")
    if content is not None:
        text = content.decode("utf-8-sig")
        if "text" in artifact:
            _check_markers(text, artifact["text"], name)
        if "json" in artifact:
            _check_json(text, artifact["json"], name)


def verify_evidence(root: Path, manifest: Path) -> int:
    root = root.resolve(strict=True)
    if not root.is_dir():
        raise ValueError(f"evidence root is not a directory: {root}")
    document = _parse_json(manifest.read_text(encoding="utf-8-sig"), str(manifest))
    _check_keys(document, "manifest", ("version", "artifacts"), ("reference",))
    if type(document["version"]) is not int or document["version"] != 1:
        raise ValueError("manifest version must be 1")
    artifacts = document["artifacts"]
    if not isinstance(artifacts, list) or not artifacts:
        raise ValueError("manifest artifacts must be a nonempty array")
    for index, artifact in enumerate(artifacts, start=1):
        _verify_artifact(root, artifact, index)
    return len(artifacts)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", required=True, type=Path, help="directory containing the evidence artifacts")
    parser.add_argument("--manifest", required=True, type=Path, help="JSON manifest with expected digests and assertions")
    args = parser.parse_args(argv)
    try:
        count = verify_evidence(args.root, args.manifest)
    except (OSError, ValueError) as error:
        print(f"Evidence verification failed: {error}", file=sys.stderr)
        return 1
    print(f"Verified {count} evidence artifact(s).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
