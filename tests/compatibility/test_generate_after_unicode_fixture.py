"""Synthetic input-boundary tests; no original game data required."""

from pathlib import Path
import hashlib
import struct
import tempfile
import unittest
from unittest.mock import patch

from generate_after_unicode_fixture import (
    PROFILES, anna_script, fixture_rows, original_script, rendered_text,
)


class UnicodeFixtureTests(unittest.TestCase):
    def test_malformed_archives_fail_without_unbounded_name_scan(self):
        cases = [
            (b"ARC", "header"),
            (struct.pack("<II", 1, 100), "index exceeds"),
            (struct.pack("<II", 1, 0), "entry header"),
            (struct.pack("<IIII", 1, 10, 0, 0) + b"A\0", "terminator"),
            (struct.pack("<IIII", 1, 10, 1, 0) + b"\0\0", "payload exceeds"),
        ]
        with tempfile.TemporaryDirectory() as directory:
            archive = Path(directory) / "synthetic.arc"
            for data, error in cases:
                with self.subTest(error=error):
                    archive.write_bytes(data)
                    with self.assertRaisesRegex(ValueError, error):
                        anna_script(archive)

    def test_unverified_script_bytes_are_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            archive = Path(directory) / "synthetic.arc"
            for script in PROFILES:
                with self.subTest(script=script):
                    name = f"{script}.WS2".encode("utf-16le") + b"\0\0"
                    index = struct.pack("<II", 3, 0) + name
                    archive.write_bytes(struct.pack("<II", 1, len(index)) + index + b"bad")
                    with self.assertRaisesRegex(ValueError, "SHA256"):
                        original_script(archive, script)

    def test_control_contract_preserves_breaks_and_rejects_unknowns(self):
        self.assertEqual(rendered_text("%XS12A%XE\\nB%K%P"), "A\nB")
        for text in ("A%UNKNOWN", "A\\unknown"):
            with self.assertRaisesRegex(ValueError, "control"):
                rendered_text(text)

    @staticmethod
    def synthetic_script(instructions, footer=(1, 0)):
        body = b"".join(instructions)
        raw = bytes(((value << 2) | (value >> 6)) & 255 for value in body)
        scan = []
        pc = 0
        for instruction in instructions:
            resume = pc + len(instruction)
            scan.append(f"pc=0x{pc:X} next=0x{resume:X} opcode=0x{instruction[0]:02X} operands={len(instruction)-1}")
            pc = resume
        return raw + struct.pack("<II", *footer), "\n".join(scan)

    def test_profile_rows_preserve_unicode_fields_and_hash(self):
        name = "\u4f9d\u591c"
        source = "\u3042\\n\u3044%K%P"
        instructions = [b"\x15%LC" + name.encode("cp932") + b"\0\0",
                        b"\x14" + struct.pack("<I", 0) + b"char\0" + source.encode("cp932") + b"\0\0"]
        raw, scan = self.synthetic_script(instructions)
        for script, (sha, _) in PROFILES.items():
            with self.subTest(script=script), patch.dict(PROFILES, {script: (sha, 1)}):
                rows = fixture_rows(raw, scan, script)
                self.assertEqual(rows, [{
                    "script": script, "opcode_pc": len(instructions[0]),
                    "resume_pc": sum(map(len, instructions)), "line_id": 0, "flag": 0,
                    "utf8_sha256": hashlib.sha256("\u3042\n\u3044".encode("utf-8")).hexdigest(),
                    "speaker": name,
                }])

    def test_static_name_and_all_text_fields_are_checked(self):
        speaker = b"\x15%LCAlice\0\0"
        text = b"\x14\0\0\0\0char\0A%K%P\0\0"
        cases = [
            ([text], "adjacent speaker"),
            ([speaker, b"\x16\0\0", text], "adjacent speaker"),
            ([speaker[:-1] + b"\x01", text], "speaker"),
            ([b"\x15%LCA%KB\0\0", text], "speaker control"),
            ([speaker, text.replace(b"char", b"other")], "voice slot"),
            ([speaker, text[:-1] + b"\x01"], "text flag"),
            ([speaker, text[:1] + struct.pack("<I", 1) + text[5:]], "ordered pages"),
        ]
        with patch.dict(PROFILES, {"IYO_14": ("synthetic", 1)}):
            for instructions, error in cases:
                with self.subTest(error=error):
                    with self.assertRaisesRegex(ValueError, error):
                        fixture_rows(*self.synthetic_script(instructions), "IYO_14")
            with self.assertRaisesRegex(ValueError, "footer"):
                fixture_rows(*self.synthetic_script([speaker, text], footer=(1, 1)), "IYO_14")


if __name__ == "__main__":
    unittest.main()
