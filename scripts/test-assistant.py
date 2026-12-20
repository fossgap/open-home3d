#!/usr/bin/env python3
"""Exercise the real optional local model with a fresh project."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile


def install(binary, pack, root, env):
    env.pop("OH3D_MODEL", None)
    if (binary.parent.parent / "libexec/open-home3d/assistant").is_dir():
        env.pop("OH3D_LLM", None)
    home = root / "Data folder"
    dest = home / "open-home3d/assistant/model.gguf"
    env["XDG_DATA_HOME"] = str(home)

    def cli(*args, error=None):
        output = subprocess.run([binary, "local-ai", *args], env=env,
                                text=True, capture_output=True, timeout=120)
        if error:
            assert output.returncode != 0 and error in output.stderr, output
        else:
            assert output.returncode == 0, output
            return json.loads(output.stdout)

    initial = cli()
    assert initial["engine"] and initial["pack_bytes"] == pack.stat().st_size, initial
    assert not initial["available"] and not initial["model"]
    wrong = root / "Truncated model.gguf"
    wrong.write_bytes(b"GGUF")
    cli(wrong, error="Choose the original")
    assert not dest.exists()
    ready = cli(pack)
    assert ready["available"] and Path(ready["model"]) == dest, ready
    assert dest.stat().st_mode & 0o077 == 0 and not dest.samefile(pack)
    assert not dest.is_symlink() and list(dest.parent.iterdir()) == [dest]
    before = dest.stat()
    cli(pack, error="existing file was kept")
    assert dest.stat().st_ino == before.st_ino and dest.stat().st_mtime_ns == before.st_mtime_ns
    with dest.open("rb") as file:
        assert hashlib.file_digest(file, "sha256").hexdigest() == (
            "6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e")
    print("Private install, invalid file, SHA-256 and no replacement passed.", flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, nargs="?", default=Path("target/release/open-home3d"))
    parser.add_argument("--pack", type=Path, help="Install this verified GGUF in temporary storage before testing")
    args = parser.parse_args()
    args.binary = args.binary.resolve()
    env = os.environ.copy()
    with tempfile.TemporaryDirectory() as temp:
        if args.pack:
            install(args.binary, args.pack, Path(temp), env)
        path = Path(temp) / "Test home.oh3d"
        def run(*arguments):
            return subprocess.check_output([args.binary, *arguments], timeout=130, text=True, env=env)
        run("example", path)
        digest = hashlib.sha256(path.read_bytes()).digest()
        kitchen="Could you move the whole kitchen against the north wall and add an island?"
        edits=json.loads(run("interpret",path,kitchen))
        assert edits==json.loads(run("suggest",path,kitchen))
        assert [c["kind"] for c in edits if c["op"]=="place"]==["island"]
        assert {30,31,32,33}.issubset({c["id"] for c in edits if c["op"]=="move"})
        plant, = json.loads(run("interpret", path, "Je voudrais rendre la chambre plus verte avec une plante"))
        assert plant["op"] == "place" and plant["kind"] == "plant" and plant["at"][0] > 4900, plant
        paint, = json.loads(run("interpret", path, "Me gustaría un sofá azul"))
        assert paint["op"] == "paint" and paint["id"] == 23 and paint["color"][2] > paint["color"][0], paint
        style = json.loads(run("interpret", path, "I want a calm Scandinavian look in my bedroom"))
        assert any(c.get("id") == 20 for c in style) and all(c.get("id") != 23 for c in style)
        advice = run("consult", path, "Can you recommend a reading corner? Keep it to two sentences.")
        assert len(advice.strip()) > 32
        sofa = run("consult", path, "What room is the lounge sofa in? What does it cost and how wide is it? Answer in one sentence.")
        assert ("920" in sofa and "2200" in sofa.replace(",", "") and "living" in sofa.lower()
                and "1850" not in sofa and "$" not in sofa), sofa
        bedroom = run("consult", path,
                      "Quelle est la superficie de la chambre et combien y a-t-il de meubles dans cette pièce ? Réponds en une phrase.")
        assert "12.44" in bedroom.replace(",", ".") and "7" in bedroom, bedroom
        assert hashlib.sha256(path.read_bytes()).digest() == digest
        print("Kitchen with island, French, Spanish, English style, design advice, measurements, prices and unchanged project passed.")


if __name__ == "__main__":
    main()
