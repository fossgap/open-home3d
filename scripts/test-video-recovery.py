#!/usr/bin/env python3
"""Interrupt an actual CLI movie job, resume in a new process and compare the MP4."""
import argparse
import os
from pathlib import Path
import re
import subprocess as sp
import tempfile
import time


def test(app, folder):
    project = folder / "Willow.oh3d"
    path = folder / "Tour.mp4"
    raw = folder / "Fresh.mp4"
    recovery = path.with_suffix(".mp4.oh3d-frames")
    sp.run([app, "example", project, "--duplex"], check=True)
    env = dict(os.environ, RAYON_NUM_THREADS="2")
    essential = [app, "render", project]
    options = ["--device", "cpu", "--all", "--width", "256", "--seconds", "2",
               "--fps", "12", "--samples", "1"]
    launch = [*essential, path, *options, "--resume", "--force"]
    previous = b"Preserve the previous movie"
    path.write_bytes(previous)

    with sp.Popen(launch, env=env, stderr=sp.PIPE, text=True) as proc:
        try:
            deadline = time.monotonic() + 60
            while not recovery.exists() or recovery.stat().st_size < 256 * 144 * 4 * 4:
                assert proc.poll() is None, proc.stderr.read()
                assert time.monotonic() < deadline, "No completed frames after 60s"
                time.sleep(.005)
        finally:
            proc.terminate()
            proc.communicate(timeout=15)

    assert path.read_bytes() == previous
    assert recovery.is_file() and recovery.stat().st_mode & 0o077 == 0
    before = recovery.read_bytes()
    rejected = sp.run([*launch, "--level", "2"], env=env, text=True, capture_output=True, timeout=60)
    assert rejected.returncode and "recovery file" in rejected.stderr, rejected
    assert recovery.read_bytes() == before and path.read_bytes() == previous
    # Change one byte of the first frame and leave a truncated final record.
    damaged = bytearray(before)
    damaged[320] ^= 1
    recovery.write_bytes(damaged[:-100])
    attempt = sp.run(launch, env=env, text=True, capture_output=True, timeout=120)
    assert attempt.returncode == 0, attempt.stderr
    count = re.search(r"Reused (\d+) of 24 frames", attempt.stderr)
    assert count and 2 <= int(count[1]) < 24, attempt.stderr
    assert not recovery.exists()
    sp.run([*essential, raw, *options], env=env, check=True, timeout=120)
    assert raw.read_bytes() == path.read_bytes()
    print(f"Stopped after {len(before)} bytes. Reused {count[1]} checked frames. "
          "The recovered video matches the fresh 24-frame movie.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, default=Path("target/release/open-home3d"), nargs="?")
    args = parser.parse_args()
    with tempfile.TemporaryDirectory() as work:
        test(args.binary.resolve(), Path(work))
