#!/usr/bin/env python3
"""Install an optional, pinned Qwen model. No application or system files change."""
from pathlib import Path
import argparse
import hashlib
import json
import os
import shutil
import subprocess
import tempfile

REV = "91cad51170dc346986eccefdc2dd33a9da36ead9"
BASE = f"https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF/resolve/{REV}"
MODEL = "qwen2.5-1.5b-instruct-q4_k_m.gguf"
HASH = "6a1a2eb6d15622bf3c96857206351ba97e1af16c30d7a74ee38970e434e9407e"
SIZE = 1117320736


def verify(file):
    if file.is_symlink() or file.stat().st_size != SIZE:
        raise SystemExit("Unexpected model file or size.")
    with file.open('rb') as f:
        digest = hashlib.file_digest(f, 'sha256').hexdigest()
    if digest != HASH:
        raise SystemExit("The model failed SHA-256 verification. Check the source.")


def obtain(path, source):
    if source:
        if source.is_symlink() or source.stat().st_size != SIZE or not source.is_file():
            raise SystemExit("Unexpected model file or size.")
        shutil.copyfile(source, path)
    else:
        print("Downloading Qwen2.5 1.5B Instruct Q4_K_M under Apache 2.0 (1.12 GB).")
        subprocess.run(["curl", "--fail", "--show-error", "--location", "--proto", "=https",
                        "--max-filesize", str(SIZE), "--retry", "2",
                        "--output", path, BASE + "/" + MODEL], check=True)
    verify(path)


def export(destination, source):
    """Prepare a data-only pack. A complete directory is published in one rename."""
    destination = destination.absolute()
    if destination.exists() or destination.is_symlink():
        raise SystemExit("Choose a new directory for the offline pack.")
    license_file = Path(__file__).resolve().parents[1] / "packaging/linux/LICENSE-Qwen.txt"
    license_hash = hashlib.sha256(license_file.read_bytes()).hexdigest()
    if license_hash != "832dd9e00a68dd83b3c3fb9f5588dad7dcf337a0db50f7d9483f310cd292e92e":
        raise SystemExit("Missing or altered Qwen license.")
    destination.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=destination.parent) as tmp:
        folder = Path(tmp) / "pack"
        folder.mkdir()
        obtain(folder / MODEL, source)
        shutil.copyfile(license_file, folder / "LICENSE")
        guide = f"""# Qwen2.5 1.5B Instruct for Open Home 3D

In Open Home 3D, open **Assistant → Local language model → Install from GGUF…**
and select `{MODEL}`. Allow 1.12 GB of free storage for the local copy.
The editor checks the data before installation. It never replaces an existing model.
Use **Interpret** to preview a design request or **Get advice** to ask a question.

This directory contains unmodified model data. The Linux packages provide the CPU runner.
For detailed instructions see the Local language model section in `docs/automation.md`.

[Original Qwen model](https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF/tree/{REV})
under [Apache License 2.0](LICENSE). Copyright 2024 Alibaba Cloud.
"""
        (folder / "README.md").write_text(guide, encoding="utf-8")
        guide_hash = hashlib.sha256(guide.encode()).hexdigest()
        (folder / "SHA256SUMS").write_text(
            f"{HASH}  {MODEL}\n{license_hash}  LICENSE\n{guide_hash}  README.md\n")
        folder.rename(destination)
    print(f"Verified offline language pack at {destination}.")


def find_runner(binary, data_home, base):
    if binary:
        info = subprocess.check_output([binary.resolve(), "local-ai"], text=True,
                                       env={**os.environ, "XDG_DATA_HOME": str(data_home)}, timeout=15)
        if json.loads(info)["engine"]:
            return
    else:
        engine = os.environ.get("OH3D_LLM") or shutil.which("llama-completion") or base / "llama-completion"
        if Path(engine).is_absolute() and Path(engine).is_file() and os.access(engine, os.X_OK):
            return
    raise SystemExit("Pass --binary /path/to/open-home3d with the bundled runner or install llama-completion.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, help="Reuse an already downloaded GGUF")
    parser.add_argument("--data-home", type=Path, default=Path(
        os.environ.get("XDG_DATA_HOME") or Path.home() / ".local/share"))
    group = parser.add_mutually_exclusive_group()
    group.add_argument("--export", type=Path, help="Prepare a portable GGUF folder with attribution and checksums")
    group.add_argument("--binary", type=Path, help="Locate the runner using this Open Home 3D installation")
    args = parser.parse_args()
    if args.export:
        export(args.export, args.source)
        return
    if "OH3D_MODEL" in os.environ:
        parser.error("OH3D_MODEL is set. Unset it to install the default model.")
    base = args.data_home.resolve() / "open-home3d/assistant"
    find_runner(args.binary, args.data_home.resolve(), base)
    base.mkdir(mode=0o700, parents=True, exist_ok=True)
    file = base / "model.gguf"
    if file.exists():
        verify(file)
    else:
        with tempfile.TemporaryDirectory(dir=base) as tmp:
            candidate = Path(tmp) / MODEL
            obtain(candidate, args.source)
            candidate.chmod(0o600)
            os.link(candidate, file)
    print(f"Verified {file}. Open Assistant to use Interpret or Get advice.")


if __name__ == "__main__":
    main()
