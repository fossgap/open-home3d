#!/usr/bin/env python3
"""Check only local packages, using a disposable prefix and Flatpak user installation."""
import argparse
import hashlib
import nvidia_wayland
import json
import os
import re
from pathlib import Path
import shutil
import subprocess as sp
import tarfile
import tempfile
import xml.etree.ElementTree as ET

ID = "org.openhome3d.OpenHome3D"


def digest(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def run(*args, **kwargs):
    return sp.check_output(args, timeout=100, **kwargs).decode().strip()


def payload(prefix):
    """Compare installed files, including optional workers and rebuild sources."""
    inventory = {}
    for folder in ("bin", "libexec/open-home3d", "share/doc/open-home3d"):
        for path in (prefix / folder).rglob("*"):
            key = path.relative_to(prefix).as_posix()
            # Only the AppImage needs the wrapper runtime's own licence.
            if not path.is_file() or key == "share/doc/open-home3d/LICENSE-AppImage.txt":
                continue
            inventory[key] = (digest(path), bool(path.stat().st_mode & 0o111))
    return inventory


def compare(expected, actual, package):
    changed = sorted(key for key in expected.keys() | actual.keys() if expected.get(key) != actual.get(key))
    if changed:
        raise ValueError(f"{package} differs from the release payload in {len(changed)} files: {changed[:10]}")


def check(prefix, name, root):
    binary = prefix / "bin/open-home3d"
    desktop = prefix / "share/applications" / f"{ID}.desktop"
    if shutil.which("desktop-file-validate"):
        run("desktop-file-validate", desktop)
    assert (prefix / "share/icons/hicolor/scalable/apps" / f"{ID}.svg").is_file()
    mime = ET.parse(prefix / "share/mime/packages" / f"{ID}.xml")
    assert {g.get("pattern") for g in mime.findall(".//{*}glob")} == {"*.oh3d", "*.sh3f", "*.sh3t"}
    info = ET.parse(prefix / "share/metainfo" / f"{ID}.metainfo.xml")
    assert info.findtext("id") == ID and info.findtext("launchable") == desktop.name
    homepage, = info.findall("url[@type='homepage']")
    assert homepage.text.startswith("https://")
    assert info.find("releases/release").get("version") == run(binary, "--version").split()[-1]
    declared = set(re.search(r"^MimeType=(.*);$", desktop.read_text(), re.M)[1].split(";"))
    assert declared == {entry.text for entry in info.findall("provides/mediatype")}
    assert declared == {"application/sweethome3d"} | {e.get("type") for e in mime.findall("{*}mime-type")}
    assert {s.get("{http://www.w3.org/XML/1998/namespace}lang") for s in info.findall("summary")} == {
        None, "de", "fr", "es"}
    docs = prefix / "share/doc/open-home3d"
    assert "OFL-1.1" in (docs / "LICENSE-Lato.txt").read_text()
    assert "SIL-OFL-1.1" in (docs / "LICENSE-Liberation.txt").read_text()
    assert "epaint_default_fonts" in (docs / "copyright").read_text()
    notices = (docs / "copyright").read_text()
    assert "wgpu-hal 26.0.6" in notices and "egl-wayland2 1.0.4" in notices
    egl = prefix / "libexec/open-home3d" / nvidia_wayland.LIBRARY
    assert "loadEGLExternalPlatform" in run("nm", "-D", "--defined-only", egl)
    assert nvidia_wayland.LIBRARY in run("readelf", "-d", egl)
    for page in [*docs.glob("*.md"), *(docs / "docs").glob("*.md")]:
        for link in re.findall(r"\]\(([^)]+)\)", page.read_text()):
            if "://" not in link:
                target = (page.parent / link.split("#", 1)[0]).resolve()
                assert target.is_relative_to(docs.resolve()) and target.exists(), (page, link)
    for member in ("CHANGELOG.md", "assets/environments/NOTICE.md", "assets/environments/meadow_2k.hdr",
                   "crates/home/src/render/trace/ray.wgsl", "crates/home/examples/learn_plan/main.rs",
                   "crates/home/tests/fixtures/willow-v1.oh3d", "viewer/navigation.rs",
                   "Cargo.lock", "Cargo.toml", "crates/home/Cargo.toml", "viewer/navigation.wasm",
                   "build.rs", "scripts/nvidia_wayland.py", "vendor/README.md",
                   "vendor/wgpu-hal/src/gles/egl.rs", "vendor/wgpu-hal/LICENSE.MIT",
                   "vendor/egl-wayland2/LICENSE", "vendor/egl-wayland2/include/COPYING",
                   "vendor/egl-wayland2/src/wayland/wayland-display.c",
                   "vendor/egl-wayland2/protocols/linux-dmabuf-v1.xml",
                   "crates/page-reader/src/main.rs", "crates/page-reader/Cargo.toml", "crates/page-reader/Cargo.lock",
                   "viewer/raster.wasm", "viewer/raster/lighting.rs", "viewer/immersive.js", "viewer/locales.js",
                   "assets/locales/de.tsv", "assets/locales/es.tsv", "assets/locales/fr.tsv",
                   "docs/images/catalogue.png", "docs/images/photo-modelling.png", "docs/images/assistant-preview.png",
                   "docs/images/alder-assistant.webp", "docs/media/alder-assistant.mp4",
                   "docs/images/assistant-live.png", "docs/images/assistant-plan.png", "src/chat/attachment.rs",
                   "crates/home/src/assistant/floor.rs", "src/editor/tools/design/conversation/live.rs",
                   "src/chat.rs", "src/chat/tools/inspect.rs", "scripts/chat_fixture.py",
                   "assets/locales/countries.tsv", "src/chat/shopping.rs", "scripts/price_fixture.py",
                   "src/editor/tools/costs/discovery.rs", "src/editor/tools/costs/discovery/view.rs",
                   "assets/fonts/Lato-Regular.ttf", "assets/fonts/LiberationSerif-Italic.ttf",
                   "assets/fonts/LiberationMono-Bold.ttf", "src/main.rs", "src/world/composite.wgsl"):
        assert (docs / member).is_file()
    assert "Copyright (c) 2024 iShape-Rust" in (docs / "copyright").read_text()
    assert not (prefix / "libexec/open-home3d/assistant").exists()
    assert not list(prefix.rglob("*.gguf"))
    assert not list(prefix.rglob("providers.json"))
    assert not list(prefix.rglob("codex-session-*.md"))
    assert not (docs / "scripts/setup-assistant.py").exists()
    usage = run(binary, "--help")
    assert "chat PROJECT" in usage and "--image PLAN.png" in usage
    home = root / (name + " example.oh3d")
    run(binary, "example", home)
    info = json.loads(run(binary, "check", home))
    assert info["levels"][0]["items"] == 29
    assert info == json.loads(run(binary, "check", docs / "examples/Alder.oh3d"))
    tour = root / (name + ".html")
    run(binary, "export", docs / "examples/Two rooms.oh3d", tour)
    assert "WebAssembly.instantiate" in tour.read_text()
    assert "raster.prepare(" in tour.read_text() and "immersive-vr" in tour.read_text()
    assert "navigator.languages" in tour.read_text() and "Vues enregistrées" in tour.read_text()
    assert "function displayRatio(" in tour.read_text() and "motionScale" in tour.read_text()
    assert "@RASTER@" not in tour.read_text() and "@LOCALES@" not in tour.read_text()
    assert (docs / "examples/mcp_client.py").is_file()
    house = docs / "examples/Willow.oh3d"
    assert len(json.loads(run(binary, "check", house))["levels"]) == 2
    run(binary, "export", house, root / (name+"-willow.html"), "--all")
    rowan = docs / "examples/Rowan.oh3d"
    assert len(json.loads(run(binary, "check", rowan))["levels"]) == 3
    reader = prefix / "libexec/open-home3d/oh3d-sheets"
    if reader.exists():
        notices = (docs / "copyright").read_text()
        assert "PDFium Authors" in notices and "1990-2023 Adobe" in notices
        assert run(reader, "--version") == "Open Home 3D Sheets " + run(binary, "--version").split()[-1]
        offline = {**os.environ, "PATH": str(root / "empty-bin")}
        sheet = root / (name + " floor plans.pdf")
        plan = root / (name + " traced.oh3d")
        run(binary, "export", rowan, sheet, "--all", "--view", "set", "--fit", env=offline)
        vector = root / (name + " room.svg")
        vector.write_text('<svg xmlns="http://www.w3.org/2000/svg" width="600" height="400">'
                          '<rect x="50" y="50" width="500" height="300" fill="none" stroke="black" stroke-width="8"/>'
                          '<text x="210" y="210">Living room</text></svg>')
        walls = json.loads(run(binary, "trace", vector, "6000", "--min", "700", env=offline))
        assert len(walls) >= 4, walls
        vector.write_text(vector.read_text().replace('stroke="black"', 'stroke="white"'))
        light = json.loads(run(binary, "trace", vector, "6000", "--min", "700", env=offline))
        assert light == walls, (light, walls)
        # A4 landscape at 1:75, including the three-block scale bar.
        args = [binary, "trace", sheet, str(297 * 75), "--page"]
        rows = json.loads(run(*args, "2", "--project", plan, "--openings", env=offline))
        assert len(rows) == 4, rows
        studio = json.loads(run(binary, "check", plan))["levels"][0]
        assert (studio["walls"], studio["openings"], studio["rooms"]) == (4, 6, 1), studio
        assert abs(studio["area_m2"] - 61.0944) < .3, studio
        bad = sp.run([*args, "10"], capture_output=True, timeout=30, env=offline)
        assert bad.returncode and b"1 and 9" in bad.stderr, bad
        malformed = sp.run([reader, "--page", "1"], input=b"%PDF-1.6\n", capture_output=True, timeout=30)
        assert malformed.returncode and not malformed.stdout
    return payload(prefix)


def check_flatpak(package, root):
    flatpak = os.environ.get("FLATPAK", "flatpak")
    env = os.environ.copy()
    for key in ["FLATPAK_USER_DIR", "FLATPAK_SYSTEM_DIR", "XDG_DATA_HOME", "XDG_CONFIG_HOME",
                "XDG_CACHE_HOME", "XDG_RUNTIME_DIR", "XDG_STATE_HOME", "HOME"]:
        path = root / key
        path.mkdir(mode=0o700)
        env[key] = str(path)
    env.pop("DBUS_SESSION_BUS_ADDRESS", None)
    # No remotes or dependency downloads. Verify the bundle's sandbox permissions
    # and run its payload under the host loader independently of the runtime.
    run(flatpak, "--user", "install", "--bundle", "--no-deps", "--noninteractive", package, env=env)
    location = Path(run(flatpak, "--user", "info", "--show-location", ID, env=env))
    assert location.resolve().is_relative_to(root.resolve())
    metadata = run(flatpak, "--user", "info", "--show-metadata", ID, env=env)
    assert "network;" in metadata and "host;" not in metadata and "org.freedesktop.secrets" not in metadata
    for permission in ["dri", "xdg-documents", "wayland", "fallback-x11"]:
        assert permission in metadata
    return check(location / "files", "flatpak", root)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("dist", type=Path, default=Path("dist"), nargs="?")
    dist = parser.parse_args().dist.resolve()
    run("sha256sum", "--check", "SHA256SUMS", cwd=dist)
    with tempfile.TemporaryDirectory(dir=dist) as temp:
        root = Path(temp)
        expected = None
        for line in (dist / "SHA256SUMS").read_text().splitlines():
            file = dist / line.split(maxsplit=1)[1]
            assert file.parent == dist
            # The published manifest also covers the standalone examples and movie.
            if file.name == "alder-assistant.mp4" or re.fullmatch(r"Open-Home-3D-\d+\.\d+\.\d+-examples\.zip", file.name):
                continue
            if file.name.endswith(".tar.gz"):
                with tarfile.open(file) as package:
                    package.extractall(path=root, filter="data")
                files = check(root / file.name.removesuffix(".tar.gz"), "tar", root)
            elif file.suffix == ".deb":
                run("dpkg-deb", "--extract", file, root / "deb")
                files = check(root / "deb/usr", "deb", root)
            elif file.suffix == ".AppImage":
                run(file, "--appimage-extract", cwd=root)
                files = check(root / "squashfs-root/usr", "AppImage", root)
                version = run(file, "--appimage-extract-and-run", "--version",
                              env={**os.environ, "TMPDIR": str(root)}, cwd=root)
                assert "Open Home 3D" in version
            elif file.suffix == ".flatpak":
                files = check_flatpak(file, root)
            else:
                raise ValueError(f"Unknown distribution {file}")
            if expected is None:
                expected = files
                print("Installed editor SHA-256", files["bin/open-home3d"][0])
            else:
                compare(expected, files, file.name)
            print(file.name, "passed", len(files), "common files")
        if expected is None:
            raise ValueError("No packages in SHA256SUMS")


if __name__ == "__main__":
    main()
