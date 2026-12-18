#!/usr/bin/env python3
"""Install an optional, pinned Qwen model. No application or system files change."""
from pathlib import Path
import argparse
import hashlib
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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, help="Reuse an already downloaded GGUF")
    parser.add_argument("--data-home", type=Path, default=Path(
        os.environ.get("XDG_DATA_HOME") or Path.home() / ".local/share"))
    args = parser.parse_args()
    base = args.data_home.resolve() / "open-home3d/assistant"
    base.mkdir(mode=0o700, parents=True, exist_ok=True)
    file = base / "model.gguf"
    engine = os.environ.get("OH3D_LLM") or shutil.which("llama-completion") or base / "llama-completion"
    if not os.access(engine, os.X_OK):
        raise SystemExit("Install llama-completion or set OH3D_LLM to a trusted absolute path.")
    if file.exists():
        verify(file)
    else:
        with tempfile.TemporaryDirectory(dir=base) as tmp:
            candidate = Path(tmp) / MODEL
            if args.source:
                verify(args.source)
                shutil.copyfile(args.source, candidate)
            else:
                print("Downloading Qwen2.5 1.5B Instruct Q4_K_M under Apache 2.0 (1.12 GB).")
                subprocess.run(["curl", "--fail", "--show-error", "--location", "--proto", "=https",
                                "--max-filesize", str(SIZE), "--retry", "2",
                                "--output", candidate, BASE + "/" + MODEL], check=True)
            verify(candidate)
            candidate.chmod(0o600)
            os.link(candidate, file)
    print(f"Verified {file}. Open Assistant to use Interpret or Get advice.")


if __name__ == "__main__":
    main()
