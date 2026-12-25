#!/usr/bin/env python3
"""Gate Linux releases on a single version and collect only tested assets."""
import argparse
import hashlib
from pathlib import Path
import re
import shutil
import subprocess as sp
import tempfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]
DEMO = ROOT / "docs/media/alder-assistant.mp4"


def version_for(tag):
    manifests = ["Cargo.toml", "crates/home/Cargo.toml", "crates/page-reader/Cargo.toml"]
    versions = {tomllib.loads((ROOT / manifest).read_text())["package"]["version"]
                for manifest in manifests}
    if len(versions) != 1:
        raise ValueError(f"Editor, model and sheet reader versions disagree: {sorted(versions)}")
    version = versions.pop()
    if not re.fullmatch(r"\d+\.\d+\.\d+", version) or (tag and tag != f"v{version}"):
        raise ValueError(f"Expected tag v{version}, got {tag!r}")
    notes = (ROOT / "CHANGELOG.md").read_text()
    if not re.search(rf"^## {re.escape(version)}(?: |$)", notes, re.MULTILINE):
        raise ValueError(f"Missing release notes for {version}")
    return version


def checksum(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def collect(version, source, output):
    stem = f"open-home3d-{version}-x86_64"
    packages = [f"{stem}.tar.gz", f"open-home3d_{version}_amd64.deb",
                f"{stem}.AppImage", f"{stem}.flatpak"]
    examples = f"Open-Home-3D-{version}-examples.zip"
    known = {}
    for manifest, expected in [("SHA256SUMS", packages), (examples+".sha256", [examples])]:
        entries = (source / manifest).read_text().splitlines()
        if len(entries) != len(expected):
            raise ValueError(f"Unexpected number of files in {manifest}")
        for line in entries:
            digest, name = line.split()
            if name not in expected or name in known:
                raise ValueError(f"Unexpected or duplicate entry in {manifest}: {name}")
            known[name] = digest
    sp.run(["ffmpeg", "-v", "error", "-xerror", "-i", DEMO, "-map", "0:v:0",
            "-f", "null", "-"], check=True)
    if output.exists():
        raise FileExistsError(f"Choose a fresh release directory: {output}")
    output.parent.mkdir(exist_ok=True, parents=True)
    with tempfile.TemporaryDirectory(dir=output.parent) as temp:
        work = Path(temp)
        sums = []
        for name in [*packages, examples, DEMO.name]:
            origin = DEMO if name == DEMO.name else source / name
            if origin.is_symlink() or not origin.is_file():
                raise ValueError(f"Expected a regular file: {origin}")
            dest = work / name
            shutil.copy2(origin, dest)
            actual = checksum(dest)
            if name in known and actual != known[name]:
                raise ValueError(f"Checksum mismatch: {name}")
            sums.append(f"{actual}  {name}\n")
        (work / "SHA256SUMS").write_text("".join(sums))
        work.rename(output)


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--tag", help="Require a matching vMAJOR.MINOR.PATCH tag")
    cli.add_argument("--source", type=Path, default=ROOT / "dist")
    cli.add_argument("--output", type=Path, help="Collect release files after package and example checks")
    args = cli.parse_args()
    version = version_for(args.tag)
    if args.output:
        collect(version, args.source, args.output)
    print(version)
