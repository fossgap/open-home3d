#!/usr/bin/env python3
"""Check parallel panorama startup in fresh processes with no cached sky."""
import argparse
import hashlib
import os
from pathlib import Path
import subprocess as sp
import tempfile

parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("binary", nargs="?", type=Path, default=Path("target/release/open-home3d"))
parser.add_argument("--rounds", default=4, type=int)
parser.add_argument("--timeout", default=12, type=float)
args = parser.parse_args()
binary = args.binary.resolve()
with tempfile.TemporaryDirectory() as folder:
    home = Path(folder) / "duplex.oh3d"
    image = Path(folder) / "view.png"
    sp.run([binary, "example", home, "--duplex"], check=True, timeout=args.timeout)
    first = None
    for threads in (8, 4, 2, 1):
        for run in range(args.rounds):
            try:
                sp.run([binary, "render", home, image, "--device", "cpu", "--width", "160", "--samples", "1",
                        "--all", "--panorama", "--level", "2", "--shot", "1", "--force"],
                       env={**os.environ, "RAYON_NUM_THREADS": str(threads)},
                       check=True, timeout=args.timeout)
            except sp.TimeoutExpired:
                raise SystemExit(f"Panorama stalled after {args.timeout}s with {threads} threads on run {run+1}")
            digest = hashlib.sha256(image.read_bytes()).hexdigest()
            if first is None:
                first = digest
            assert digest == first, (threads, run, first, digest)
        print(f"{threads} threads, {args.rounds} matching renders, {first}", flush=True)
