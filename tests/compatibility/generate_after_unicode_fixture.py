"""Generate hash-only Unicode oracles from the verified original Anna AFTER.

Requires licensed Rio1.arc and advhd-cli. Only the original ANNA_1_12.ws2
SHA below is supported; this is not a general WS2 interpreter. No dialogue
or original resource bytes are written to the resulting JSON.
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


def anna_script(archive: Path) -> bytes:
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
        if name.upper() == "ANNA_1_12.WS2":
            raw = data[payload_start:payload_start + size]
            if hashlib.sha256(raw).hexdigest() != ANNA_SHA256:
                raise ValueError("Unsupported original ANNA_1_12.ws2 SHA256")
            return raw
    raise ValueError("Rio1.arc does not contain ANNA_1_12.ws2")


def rendered_text(source: str) -> str:
    # All 467 verified pages use only these controls. Preserve line breaks,
    # remove input/page markers and size-span delimiters, never guess encoding.
    text = re.sub(r"%XS\d\d|%XE|%K|%P", "", source)
    text = text.replace("\\n", "\n")
    if "%" in text or "\\" in text:
        raise ValueError("Unsupported original Anna text control")
    return text


def generate(archive: Path, cli: Path) -> list[dict]:
    raw = anna_script(archive)
    with tempfile.TemporaryDirectory(prefix="advhd-anna-unicode-") as directory:
        script = Path(directory) / "ANNA_1_12.ws2"
        script.write_bytes(raw)
        scan = subprocess.check_output(
            [str(cli), "inspect-ws2-19910-raw", str(script)], text=True
        )
    body = bytes(((value >> 2) | (value << 6)) & 255 for value in raw[:-8])
    rows = []
    speaker = ""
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
            if instruction[-1] != 0 or (name and not name.startswith("%LC")):
                raise ValueError(f"Unsupported original Anna speaker at {pc:#x}")
            speaker = name.removeprefix("%LC")
        if opcode != 0x14:
            continue
        text_start = instruction.index(0, 5) + 1
        text_end = instruction.index(0, text_start)
        if instruction[-1] != 0:
            raise ValueError(f"Unsupported original Anna text flag at {pc:#x}")
        text = rendered_text(instruction[text_start:text_end].decode("cp932"))
        rows.append({
            "script": "ANNA_1_12",
            "opcode_pc": pc,
            "resume_pc": resume,
            "line_id": struct.unpack_from("<I", instruction, 1)[0],
            "flag": instruction[-1],
            "utf8_sha256": hashlib.sha256(text.encode("utf-8")).hexdigest(),
            "speaker": speaker,
        })
    if len(rows) != 467 or [row["line_id"] for row in rows] != list(range(467)):
        raise ValueError("Original Anna scan did not produce all 467 ordered pages")
    return rows


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("rio1", type=Path)
    parser.add_argument("advhd_cli", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    rows = generate(args.rio1, args.advhd_cli)
    args.output.write_text(json.dumps(rows, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"Generated {len(rows)} hash-only Anna pages: {args.output}")


if __name__ == "__main__":
    main()
