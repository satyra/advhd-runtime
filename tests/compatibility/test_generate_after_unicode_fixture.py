"""Synthetic input-boundary tests; no original game data required."""

from pathlib import Path
import struct
import tempfile
import unittest

from generate_after_unicode_fixture import anna_script, rendered_text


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
        name = "ANNA_1_12.WS2".encode("utf-16le") + b"\0\0"
        index = struct.pack("<II", 3, 0) + name
        with tempfile.TemporaryDirectory() as directory:
            archive = Path(directory) / "synthetic.arc"
            archive.write_bytes(struct.pack("<II", 1, len(index)) + index + b"bad")
            with self.assertRaisesRegex(ValueError, "SHA256"):
                anna_script(archive)

    def test_control_contract_preserves_breaks_and_rejects_unknowns(self):
        self.assertEqual(rendered_text("%XS12A%XE\\nB%K%P"), "A\nB")
        for text in ("A%UNKNOWN", "A\\unknown"):
            with self.assertRaisesRegex(ValueError, "control"):
                rendered_text(text)


if __name__ == "__main__":
    unittest.main()
