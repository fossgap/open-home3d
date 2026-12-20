#!/usr/bin/env python3
"""Build a Linux distribution from a locked, offline Cargo checkout."""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess as sp
import tarfile
import tempfile
from urllib.parse import urlsplit
import xml.etree.ElementTree as ET

import assistant_runtime
import nvidia_wayland
from notices import collect_notices

APP_ID = "org.openhome3d.OpenHome3D"
RUNTIME_SHA256 = "2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d"
ROOT = Path(__file__).resolve().parents[1]
RESOURCES = ROOT / "packaging/linux"
HOST = platform.machine()
ARCH = {"x86_64": "amd64", "aarch64": "arm64"}.get(HOST)
EPOCH = int(os.environ.get("SOURCE_DATE_EPOCH", "0"))


def run(*args, **kwargs):
    sp.run(args, check=True, **kwargs)


def checksum(path):
    h = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def copy(src, dest, mode=0o644):
    dest.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(src, dest)
    dest.chmod(mode)


def install_metainfo(prefix, version, homepage):
    path = prefix / "share/metainfo" / f"{APP_ID}.metainfo.xml"
    copy(RESOURCES / path.name, path)
    tree = ET.parse(path)
    component = tree.getroot()
    if component.findtext("id") != APP_ID or component.find("releases/release").get("version") != version:
        raise ValueError(f"{path.name} does not describe this release")
    if homepage:
        parsed = urlsplit(homepage)
        if (parsed.scheme != "https" or not parsed.hostname or parsed.username is not None
                or any(c.isspace() for c in homepage)):
            raise ValueError("Provide the project's HTTPS homepage without embedded credentials")
        ET.SubElement(component, "url", type="homepage").text = homepage
        ET.indent(tree, space="  ")
        tree.write(path, encoding="utf-8", xml_declaration=True)
    if shutil.which("appstreamcli"):
        # The local build has no public repository. Keep the missing-homepage
        # diagnostic visible, and require it for a build with --homepage.
        local = [] if homepage else ["--override=url-homepage-missing=info"]
        run("appstreamcli", "validate", "--no-net", *local, path)


def stage(binary, prefix, version, homepage, runtime=None, sheet_reader=None):
    app = prefix / "bin/open-home3d"
    copy(binary, app, 0o755)
    run("strip", "--strip-unneeded", app)
    desktop = prefix / "share/applications" / f"{APP_ID}.desktop"
    copy(RESOURCES / desktop.name, desktop)
    if shutil.which("desktop-file-validate"):
        run("desktop-file-validate", desktop)
    for dest, suffix in [("icons/hicolor/scalable/apps", "svg"), ("mime/packages", "xml")]:
        name = f"{APP_ID}.{suffix}"
        copy(RESOURCES / name, prefix / "share" / dest / name)
    install_metainfo(prefix, version, homepage)
    doc = prefix / "share/doc/open-home3d"
    # Keep code references in the offline manuals usable and include the
    # source needed to rebuild this version. Never walk development state,
    # Cargo output, local projects or arbitrary files from the checkout.
    for pattern in (
        "README.md", "CHANGELOG.md", "LICENSE", "document.md", "DESIGN.md", "PRODUCT.md",
        "Cargo.lock", "Cargo.toml", "build.rs", "crates/home/Cargo.toml",
        "vendor/README.md", "vendor/wgpu-hal/Cargo.toml", "vendor/wgpu-hal/build.rs",
        "vendor/wgpu-hal/README.md", "vendor/wgpu-hal/LICENSE.*", "vendor/wgpu-hal/src/**/*.rs",
        "vendor/wgpu-hal/src/gles/shaders/*.frag", "vendor/wgpu-hal/src/gles/shaders/*.vert",
        "vendor/wgpu-hal/examples/**/*.rs", "vendor/wgpu-hal/examples/**/*.wgsl",
        "vendor/wgpu-hal/examples/*.html", "vendor/egl-wayland2/README.md",
        "vendor/egl-wayland2/LICENSE*", "vendor/egl-wayland2/include/COPYING",
        "vendor/egl-wayland2/include/*.h", "vendor/egl-wayland2/protocols/*.xml",
        "vendor/egl-wayland2/src/*/*.c", "vendor/egl-wayland2/src/*/*.h",
        "vendor/egl-wayland2/src/wayland/wayland-drm.xml",
        "crates/page-reader/Cargo.toml", "crates/page-reader/Cargo.lock", "crates/page-reader/src/*.rs",
        "crates/home/src/**/*.rs", "crates/home/src/**/*.wgsl", "crates/home/tests/*.rs", "tests/*.rs",
        "crates/home/tests/fixtures/willow-v1.oh3d", "crates/home/examples/**/*.rs",
        "src/**/*.rs", "src/world/*.wgsl", "viewer/index.html", "viewer/*.js",
        "viewer/**/*.rs", "viewer/*.wasm",
        "assets/fonts/Lato-*.ttf", "assets/fonts/LICENSE-Lato.txt", "assets/locales/*.tsv",
        "assets/environments/meadow_2k.hdr", "assets/environments/NOTICE.md",
        "docs/*.md", "docs/images/*.png",
        "examples/mcp_client.py", "examples/plugins/*.json",
        "scripts/*.py", "scripts/*.sh", "scripts/*.js", "scripts/drag-probe.c",
        "packaging/linux/AppRun", "packaging/linux/LICENSE-*.txt",
        f"packaging/linux/{APP_ID}.*",
    ):
        for src in sorted(ROOT.glob(pattern)):
            if src.is_file() and not src.is_symlink() and src.resolve().is_relative_to(ROOT):
                copy(src, doc / src.relative_to(ROOT), 0o755 if src.stat().st_mode & 0o111 else 0o644)
    copy(ROOT / "assets/fonts/LICENSE-Lato.txt", doc / "LICENSE-Lato.txt")
    notices = collect_notices(f"{HOST}-unknown-linux-gnu", sheet_reader is not None)
    egl = nvidia_wayland.build(prefix / "libexec/open-home3d")
    run("strip", "--strip-unneeded", egl)
    egl.chmod(0o644)
    binaries = [app, egl]
    if sheet_reader:
        if sp.check_output([sheet_reader.resolve(), "--version"], text=True).strip() != "Open Home 3D Sheets " + version:
            raise ValueError("Build a matching offline sheet reader first")
        reader = prefix / "libexec/open-home3d/oh3d-sheets"
        copy(sheet_reader, reader, 0o755)
        binaries.append(reader)
    if runtime:
        assistant_runtime.verify(runtime)
        folder = prefix / "libexec/open-home3d/assistant"
        for name in assistant_runtime.FILES:
            copy(runtime / name, folder / name, 0o755)
            binaries.append(folder / name)
        for name in [assistant_runtime.MANIFEST, assistant_runtime.NOTICE]:
            copy(runtime / name, folder / name)
        notices += "\n" + (folder / assistant_runtime.NOTICE).read_text(encoding="utf-8")
    (doc / "copyright").write_text(
        (ROOT / "LICENSE").read_text() + "\nSee LICENSE-Lato.txt for the bundled Lato fonts.\n\n"
        + (ROOT / "assets/environments/NOTICE.md").read_text() + "\n\n"
        + notices, encoding="utf-8")
    for kind, args in [("Alder", []), ("Two rooms", ["--prototype"]), ("Willow", ["--duplex"]),
                       ("Rowan", ["--townhouse"])]:
        path = doc / "examples" / f"{kind}.oh3d"
        run(app, "example", path, *args)
        path.chmod(0o644)
        run(app, "check", path, stdout=sp.DEVNULL)
    # Detect the actual interpreter requirement of this particular build.
    info = sp.check_output(["readelf", "--version-info", *binaries], env={**os.environ, "LC_ALL": "C"})
    libc = max(tuple(map(int, v.split(b"."))) for v in re.findall(rb"GLIBC_([0-9.]+)", info))
    return ".".join(map(str, libc))


def make_tar(prefix, path):
    with path.open("wb") as file, gzip.GzipFile(
            filename="", fileobj=file, mode="wb", compresslevel=6, mtime=EPOCH) as compressed:
        with tarfile.open(fileobj=compressed, mode="w") as archive:
            def filter_metadata(member):
                member.uid = member.gid = 0
                member.uname = member.gname = "root"
                member.mtime = EPOCH
                return member

            archive.add(prefix, arcname=path.name.removesuffix(".tar.gz"), filter=filter_metadata)


def make_deb(prefix, path, version, glibc):
    control = prefix.parent / "DEBIAN/control"
    control.parent.mkdir()
    size = sum(f.stat().st_size for f in prefix.rglob("*") if f.is_file()) // 1024
    assistant_deps = ", libstdc++6 (>= 12)" if (prefix / "libexec/open-home3d/assistant").is_dir() else ""
    reader_installed = (prefix / "libexec/open-home3d/oh3d-sheets").is_file()
    control.write_text(f"""Package: open-home3d
Version: {version}
Architecture: {ARCH}
Section: graphics
Priority: optional
Installed-Size: {size}
Maintainer: Open Home 3D contributors <noreply@localhost>
Depends: libc6 (>= {glibc}), libgcc-s1{assistant_deps}, libwayland-client0, libxkbcommon0, libx11-6, libxi6, libxrandr2, libxcursor1, libxkbcommon-x11-0, libvulkan1 | libegl1
Recommends: mesa-vulkan-drivers | vulkan-icd, libegl1, libdrm2, libgbm1, shared-mime-info
Suggests: {'ffmpeg' if reader_installed else 'mupdf-tools, ffmpeg'}
Description: Draw, furnish and visit a home in 3D
 Native plan editor with simultaneous 2D and 3D views, project recovery,
 offline tours, rendering, print layouts and a scoped MCP server.
""")
    run("dpkg-deb", "--root-owner-group", "-Zxz", "-z4", "--threads-max=2",
        "--build", prefix.parent, path)


def make_appimage(prefix, path, runtime, work):
    if HOST != "x86_64" or checksum(runtime) != RUNTIME_SHA256:
        raise ValueError("Expected the pinned AppImage x86_64 20251108 runtime. See docs/linux.md")
    appdir = work / "OpenHome3D.AppDir"
    shutil.copytree(prefix, appdir / "usr")
    copy(RESOURCES / "AppRun", appdir / "AppRun", 0o755)
    copy(RESOURCES / "LICENSE-AppImage.txt", appdir / "usr/share/doc/open-home3d/LICENSE-AppImage.txt")
    for item in ["applications/" + APP_ID + ".desktop", "icons/hicolor/scalable/apps/" + APP_ID + ".svg"]:
        (appdir / Path(item).name).symlink_to("usr/share/" + item)
    (appdir / ".DirIcon").symlink_to(APP_ID + ".svg")
    squash = work / "app.squashfs"
    run("mksquashfs", appdir, squash, "-root-owned", "-noappend", "-no-xattrs", "-comp", "zstd",
        "-b", "131072", "-no-progress", "-processors", "2", "-quiet")
    with path.open("wb") as output:
        for part in [runtime, squash]:
            with part.open("rb") as data:
                shutil.copyfileobj(data, output)
    path.chmod(0o755)


def make_flatpak(prefix, path, work):
    flatpak = os.environ.get("FLATPAK", "flatpak")
    bundle = work / "flat-build"
    shutil.copytree(prefix, bundle / "files")
    (bundle / "metadata").write_text(f"""[Application]
name={APP_ID}
runtime=org.freedesktop.Platform/{HOST}/25.08
sdk=org.freedesktop.Sdk/{HOST}/25.08
command=open-home3d
""")
    # Keep projects in Documents. Import images and models read-only. No network.
    run(flatpak, "build-finish", "--share=ipc", "--socket=wayland", "--socket=fallback-x11",
        "--device=dri", "--filesystem=xdg-documents", "--filesystem=xdg-pictures:ro",
        "--filesystem=xdg-download:ro", bundle)
    repo = work / "repo"
    run(flatpak, "build-export", repo, bundle, "stable")
    run(flatpak, "build-bundle", repo, path, APP_ID, "stable")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, help="Prebuilt native release binary")
    parser.add_argument("--output", type=Path, default=ROOT / "dist")
    parser.add_argument("--assistant-runtime", type=Path, help="Include the verified runner pair built by assistant_runtime.py")
    parser.add_argument("--sheet-reader", type=Path, help="Include the offline oh3d-sheets worker from crates/page-reader")
    parser.add_argument("--homepage", help="Verified public HTTPS project URL for AppStream")
    parser.add_argument("--deb", action="store_true", help="Also build a Debian package")
    parser.add_argument("--appimage", type=Path, metavar="RUNTIME", help="Also build a type 2 AppImage")
    parser.add_argument("--flatpak", action="store_true", help="Also build a Freedesktop 25.08 bundle")
    args = parser.parse_args()
    if not ARCH or platform.system() != "Linux":
        parser.error("Use an x86_64 or aarch64 Linux build host")
    if not nvidia_wayland.available():
        parser.error("Install wayland-scanner and the EGL, GBM, libdrm and Wayland development files")
    os.chdir(ROOT)
    if not args.binary:
        run("cargo", "build", "--release", "--offline", "--locked", "-j2", "-p", "open-home3d")
        args.binary = ROOT / "target/release/open-home3d"
    binary = args.binary.resolve(strict=True)
    metadata = json.loads(sp.check_output(["cargo", "metadata", "--offline", "--locked",
                                          "--no-deps", "--format-version", "1"]))
    version = next(p["version"] for p in metadata["packages"] if p["name"] == "open-home3d")
    if sp.check_output([binary, "--version"], text=True).strip() != "Open Home 3D " + version:
        parser.error("Build a matching release binary first")
    out = args.output.resolve()
    out.mkdir(parents=True, exist_ok=True)
    stamp = f"open-home3d-{version}-{HOST}"
    with tempfile.TemporaryDirectory(dir=out, prefix=".package-") as directory:
        work = Path(directory)
        prefix = work / "debian/usr"
        glibc = stage(binary, prefix, version, args.homepage, args.assistant_runtime, args.sheet_reader)
        print(f"Required glibc {glibc}", flush=True)
        artifacts = [work / f"{stamp}.tar.gz"]
        make_tar(prefix, artifacts[0])
        if args.deb:
            artifacts.append(work / f"open-home3d_{version}_{ARCH}.deb")
            make_deb(prefix, artifacts[-1], version, glibc)
        if args.appimage:
            artifacts.append(work / f"{stamp}.AppImage")
            make_appimage(prefix, artifacts[-1], args.appimage.resolve(strict=True), work)
        if args.flatpak:
            artifacts.append(work / f"{stamp}.flatpak")
            make_flatpak(prefix, artifacts[-1], work)
        sums = work / "SHA256SUMS"
        sums.write_text("".join(f"{checksum(f)}  {f.name}\n" for f in artifacts))
        for path in [*artifacts, sums]:
            dest = out / path.name
            os.replace(path, dest)
            print(dest)


if __name__ == "__main__":
    main()
