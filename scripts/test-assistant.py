#!/usr/bin/env python3
"""Exercise the real optional local model with a fresh project."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, nargs="?", default=Path("target/release/open-home3d"))
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as temp:
        path = Path(temp) / "Test home.oh3d"
        def run(*arguments):
            return subprocess.check_output([args.binary, *arguments], timeout=130, text=True)
        run("example", path)
        digest = hashlib.sha256(path.read_bytes()).digest()
        plant, = json.loads(run("interpret", path, "Je voudrais rendre la chambre plus verte avec une plante"))
        assert plant["op"] == "place" and plant["kind"] == "plant" and plant["at"][0] > 4900, plant
        paint, = json.loads(run("interpret", path, "Me gustaría un sofá azul"))
        assert paint["op"] == "paint" and paint["id"] == 23 and paint["color"][2] > paint["color"][0], paint
        style = json.loads(run("interpret", path, "I want a calm Scandinavian look in my bedroom"))
        assert any(c.get("id") == 20 for c in style) and all(c.get("id") != 23 for c in style)
        advice = run("consult", path, "Can you recommend a reading corner? Keep it to two sentences.")
        assert len(advice.strip()) > 32
        assert hashlib.sha256(path.read_bytes()).digest() == digest
        print("French, Spanish, English style, advice and unchanged project passed.")


if __name__ == "__main__":
    main()
