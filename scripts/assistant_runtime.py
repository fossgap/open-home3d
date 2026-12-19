#!/usr/bin/env python3
"""Build a relocatable pair of CPU runners from the pinned llama.cpp source.

The default build uses a local source archive. Only --download fetches it.
Model data is installed separately and never runs during packaging.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import subprocess as sp
import tarfile
import tempfile

VERSION = "1.2.0"
COMMIT = "7b923e60af99239b876f33c192b736623ab573cf"
DIGEST = "f9de435f3b356d0be32198a3db551c100dcf2f6a4c85afb9c0f69a986a422fc0"
URL = f"https://codeload.github.com/ggml-org/llama.cpp/tar.gz/{COMMIT}"
FILES = ("llama-completion", "llama-completion-avx2")
NOTICE = "THIRD-PARTY-NOTICES.txt"
MANIFEST = "runtime.json"
ROOT = Path(__file__).resolve().parents[1]
FLAGS = ["-DCMAKE_BUILD_TYPE=Release", "-DBUILD_SHARED_LIBS=OFF", "-DGGML_NATIVE=OFF",
         "-DGGML_OPENMP=OFF", "-DGGML_CCACHE=OFF", "-DLLAMA_OPENSSL=OFF",
         "-DLLAMA_BUILD_EXAMPLES=OFF", "-DLLAMA_BUILD_TESTS=OFF", "-DLLAMA_BUILD_APP=OFF",
         "-DLLAMA_BUILD_SERVER=OFF", "-DGGML_CPU_REPACK=ON", "-DLLAMA_BUILD_IS_DEV=OFF",
         f"-DLLAMA_BUILD_COMMIT={COMMIT}", "-DLLAMA_BUILD_NUMBER=0"]
FEATURES = ("SSE42", "AVX", "AVX2", "BMI2", "FMA", "F16C")


def digest(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest()


def upstream(work, source, online):
    if online:
        source = work / f"llama.cpp-{COMMIT}.tar.gz"
        if not source.exists():
            with tempfile.TemporaryDirectory(dir=work) as directory:
                dest = Path(directory) / "source.tar.gz"
                sp.run(["curl", "--fail", "--location", "--proto", "=https", "--retry", "2",
                        "--max-filesize", str(80 * 1024 * 1024), "--output", dest, URL], check=True)
                if digest(dest) != DIGEST:
                    raise ValueError("Unexpected llama.cpp source digest")
                os.link(dest, source)
    if not source or not source.is_file() or digest(source) != DIGEST:
        raise ValueError("Supply the pinned llama.cpp archive with --source, or use --download")
    root = work / f"llama.cpp-{COMMIT}"
    # A cached build may be resumed. Always restore the verified source before
    # compiling, without touching any paths outside our staging directory.
    with tarfile.open(source, "r:gz") as archive:
        archive.extractall(work, filter="data")
    return root


def notices(root):
    sections = [f"llama.cpp {VERSION} · https://github.com/ggml-org/llama.cpp/tree/{COMMIT}"]
    for path in ("LICENSE", "licenses/LICENSE-jsonhpp", "vendor/cpp-httplib/LICENSE",
                 "vendor/hash/rotate-bits/LICENSE.md", "vendor/hash/sha256/LICENSE",
                 "vendor/hash/xxhash/LICENSE", "vendor/wuffs/LICENSE"):
        sections.append(path + "\n\n" + (root / path).read_text(encoding="utf-8").strip())
    header = (root / "vendor/sheredom/subprocess.h").read_text(encoding="utf-8")
    sections.append("sheredom/subprocess.h\n" + header.split("*/", 2)[1].strip().removeprefix("/*").strip())
    return "\n\n".join(sections) + "\n"


def manifest(directory):
    return {"name": "llama.cpp", "version": VERSION, "commit": COMMIT, "source_sha256": DIGEST,
            "architecture": "x86_64", "files": {name: digest(directory / name) for name in (*FILES, NOTICE)}}


def verify(directory):
    if platform.machine() != "x86_64":
        raise ValueError("This runner pair requires x86-64 Linux")
    if json.loads((directory / MANIFEST).read_text()) != manifest(directory):
        raise ValueError("Unexpected assistant runtime version, files or checksums")
    for name in FILES:
        path = directory / name
        if not os.access(path, os.X_OK) or path.is_symlink():
            raise ValueError(f"Expected an executable file at {path}")
        dynamic = sp.check_output(["readelf", "-d", path], text=True, env={**os.environ, "LC_ALL": "C"})
        needed = set(re.findall(r"\(NEEDED\).*?\[(.*?)\]", dynamic))
        allowed = {"libc.so.6", "libm.so.6", "libstdc++.so.6", "libgcc_s.so.1",
                   "libpthread.so.0", "libdl.so.2", "ld-linux-x86-64.so.2"}
        if not needed or needed - allowed or "(RUNPATH)" in dynamic or "(RPATH)" in dynamic:
            raise ValueError(f"Check runtime dependencies in {path} ({sorted(needed)})")
    info = sp.check_output([directory / FILES[0], "--version"], text=True, stderr=sp.STDOUT, timeout=15)
    if VERSION not in info or COMMIT not in info:
        raise ValueError("The runner does not identify the pinned upstream commit")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    source = parser.add_mutually_exclusive_group(required=True)
    source.add_argument("--source", type=Path, help="Local archive from " + URL)
    source.add_argument("--download", action="store_true", help="Download and verify the source archive")
    parser.add_argument("--work", type=Path, default=ROOT / "target/assistant")
    parser.add_argument("-j", "--jobs", type=int, default=2)
    args = parser.parse_args()
    if platform.system() != "Linux" or platform.machine() != "x86_64" or args.jobs < 1:
        parser.error("Use an x86-64 Linux host and at least one compile job")
    work = args.work.resolve()
    work.mkdir(parents=True, exist_ok=True)
    root = upstream(work, args.source, args.download)
    build = work / "build"
    out = work / "runtime"
    out.mkdir(exist_ok=True)
    # Share the model and parsing libraries. Only the CPU kernels differ.
    for name, mode in [(FILES[1], "ON"), (FILES[0], "OFF")]:
        variants = [f"-DGGML_{key}={mode}" for key in FEATURES]
        sp.run(["cmake", "-S", root, "-G", "Ninja", "-B", build, *FLAGS, *variants], check=True)
        sp.run(["cmake", "--build", build, "-j", str(args.jobs), "--target", "llama-completion"], check=True)
        sp.run(["strip", "--strip-unneeded", "-o", out / name, build / "bin/llama-completion"], check=True)
        (out / name).chmod(0o755)
    (out / NOTICE).write_text(notices(root), encoding="utf-8")
    (out / MANIFEST).write_text(json.dumps(manifest(out), indent=2) + "\n")
    verify(out)
    print(f"Verified optional assistant runtime at {out}")


if __name__ == "__main__":
    main()
