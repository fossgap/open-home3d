#!/usr/bin/env python3
"""Compare reviewed suggestions, direct styles and a reference photo across levels."""
import argparse
import json
from pathlib import Path
import subprocess
import tempfile
import zipfile


def read(path):
    with zipfile.ZipFile(path) as archive:
        return json.loads(archive.read("project.json")), set(archive.namelist())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, nargs="?", default=Path("target/release/open-home3d"))
    args = parser.parse_args()
    photo = Path(__file__).resolve().parents[1] / "docs/images/willow.png"

    def run(*cmd):
        return subprocess.check_output([args.binary, *cmd], timeout=30, text=True)

    def rejected(*cmd):
        p = subprocess.run([args.binary, *cmd], capture_output=True, timeout=30)
        assert p.returncode and p.stderr and b"panicked" not in p.stderr, (p, cmd)

    with tempfile.TemporaryDirectory() as tmp:
        base = Path(tmp)
        src = base / "original.oh3d"
        run("example", src, "--townhouse")
        original = src.read_bytes()
        home, assets = read(src)
        level = home["levels"][1]
        chosen = level["rooms"][0]
        direct = base / "direct.oh3d"
        reviewed = base / "reviewed.oh3d"
        commands = base / "style.json"
        opts = ["style", src, "--style", "art-deco", "--level", "2", "--room", str(chosen["id"]), "--photo", photo]
        proposal = run(*opts)
        changes = json.loads(proposal)
        assert all(c["op"] == "finish" for c in changes)
        assert any(c.get("part") == {"room": chosen["id"]} for c in changes)
        commands.write_text(proposal)
        run("apply", src, commands, reviewed, "--level", "2")
        run(*opts, "--project", direct)
        edits, entries = read(direct)
        assert read(reviewed) == (edits, entries)
        assert entries == assets and edits != home
        assert edits["levels"][0] == home["levels"][0]
        assert edits["levels"][2] == home["levels"][2]
        changed = edits["levels"][1]
        assert changed["walls"] == level["walls"]
        assert changed["rooms"][1:] == level["rooms"][1:]
        assert all("finish" not in c for c in json.loads(run(*opts, "--colours-only")))
        assert "willow.png" not in json.dumps(edits)
        run("check", direct)
        rejected(*opts, "--project", direct)
        rejected("style", src, "--style", "other")
        rejected("style", src, "--room", "9999999")
        rejected("style", src, "--photo", commands)
        rejected("style", src, "--level", "0")
        assert src.read_bytes() == original
        print(len(changes), "room finishes match in both saved projects. Unchanged neighbouring rooms, levels and assets.")


if __name__ == "__main__":
    main()
