# Linux distribution

The builds target desktop Linux. The main executable contains the furniture catalogue, default fonts, shaders, translation tables, HTML viewer and WebAssembly module. Projects are ordinary files. There is no account, installer service, network permission requirement or update daemon.

## Fonts

The Text tool lists installed TrueType and OpenType outline families, including font collections. Install a font through your desktop font manager, then restart Open Home 3D. The editor uses Fontconfig’s `fc-list` when available. Otherwise it checks the standard system and user font folders, including `~/.local/share/fonts`. The editor reads additional typefaces on demand. A sandboxed build sees the fonts exposed inside its sandbox.

For bold or italic the editor chooses the closest installed face. A family with just one face can look the same in several styles. Use an included family or export to PDF for consistent lettering on another computer.

## Install on Linux

Download one of the [Linux x86-64 packages](https://github.com/fossgap/open-home3d/releases/latest) and `SHA256SUMS` from the same release. In the download directory, run `sha256sum --check --ignore-missing SHA256SUMS` and confirm that the file you chose is listed as `OK`. The checksums are unsigned. The native 1.2.0 packages need glibc 2.35 or later.

For local builds, use the same commands in `dist/`. If you already installed a development build with the same Debian version, use `sudo apt install --reinstall ./open-home3d_1.2.0_amd64.deb`.

| Package | How to start | File and driver access |
| --- | --- | --- |
| `.tar.gz` | Extract it and run `bin/open-home3d` from the extracted directory | The host's files and graphics drivers. No system installation needed. |
| `.deb` | Run `sudo apt install ./open-home3d_1.2.0_amd64.deb` on a compatible Debian system | Installs the binary, desktop entry, MIME type and documentation under `/usr`. |
| `.AppImage` | Mark executable with `chmod +x` and run the file directly. Add `--appimage-extract-and-run` when FUSE is unavailable. | Uses the host's Linux libraries and drivers. See [the AppImage runtime](https://github.com/AppImage/type2-runtime). |
| `.flatpak` | Install the Freedesktop Platform 25.08 runtime and matching GL extension, then run `flatpak install --user ./open-home3d-1.2.0-x86_64.flatpak` and `flatpak run org.openhome3d.OpenHome3D`. | Read and write in Documents, read-only Pictures and Downloads. Includes the DRI, Wayland and fallback X11 permissions. Network access is available for chat. |

The desktop entry and [AppStream description](https://www.freedesktop.org/software/appstream/docs/chap-Metadata.html) include English, French, German and Spanish. The application ID is `org.openhome3d.OpenHome3D` across [desktop exports](https://docs.flatpak.org/en/latest/conventions.html). Open an `.oh3d` home, convert a Sweet Home 3D `.sh3d` project, or open a `.sh3f` or `.sh3t` catalogue from the file manager.

Install only one desktop entry with this application ID at a time. The tarball and AppImage can run without registration. The packaged documentation directory contains **Alder.oh3d**, **Two rooms.oh3d**, **Willow.oh3d**, **Rowan.oh3d**, example plugins, a Python MCP client and the licence inventory. Copy an installed example to a writable directory to work on it. The documentation folder also contains the matching Rust sources, viewer, assets, test scripts and Cargo lockfile. To rebuild, copy the folder to a writable location and follow the README. A fresh build needs the Rust toolchain, system libraries and Cargo dependencies.

The [Flatpak single-file bundle](https://docs.flatpak.org/en/latest/single-file-bundles.html) carries the application. Runtime installation can require a network connection. After the runtime is present, editing, project saving, rendering and HTML export work offline. In the file chooser, open **Home** and your Documents directory, or type the absolute path. A path outside the [sandbox permissions](https://docs.flatpak.org/en/latest/sandbox-permissions.html) may be inaccessible. For an additional project directory, grant a single launch access with `flatpak run --filesystem="$HOME/Plans" org.openhome3d.OpenHome3D`.

The Linux packages include an offline reader for PDF and self-contained SVG floor plans. A source build without that reader uses MuPDF’s `mutool` from `mupdf-tools` for [page selection](https://mupdf.readthedocs.io/en/latest/tools/mutool-show.html) and [rasterisation](https://mupdf.readthedocs.io/en/latest/tools/mutool-draw.html). PDF, SVG, PNG and HTML exports, and PNG, JPEG and WebP imports, are built in.

MP4 export uses `ffmpeg` on the application's own PATH. The exporter checks for libx264 first, then [libaom-av1](https://ffmpeg.org/ffmpeg-codecs.html#libaom_002dav1). The tested Freedesktop runtime supplied AV1. Host programs are generally unavailable to Flatpak. You can preview the tour and individual frames without installing FFmpeg.

The optional [chat assistant](automation.md#connect-a-model) uses an external provider over HTTPS or a separate local server such as Ollama. All packages include the client. The Flatpak allows network access for user-initiated provider calls. It does not request access to the host keyring. Use a session key or an endpoint-matched environment key in that build. The editor works offline without an AI account.

## Graphics

Install your distribution's Vulkan loader and a graphics driver for your GPU. The footer shows the selected backend and CPU or GPU. Its tooltip includes the adapter, driver, native window system and triangle count. Mesa llvmpipe is software rendering. The default build also includes the OpenGL backend. To troubleshoot startup or a blank view, select a backend explicitly and check the adapter printed in the terminal. See [graphics tests and driver coverage](testing.md#graphics-coverage).

```sh
WGPU_BACKEND=vulkan open-home3d
WGPU_BACKEND=gl open-home3d
OH3D_SIZE=1280x720 OH3D_LANG=fr open-home3d
OH3D_DRAFT=0 open-home3d --stress 200
```

Click the graphics indicator in the lower right or open **Edit → Preferences → Graphics**. **Active renderer** names the adapter driving the current window. Choose **Automatic** for the system default or select a Vulkan device by name. Identical names share an entry. **Refresh** scans again, for example after connecting an external GPU. Software Vulkan entries use the CPU.

**Apply** saves the choice on this computer. New previews and rendered exports use it immediately. **Apply and restart** also reopens the current saved home or unchanged template with a new graphics device. Save your changes and finish active edits, chats and exports first. A restart clears undo history and session-only credentials. If a chosen card is missing or cannot present to the window, the editor falls back to the system default and reports the active renderer. Choose **Automatic** to forget a card.

For a single launch, `WGPU_ADAPTER_NAME` takes the exact device name. It overrides the preference, as do an explicit OpenGL-only backend and `WGPU_FORCE_FALLBACK_ADAPTER=1`. The latter asks the driver for a fallback. `OH3D_GPU` overrides the preference for Vulkan exports and accepts a substring. The headless tools use command-line options and environment variables independently of desktop settings. Use `open-home3d render-devices` to find Vulkan names and replace the example text below.

```sh
gpu='Your Vulkan adapter name'
WGPU_BACKEND=vulkan WGPU_ADAPTER_NAME="$gpu" OH3D_GPU="$gpu" open-home3d
```

For OpenGL, the EGL driver chooses which adapters are visible. Use `WGPU_BACKEND=gl open-home3d` for the system default. If you specifically want to offload OpenGL to NVIDIA on a PRIME system, use `__NV_PRIME_RENDER_OFFLOAD=1 WGPU_BACKEND=gl open-home3d`. The app never sets this offload variable itself.

On Wayland, an explicit OpenGL offload request first tries the system EGL platform with a small, invisible test surface. A failed transfer can disconnect a Wayland client, so the trial runs in a separate process. Only if the system trial fails and the [bundled platform](../vendor/README.md) succeeds does the editor use the private library. This leaves custom EGL platform settings and the system installation alone. Ordinary launches, direct OpenGL, Vulkan, X11 and headless tools skip the test. Keep `libexec/open-home3d` alongside `bin` in portable installations.

The editor reads the first available locale from `LC_ALL`, `LC_MESSAGES` and `LANG` at first launch. **Edit → Preferences** saves the language, contrast, interface size, visitor height, ruler visibility and preferred GPU in `$XDG_CONFIG_HOME/open-home3d/settings.json` or `~/.config/open-home3d/settings.json`. A saved 0.1 language flag is read automatically. Set `OH3D_LANG` to `en`, `fr`, `de` or `es` to override the preference at launch. Regional forms such as `fr_CA.UTF-8` also work.

Use the sun button and **Faster preview** to trade interactive rendering quality for speed. The default is on for software rendering, integrated graphics and virtual adapters. Discrete graphics start in full quality. `OH3D_DRAFT=1` forces this setting on. For projects with at least 120 items on the active level and up to 1.4 million visible source triangles, Walk uses the window resolution with simplified illumination. Other large previews can use a smaller render target. Integrated graphics still render smaller projects at the view’s native size. Set `OH3D_FAST_WALK=0` to diagnose the native Walk pass or `OH3D_DRAFT=0` for full PBR. `OH3D_VSYNC=0` requests unsynchronised presentation for diagnosis. Software adapters composite the controls and native Walk view straight into the window. Set `OH3D_COMPOSITE=0` to diagnose a driver that needs the separate composition step. Set `OH3D_BATCH=0` to disable grouping in the native Walk pass if a driver shows missing surfaces in motion. The raster export size, ray tracer and print scale are independent of these settings. See [the test report](testing.md) for measurements and platform coverage.

## Build the packages

The [Release CI workflow](https://github.com/fossgap/open-home3d/actions/workflows/release-ci.yml) runs the editor, project model and reader tests, builds all four Linux formats from one checkout, compares their contents and checks the rendered examples. Use **Run workflow** to test a branch and download the resulting artifact. A manual run never publishes.

To publish a release, update the three package versions, AppStream metadata, changelog and download links. Run the workflow on the release commit first. Push a matching tag such as `v1.2.0` to build the release. The publish job checks the tag again and compares the SHA-256 digests of the uploaded draft assets with the tested files before making the release public.

The packaging script checks the release version, desktop entry and MIME associations. With `appstreamcli` installed it also validates the staged metadata offline. The default homepage links to the [project repository](https://github.com/fossgap/open-home3d). Distributors can override it with `--homepage https://...`.

Use Python 3.12 or later, Rust, Cargo, GNU binutils and the native dependencies from the [README](../README.md). Packages require a C compiler, `pkg-config`, `wayland-scanner` and the EGL, GBM, libdrm and Wayland development files. The [private provider](../vendor/README.md) builds offline from the bundled sources. A native Cargo build with the default features builds the same provider under its profile directory when these tools are present. Without them, Cargo warns and skips the optional EGL offload fallback. A headless build needs none of these additional tools.

The optional formats also use `dpkg-deb`, `mksquashfs` with Zstandard, or the `flatpak` CLI and its icon validator. On minimal Ubuntu 24.04 systems, install `librsvg2-common` so Flatpak can read the SVG icon. The packager works from the repository root and stages everything in a private temporary directory. It only publishes the files to the output directory after every requested package has built.

```sh
cargo fetch --locked --target x86_64-unknown-linux-gnu
python3 scripts/package-linux.py --deb
python3 scripts/test-packages.py dist
```

The [package check](../scripts/test-packages.py) extracts the selected formats, exercises each editor and compares the SHA-256 digest and executable permission of each common installed file. This covers the editor, optional helpers, example homes, manuals, sources and notices. Only the AppImage carries a separate licence for its wrapper. The script prints the installed editor digest so [hardware reports](testing.md#graphics-coverage) can be matched to the packaged binary.

To generate the separate [example pack](../scripts/package-examples.py), run `python3 scripts/package-examples.py --output dist` with FFmpeg and either supported encoder installed. This renders the example movie and panorama on CPU and takes several minutes. The builder enables video recovery. Rerun the same command after an interruption to recover completed frames. Allow about 240 MiB of temporary space for the movie in addition to the staged examples. It writes the unpacked examples under `dist/preview`, a ZIP and a checksum for that ZIP. Use a fresh output directory to keep previous examples.

Verify the separate ZIP and its matching preview folder with `python3 scripts/test-examples.py dist`. This uses Pillow, pypdf and ffprobe to check the media. It also replays both example edits in temporary copies and checks the resulting projects and stair routes. Tracing the nine printed floor plans requires MuPDF’s `mutool` or the packaged reader. Use `--binary` with the extracted tarball’s `bin/open-home3d` to test the latter.

The tarball is always built. The package test checks hashes, extracts into temporary locations, checks the launchers and notices, opens the included examples and exports an offline tour. For Flatpak it uses an isolated user installation without downloading dependencies. It separately exercises the extracted payload under the host loader. To test the actual sandbox, install the runtime and start the application using the instructions above.

### Include the offline plan reader

The Linux packages use a separate [plan reader](../crates/page-reader/src/main.rs) compiled with Rust 1.92 or newer. The editor and its fallback to MuPDF still build with Rust 1.89. This companion runs [Hayro](https://docs.rs/hayro/0.10.0/hayro/) for PDFs and [resvg](https://docs.rs/resvg/0.51.0/resvg/) for SVGs. It uses packaged fonts and disables image links in SVGs. For consistent results, embed the fonts in a PDF or convert the text to curves in a vector SVG.

```sh
reader=crates/page-reader/Cargo.toml
cargo fetch --manifest-path "$reader" --locked --target x86_64-unknown-linux-gnu
cargo test --manifest-path "$reader" --locked --offline
cargo build --manifest-path "$reader" --locked --offline --release
python3 scripts/package-linux.py --deb --sheet-reader crates/page-reader/target/release/oh3d-sheets
python3 scripts/test-packages.py dist
```

The editor locates the worker at `libexec/open-home3d/oh3d-sheets` within the installed prefix. It passes document bytes on standard input and receives a page count and a PNG up to 2,048 pixels on the long side. A new process handles each request with [Linux resource limits](https://man7.org/linux/man-pages/man2/getrlimit.2.html) of 20 CPU seconds, 1.5 GiB of address space and 48 MiB of file output. The original document stays in the project for future page changes. Input files are limited to 48 MiB. On failure, the editor keeps the previous tracing layer.

For development, run the following command at the repository root to place the companion alongside Cargo’s debug and release builds.

```sh
cargo build --manifest-path crates/page-reader/Cargo.toml --release --locked --target-dir target/pdf
```

The Assistant only uses this companion or the installed reader to sample a cited PDF. It passes a single page number and the PDF without inheriting the editor’s environment. The project saves the measured patch and the public source reference. Opening a saved home does not contact the supplier.

### Link against older system libraries

A build on a recent rolling distribution can require a much newer glibc than its users have. This x86-64 procedure uses Rust 1.92 or newer for the plan reader and stages libraries from the signed Debian 12 package index under `target/` for the final link. It needs `gpgv`, `debian-archive-keyring`, `dpkg-deb` and `curl`. No library is installed into the host. The generated Debian dependency uses the highest glibc symbol version in the resulting executable.

```sh
python3 scripts/bookworm-libs.py
cargo rustc --release --offline --locked -j2 -p open-home3d --bin open-home3d -- \
    -L native="$PWD/target/bookworm/links"

cargo fetch --locked --manifest-path crates/page-reader/Cargo.toml --target x86_64-unknown-linux-gnu
cargo rustc --release --offline --locked --manifest-path crates/page-reader/Cargo.toml --bin oh3d-sheets -- \
    -L native="$PWD/target/bookworm/links"

curl -fsSL --proto '=https' -o target/runtime-x86_64 \
    https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
CPPFLAGS="-isystem $PWD/target/bookworm/root/usr/include/x86_64-linux-gnu -isystem $PWD/target/bookworm/root/usr/include" \
LDFLAGS="-L$PWD/target/bookworm/links" \
python3 scripts/package-linux.py --binary target/release/open-home3d \
    --sheet-reader crates/page-reader/target/release/oh3d-sheets \
    --appimage target/runtime-x86_64 --flatpak --deb
python3 scripts/test-packages.py dist
```

The script verifies the SHA-256 digest of the pinned [AppImage runtime](https://github.com/AppImage/type2-runtime/releases/tag/20251108) before assembly. The runtime has a separate MIT notice. The AppDir structure follows the [AppImage reference](https://docs.appimage.org/reference/appdir.html). Flatpak uses the [Freedesktop 25.08 runtime](https://docs.flatpak.org/en/latest/first-build.html). When using `--binary`, provide a release build from the same checkout and lockfile. The packager checks its reported version and builds third-party notices from the locally cached Cargo sources.
