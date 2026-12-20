"""Collect notices from the exact Cargo dependency graph of the Linux build."""
import json
from pathlib import Path
import subprocess as sp
import sys


def collect_notices(target, include_reader=False):
    command = ["cargo", "metadata", "--locked", "--offline", "--format-version", "1",
               "--filter-platform", target]
    graph = json.loads(sp.check_output(command))
    # Cargo describes the patched wgpu-hal dependency as a local path.
    packages = [p for p in graph["packages"] if p["source"] or p["name"] == "wgpu-hal"]
    if include_reader:
        extra = command + ["--manifest-path", "crates/page-reader/Cargo.toml"]
        reader = json.loads(sp.check_output(extra))
        known = {p["id"] for p in packages}
        packages.extend(p for p in reader["packages"] if p["source"] and p["id"] not in known)
    roots = {p["name"]: Path(p["manifest_path"]).parent for p in packages}
    paths = {
        "Apache-2.0": roots["bevy"] / "LICENSE-APACHE",
        "MIT-0": roots["encase"] / "LICENSE",
        "CC0-1.0": roots["constant_time_eq"] / "LICENSE-CC0",
    }
    texts = {}

    def add(text):
        return texts.setdefault(text.rstrip(), len(texts) + 1)

    index = [
        "Open Home 3D · Third-party notices",
        "The following packages are in the locked Linux build graph.",
        "This inventory also includes build dependencies and test utilities.",
        "Numbers in brackets point to the notice texts below.",
        "",
        "Rust standard library · The Rust Project Developers",
        "https://github.com/rust-lang/rust · Apache-2.0 OR MIT",
        f"  Apache-2.0 [{add(paths['Apache-2.0'].read_text())}]",
    ]
    for p in sorted(packages, key=lambda p: (p["name"], p["version"])):
        root = Path(p["manifest_path"]).parent
        names = ("license", "licence", "copying", "copyright", "notice", "unlicense")
        files = [f for f in root.iterdir() if f.name.lower().startswith(names) and f.is_file()]
        if p["license_file"]:
            files.append(root / p["license_file"])
        license_source = None
        if p["name"] == "i_key_sort" and not files:
            # The workspace-level notice is absent from the crate archive.
            commit = "688424e09b7758d04e62e350160d164c7384f54b"
            recorded = json.loads((root / ".cargo_vcs_info.json").read_text())
            if recorded["git"]["sha1"] != commit:
                raise RuntimeError("Review updated iKeySort notice")
            files.append(Path(__file__).resolve().parents[1] / "packaging/linux/LICENSE-iKeySort.txt")
            license_source = f"https://github.com/iShape-Rust/iKeySort/blob/{commit}/LICENSE"
        if p["name"] == "alloc-stdlib" and not files:
            # The std shim shares the upstream workspace licence. Its pinned
            # revision has the same text as the bundled no-std crate.
            commit = "ae42d22078b98549e987d2f03d12df7b984fde47"
            recorded = json.loads((root / ".cargo_vcs_info.json").read_text())
            if recorded["git"]["sha1"] != commit:
                raise RuntimeError("Review updated alloc-stdlib licence")
            files.append(roots["alloc-no-stdlib"] / "LICENSE")
            license_source = f"https://github.com/dropbox/rust-alloc-no-stdlib/blob/{commit}/LICENSE"
        if p["name"] == "hayro-font":
            files.append(root / "assets/LICENSE_FOXIT")
        if p["name"] == "hayro-cmap":
            files.append(root / "assets/LICENSE.txt")
        if p["name"] == "epaint_default_fonts":
            files.extend((root / "fonts").glob("*.txt"))
            files.append(paths["Apache-2.0"])
        license = p["license"] or "See package notice"
        if not files:
            common = next((name for name in paths if name in license), None)
            if common is None:
                raise RuntimeError(f"No notice for {p['name']} {p['version']}")
            files.append(paths[common])
        index.extend(["", f"{p['name']} {p['version']} · {license}",
                      f"https://crates.io/crates/{p['name']}/{p['version']}"])
        if p["name"] == "wgpu-hal":
            index.append("Modified by Open Home 3D for Linux NVIDIA EGL. See vendor/README.md.")
        if license_source:
            index.append(license_source)
        if p["authors"]:
            index.append(", ".join(p["authors"]))
        for file in sorted(set(files)):
            number = add(file.read_text(encoding="utf-8", errors="replace"))
            index.append(f"  {file.name} [{number}]")
        if p["name"] == "bevy_mikktspace":
            docs = (root / "src/lib.rs").read_text()
            lines = [line[5:].lstrip(" ") for line in docs.splitlines() if line.startswith("//! >")]
            if not any("Morten" in line for line in lines):
                raise RuntimeError("Review updated MikkTSpace notices")
            index.append(f"  MikkTSpace [{add(chr(10).join(lines))}]")
    egl = Path(__file__).resolve().parents[1] / "vendor/egl-wayland2"
    index.extend([
        "", "egl-wayland2 1.0.4 · NVIDIA CORPORATION & AFFILIATES",
        "https://github.com/NVIDIA/egl-wayland2 · Modified by Open Home 3D for nouveau.",
        f"  Apache-2.0 [{add((egl / 'LICENSE').read_text())}]",
        f"  eglexternalplatform 1.2 · MIT [{add((egl / 'include/COPYING').read_text())}]",
        "Wayland protocols and additional contributor notices accompany the complete",
        "source under vendor/egl-wayland2, including include/wayland-egl-backend.h,",
        "src/base/glvnd_list.h, src/wayland/wayland-drm.xml and protocols/.",
        "src/wayland/dma-buf.h · GPL-2.0 WITH Linux-syscall-note. See LICENSE.GPL-2.",
    ])
    for content, number in texts.items():
        index.extend(["", f"--- Notice [{number}] ---", "", content])
    return "\n".join(index) + "\n"


if __name__ == "__main__":
    target = sys.argv[1] if len(sys.argv) > 1 else "x86_64-unknown-linux-gnu"
    sys.stdout.write(collect_notices(target))
