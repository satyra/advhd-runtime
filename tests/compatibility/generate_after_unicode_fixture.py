"""Generate hash-only Unicode oracles for five SHA-verified original AFTER scripts.

Requires licensed Rio1.arc and advhd-cli. This is not a general WS2
interpreter or a playback oracle. No dialogue or original resource bytes
are written to the resulting JSON. Without --script, retain Anna CLI behavior.
"""

import argparse
import hashlib
import json
from pathlib import Path
import re
import struct
import subprocess
import tempfile


ANNA_SHA256 = "04c395f97f3d7e57be4003fe69ace84998c755cda7bdd2f27db68b082b47f42c"


PROFILES = {
    "ANNA_1_12": (ANNA_SHA256, 467),
    "IYO_14": ("8a2038d5eaa17c6d5784e8aa01d5e7f6f81f2fa02da65c6be07454cf62dd6c5f", 480),
    "CLAIRE_13": ("7ee17eba318401e288cfaab0403f70f6202b695ea4c82a4be1ff144e7347d5a9", 379),
    "RIRI_16": ("f87c904eaa9c4047f5be1463ce418cb1d2ac1fd23e12232717f8e75db1818470", 408),
    "GRAND_1_15": ("c9efd9d40c6c4f2bed72d518079ae160b76f1c8a1bc7b66ff41a2fd522f2f4a8", 186),
}


def original_script(archive: Path, script_name: str) -> bytes:
    expected_sha, _ = PROFILES[script_name]
    data = archive.read_bytes()
    if len(data) < 8:
        raise ValueError("Truncated Rio1.arc header")
    count, index_size = struct.unpack_from("<II", data)
    index_end = 8 + index_size
    if index_end > len(data):
        raise ValueError("Rio1.arc index exceeds file")
    cursor = 8
    for _ in range(count):
        if cursor + 8 > index_end:
            raise ValueError("Truncated Rio1.arc entry header")
        size, offset = struct.unpack_from("<II", data, cursor)
        cursor += 8
        start = cursor
        while cursor + 2 <= index_end and data[cursor:cursor + 2] != b"\0\0":
            cursor += 2
        if cursor + 2 > index_end:
            raise ValueError("Rio1.arc entry name lacks UTF-16 terminator")
        name = data[start:cursor].decode("utf-16le")
        cursor += 2
        payload_start = index_end + offset
        if payload_start + size > len(data):
            raise ValueError("Rio1.arc entry payload exceeds file")
        if name.upper() == f"{script_name}.WS2":
            raw = data[payload_start:payload_start + size]
            if hashlib.sha256(raw).hexdigest() != expected_sha:
                raise ValueError(f"Unsupported original {script_name}.ws2 SHA256")
            return raw
    raise ValueError(f"Rio1.arc does not contain {script_name}.ws2")


def anna_script(archive: Path) -> bytes:
    return original_script(archive, "ANNA_1_12")


def rendered_text(source: str) -> str:
    # All five verified scripts use only these controls. Preserve line breaks,
    # remove input/page markers and size-span delimiters, never guess encoding.
    text = re.sub(r"%XS\d\d|%XE|%K|%P", "", source)
    text = text.replace("\\n", "\n")
    if "%" in text or "\\" in text:
        raise ValueError("Unsupported original AFTER text control")
    return text


def generate(archive: Path, cli: Path, script_name: str = "ANNA_1_12") -> list[dict]:
    raw = original_script(archive, script_name)
    with tempfile.TemporaryDirectory(prefix=f"advhd-{script_name.lower()}-unicode-") as directory:
        script = Path(directory) / f"{script_name}.ws2"
        script.write_bytes(raw)
        scan = subprocess.check_output(
            [str(cli), "inspect-ws2-19910-raw", str(script)], text=True, encoding="utf-8"
        )
    return fixture_rows(raw, scan, script_name)


def fixture_rows(raw: bytes, scan: str, script_name: str) -> list[dict]:
    """Decode verified fields, requiring a local speaker before every text page.

    Linear scanning does not evaluate branches. Every verified page has its own
    adjacent 0x15, so it never inherits a name across a call/branch or window.
    Android must still verify the actually executed ordered pages against this list.
    """
    body = bytes(((value >> 2) | (value << 6)) & 255 for value in raw[:-8])
    rows = []
    speaker = ""
    previous = None
    for line in scan.splitlines():
        match = re.fullmatch(
            r"pc=0x([A-Fa-f0-9]+) next=0x([A-Fa-f0-9]+) opcode=0x([A-Fa-f0-9]+) operands=\d+",
            line,
        )
        if not match:
            continue
        pc, resume, opcode = (int(value, 16) for value in match.groups())
        instruction = body[pc:resume]
        if opcode == 0x15:
            name = instruction[1:instruction.index(0, 1)].decode("cp932")
            name_end = instruction.index(0, 1)
            if instruction[name_end + 1:] != b"\0" or (name and not name.startswith("%LC")):
                raise ValueError(f"Unsupported {script_name} speaker at {pc:#x}")
            speaker = name.removeprefix("%LC")
            if "%" in speaker or "\\" in speaker:
                raise ValueError(f"Unsupported {script_name} speaker control at {pc:#x}")
        preceding = previous
        previous = (opcode, resume)
        if opcode != 0x14:
            continue
        if preceding != (0x15, pc):
            raise ValueError(f"{script_name} text at {pc:#x} lacks adjacent speaker; static name unreliable")
        text_start = instruction.index(0, 5) + 1
        if instruction[5:text_start] != b"char\0":
            raise ValueError(f"Unsupported {script_name} text voice slot at {pc:#x}")
        text_end = instruction.index(0, text_start)
        if instruction[text_end + 1:] != b"\0":
            raise ValueError(f"Unsupported {script_name} text flag at {pc:#x}")
        text = rendered_text(instruction[text_start:text_end].decode("cp932"))
        rows.append({
            "script": script_name,
            "opcode_pc": pc,
            "resume_pc": resume,
            "line_id": struct.unpack_from("<I", instruction, 1)[0],
            "flag": instruction[-1],
            "utf8_sha256": hashlib.sha256(text.encode("utf-8")).hexdigest(),
            "speaker": speaker,
        })
    _, count = PROFILES[script_name]
    if len(rows) != count or [row["line_id"] for row in rows] != list(range(count)):
        raise ValueError(f"Original {script_name} scan did not produce all {count} ordered pages")
    if struct.unpack("<II", raw[-8:]) != (count, 0):
        raise ValueError(f"Unsupported {script_name} footer")
    return rows


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("rio1", type=Path)
    parser.add_argument("advhd_cli", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--script", type=str.upper, choices=PROFILES, default="ANNA_1_12",
                        help="SHA-verified original script profile (default: ANNA_1_12)")
    args = parser.parse_args()
    rows = generate(args.rio1, args.advhd_cli, args.script)
    args.output.write_text(json.dumps(rows, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"Generated {len(rows)} hash-only {args.script} pages: {args.output}")


if __name__ == "__main__":
    main()
