#!/usr/bin/env python3
"""Stage Debian 12 amd64 libraries for the final link without modifying the host."""
import argparse
import hashlib
import lzma
import os
from pathlib import Path
import re
import subprocess as sp
import tempfile

BASE = "https://deb.debian.org/debian/"
INDEX = "main/binary-amd64/Packages.xz"
KEYRING = "/usr/share/keyrings/debian-archive-keyring.gpg"


def digest(file):
    return hashlib.sha256(file.read_bytes()).hexdigest()


def get(remote, file, offline, expected=None):
    if not offline and (not file.exists() or expected is None or digest(file) != expected):
        with tempfile.NamedTemporaryFile(dir=file.parent, prefix=".download-") as stream:
            sp.run(["curl", "-fsSL", "--proto", "=https", "--max-time", "120",
                    "--retry", "2", BASE + remote], stdout=stream, check=True)
            data = Path(stream.name).read_bytes()
            if expected and hashlib.sha256(data).hexdigest() != expected:
                raise ValueError(f"{file.name} download checksum mismatch")
            file.write_bytes(data)
    if expected and digest(file) != expected:
        raise ValueError(f"{file.name} checksum mismatch")


def packages(index):
    with lzma.open(index, "rt") as source:
        package = {}
        for line in source:
            if not line.strip():
                yield package
                package = {}
            elif not line.startswith(" ") and ": " in line:
                key, value = line.rstrip().split(": ", 1)
                package[key] = value


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--offline", action="store_true", help="Recheck the downloaded inputs only")
    parser.add_argument("--dir", type=Path, default=Path("target/bookworm"))
    parser.add_argument("--keyring", type=Path, default=Path(KEYRING),
                        help="Debian archive keyring used to verify InRelease")
    args = parser.parse_args()
    base = args.dir.resolve()
    base.mkdir(parents=True, exist_ok=True)
    release = base / "InRelease"
    get("dists/bookworm/InRelease", release, args.offline)
    sp.run(["gpgv", "--keyring", args.keyring.resolve(strict=True), release], check=True)
    match = re.search(r"^ ([0-9a-f]{64})\s+\d+ " + re.escape(INDEX) + "$",
                      release.read_text(), re.MULTILINE)
    if not match:
        raise RuntimeError("Missing authenticated amd64 package index")
    index = base / "Packages.xz"
    get("dists/bookworm/" + INDEX, index, args.offline, match.group(1))
    # The private EGL platform also needs the matching C and Linux headers.
    wanted = {"libc6", "libc6-dev", "linux-libc-dev", "libgcc-s1", "libwayland-client0", "libffi8"}
    root = base / "root"
    for package in packages(index):
        name = package.get("Package")
        if name not in wanted or package.get("Architecture") not in ("amd64", "all"):
            continue
        file = base / f"{name}.deb"
        get(package["Filename"], file, args.offline, package["SHA256"])
        print(name, package["Version"], package["SHA256"], flush=True)
        sp.run(["dpkg-deb", "--extract", file, root], check=True)
        wanted.remove(name)
        if not wanted:
            break
    if wanted:
        raise RuntimeError(f"Missing packages {wanted}")
    links = base / "links"
    links.mkdir(exist_ok=True)
    for soname in ["libc.so.6", "libm.so.6", "libgcc_s.so.1", "libwayland-client.so.0",
                   "libffi.so.8", "libdl.so.2", "libpthread.so.0", "librt.so.1", "libutil.so.1"]:
        source, = root.rglob(soname)
        file = links / (soname.split(".so.")[0] + ".so")
        if not file.exists():
            file.symlink_to(os.path.relpath(source, file.parent))
        if file.resolve() != source.resolve():
            raise ValueError(f"Unexpected link at {file}")
    print(f"Link with -L native={links}")


if __name__ == "__main__":
    main()
