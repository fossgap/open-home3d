<p align="center">
  <img src="packaging/linux/org.openhome3d.OpenHome3D.svg" alt="" width="108" height="108">
</p>

<h1 align="center">Open Home 3D</h1>

<p align="center">
  Draw a measured floor plan, furnish the rooms and walk through your home on Linux.
</p>

<p align="center">
  <a href="https://github.com/fossgap/open-home3d/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/fossgap/open-home3d?color=205cc2"></a>
  <a href="https://github.com/fossgap/open-home3d/actions/workflows/release-ci.yml"><img alt="Release CI" src="https://github.com/fossgap/open-home3d/actions/workflows/release-ci.yml/badge.svg"></a>
  <a href="https://github.com/fossgap/open-home3d/releases"><img alt="Release downloads" src="https://img.shields.io/github/downloads/fossgap/open-home3d/total"></a>
  <a href="docs/linux.md"><img alt="Linux x86-64" src="https://img.shields.io/badge/Linux-x86--64-182b45"></a>
  <a href="LICENSE"><img alt="MIT licence" src="https://img.shields.io/badge/license-MIT-28745c"></a>
</p>

<p align="center">
  <strong><a href="https://github.com/fossgap/open-home3d/releases/latest">Download for Linux</a></strong> ·
  <a href="https://github.com/fossgap/open-home3d/releases/latest/download/alder-assistant.mp4">Watch the demo</a> ·
  <a href="docs/editing.md">Editing guide</a> ·
  <a href="docs/automation.md">Assistant and MCP</a> ·
  <a href="CHANGELOG.md">What's new</a>
</p>

Move a wall in the plan and its doors move with it in 3D. Check a layout at eye level, price the materials and share an interactive tour that opens in a browser. Design, save and export offline without an account. The optional Assistant connects to the model provider you choose.

## Build with an AI Assistant

[![Live preview of Alder apartment taking shape in the floor plan and 3D view, from a blank home to three furnished rooms](docs/images/alder-assistant.webp)](https://github.com/fossgap/open-home3d/releases/latest/download/alder-assistant.mp4)

[**Full demo · 1 min 13 s · MP4**](https://github.com/fossgap/open-home3d/releases/latest/download/alder-assistant.mp4) · [Download the example homes and drawings](https://github.com/fossgap/open-home3d/releases/download/v1.3.0/Open-Home-3D-1.3.0-examples.zip)

Watch the walls, openings and 29 furnishings appear in the plan and 3D view. Compare the preview with the original, apply the entire design in one step and orbit the finished 47.88 m² apartment.

To try it, start a blank home with **Ctrl+N**, [connect a model](docs/automation.md#connect-a-model) with image and tool support, and open **Assistant**. Paste your plan, include a known dimension and leave **Live** enabled. Review the measurements before choosing **Apply**.

## Run on Linux

Choose one [1.3.0 release package](https://github.com/fossgap/open-home3d/releases/tag/v1.3.0) for x86-64. The native packages require glibc 2.35 or later.

| Package | Get started |
| --- | --- |
| [AppImage](https://github.com/fossgap/open-home3d/releases/download/v1.3.0/open-home3d-1.3.0-x86_64.AppImage) | Make the downloaded file executable and run it. |
| [Debian / Ubuntu](https://github.com/fossgap/open-home3d/releases/download/v1.3.0/open-home3d_1.3.0_amd64.deb) | Run `sudo apt install ./open-home3d_1.3.0_amd64.deb` in the download folder. |
| [Flatpak](https://github.com/fossgap/open-home3d/releases/download/v1.3.0/open-home3d-1.3.0-x86_64.flatpak) | Install the [Freedesktop 25.08 runtime and bundle](docs/linux.md#install-on-linux), then launch `org.openhome3d.OpenHome3D`. |
| [Portable tarball](https://github.com/fossgap/open-home3d/releases/download/v1.3.0/open-home3d-1.3.0-x86_64.tar.gz) | Extract the folder and run `bin/open-home3d` inside it. |

[SHA-256 checksums](https://github.com/fossgap/open-home3d/releases/download/v1.3.0/SHA256SUMS) · [Installation and file access](docs/linux.md#install-on-linux) · [Graphics settings](docs/linux.md#graphics)

### Build from source

To build from source, use Rust 1.89 or later, Cargo, a C toolchain, pkg-config, Wayland development files and a working Vulkan driver. For example, on Debian or Ubuntu with Rust already installed, install the following build and desktop libraries. Use the driver for your graphics card.

```sh
sudo apt install build-essential pkg-config python3 libwayland-dev libwayland-bin \
    libegl-dev libgbm-dev libdrm-dev libxkbcommon-dev \
    libxkbcommon-x11-0 libx11-dev libxi-dev libxrandr-dev libxcursor-dev libvulkan1
cargo build --release --locked -j2
./target/release/open-home3d
```

Run from the repository root. The first build downloads the locked crates. Subsequent builds can use `--offline` once the dependencies are cached. For machines with limited memory use `-j1`. The desktop targets Wayland and X11. The status bar shows the graphics backend and whether the adapter is a GPU or a CPU. Hover for driver details or click it to [choose a GPU](docs/linux.md#graphics). To try the OpenGL fallback, set `WGPU_BACKEND=gl` before the executable.

**Plan and movie tools** · The Linux packages read PDF and SVG plans offline. A source build can use MuPDF’s `mutool` or the [bundled reader](docs/linux.md#include-the-offline-plan-reader). To sample a colour chart in a public PDF with the Assistant, build the reader with Rust 1.92 or newer using `cargo build --manifest-path crates/page-reader/Cargo.toml --release --locked --target-dir target/pdf`. MP4 export uses FFmpeg with libx264 or libaom-av1. PDF, SVG, PNG and HTML exports are built in. See [Linux distribution](docs/linux.md) for sandbox and driver details.

## Try the editor

Open Home 3D starts with **Alder apartment**, a furnished home you can edit immediately. Select a chair in the plan and press an arrow key to move it 10 mm. **Ctrl+Z** puts it back. Press **F1** for the offline guide and keyboard shortcuts.

![The furniture library, measured floor plan and live 3D cutaway of Alder apartment](docs/images/alder.png)

1. Drag a chair from **Library** onto the plan or into 3D. Select it to adjust dimensions, angle, finish and price in **Inspect**. Use **Ctrl+F** to locate a named object on any floor.
2. Select a wall and choose a room under **Wall finish** to paint just the portion facing that room. Try moving the wall. Its fitted door moves with it.
3. Choose **Walk** for first person or **Follow** for third person. Drag the blue dot on the plan to move the visitor and the ring to turn. Set the visitor’s height under **Visitor**. You can also use WASD, ZQSD or the arrow keys to move. Choose **Orbit** and scroll to zoom back out.
4. Save with **Ctrl+S**. An `.oh3d` project carries its models, textures and source photos. **Ctrl+H** previews earlier edits and saved versions. After an interruption, reopen the project to review its recovery copy.

| Start with | Desktop | Command-line option |
| --- | --- | --- |
| Alder apartment, three furnished rooms | File → Open templates → Furnished example | No arguments |
| An empty drawing | File → New blank home | `--blank` |
| Two rooms sharing a 900 mm door | File → Open templates → Adjoining rooms | `--prototype` |
| Willow house, stairs and four saved viewpoints | File → Open templates → Two-storey house | `--duplex` |
| Rowan townhouse with two staircases, a balcony and a roof | File → Open templates → Three-storey house | `--townhouse` |
| An existing project | File → Open or Open recent | A path ending in `.oh3d` or `.sh3d` |

Use **Ctrl+A** to select all visible objects on the current floor. **H** hides a selection. **Edit → Show hidden** restores individual objects and **Shift+H** restores all on this floor. **File → Floor plan picture** saves the visible plan as a PNG at screen resolution. Turn on **Rulers** beside **Grid** for coordinates. Press **T** to add [formatted labels](docs/editing.md#add-a-label) to the plan.

Follow the [two-room exercise](docs/editing.md#draw-two-rooms-with-a-shared-door) to draw clear internal room sizes, move the partition 250 mm and print at 1:50. Use **Project → Levels** to switch floors or add one from a template. Click the pencil next to a floor to edit its name, elevation, slab and ceiling. The eye and lock beside each layer control visibility and editing separately. **Edit → Preferences** offers English, French, German and Spanish, larger controls and stronger contrast. **Ctrl+K** opens [measured entry](docs/editing.md#keyboard-and-view-controls) for furniture, walls, rooms, openings, floors and annotations. **F6** moves through objects on the active floor.

## Share a home

Choose **Export → Walkthrough → Save walkthrough**. Send the resulting HTML file to a recipient who can open it directly in Firefox or Chromium. It embeds the model, materials, viewer, navigation module and credits. Recipients can use **ⓘ** to choose English, French, German or Spanish. There is no server to run. The default shares one floor. Choose **Include all levels** to share the building, switch floors or use connecting stairs. See [tour controls and privacy](docs/editing.md#walk-between-floors-and-share-a-tour).

For a still, panorama or MP4, open **Export → Images and video**. Turn on **Include all levels** to see through connecting stairwells. A saved viewpoint keeps its position on its own floor. Render with automatic device selection, Vulkan compute or the CPU. The [lighting controls](docs/editing.md#set-the-view-through-the-windows) include your own 360° panorama, date, location and time.

In **Export → Drawings**, choose a scaled sheet or a picture of the plan as it appears on screen. **3D model** offers six formats and texture options. **Project details** saves a shopping list as CSV or the design data as JSON. [See the export guide](docs/editing.md#export-while-you-edit).

**Project → Costs & shopping list** brings measured materials, furniture and extra expenses into one budget. Set a target, choose a currency, track purchases and compare scenarios for the same plan. Enter prices by hand and calculate totals offline, or check linked product pages and feeds. [Follow the budget guide](docs/editing.md#estimate-materials-and-furniture).

**Supplier prices → Find with AI** can [look up local offers](docs/editing.md#find-local-prices-with-ai) without entering product links. Check the suggested country, optionally add a city, and choose a web-capable Assistant model. Pick **Entry-level**, **Mid-range** (the default) or **Premium**. **Compare all** lets you mix ranges across products. Click **Search prices** to start, then review and apply only the offers you want.

The same exports work from a terminal. Try this in a fresh temporary directory from the project root.

```sh
app=./target/release/open-home3d
demo=$(mktemp -d)
"$app" example "$demo/Willow.oh3d" --duplex
"$app" check "$demo/Willow.oh3d"
"$app" export "$demo/Willow.oh3d" "$demo/tour.html" --all
"$app" export "$demo/Willow.oh3d" "$demo/upstairs.pdf" --level 2 --scale 50
"$app" export "$demo/Willow.oh3d" "$demo/house.glb" --all
"$app" export "$demo/Willow.oh3d" "$demo/drawings.pdf" --all --view set --fit --paper a3
"$app" render "$demo/Willow.oh3d" "$demo/lounge.png" --shot 1 --all --width 1280 --samples 8
printf 'Files saved in %s\n' "$demo"
```

The CLI refuses to replace an existing output unless given `--force`. Run `open-home3d --help` for flags and formats. Build a headless version with `cargo build --release --locked --no-default-features -p open-home3d`. It supports the file, rendering and automation commands without a display or graphics adapter. Add `--features gpu` to include Vulkan in a headless build.

![Willow house lounge with a sunlit sofa, oak flooring, a reading lamp and the staircase](docs/images/willow.png)

*Willow house, first saved viewpoint. The built-in CPU renderer produced this image at 1440 × 810 with 32 samples per pixel.*

## Assistant and automation

Open **Assistant**, choose **OpenAI**, **Ollama** or **Custom**, and select a model that supports tools. The editor connects directly to the provider you choose. To keep inference local, use a local model served by Ollama. The app does not download weights or run an inference process.

With a compatible model, enable [**Web search**](docs/automation.md#search-the-web) and ask “Look up the manufacturer’s dimensions for the 80 cm wide IKEA BILLY bookcase. Would it fit beside the bedroom window?” Open the numbered sources to check the measurements. You can ask for a preview or keep **Read only** on for advice.

To [apply a list of finishes](docs/automation.md#apply-a-product-schedule), open the existing home, turn off **Read only** and paste the product references, room names and any known dimensions. The Assistant can check technical drawings, lay measured planks, tile individual wall faces and refit a vanity in place. With a vision model, attach a swatch or enable **Web search** to match a published finish. The model locates the material and the editor samples its colour and texture. **Inspect** shows the measured colour and available source. Review provisional matches and the layout in plan and 3D before applying the changes. Use version 1.3 or later to retain the [product details](docs/project-format.md#coordinates-and-identities) when saving.

To build from a plan, start a blank home with **Ctrl+N** and choose a model with image and tool support. Use the paperclip, drop an image on the chat, or paste it with **Ctrl+V**. Try “Build this plan. The top wall is 7.24 m long.”

You can [combine up to four drawings](docs/automation.md#build-from-multiple-sheets) in one request. For example, attach a dimensioned plan and an electrical layout together. Ask the Assistant to keep terrace areas separate, place fixed equipment and trace the marked connections. Use the [technical overlay](docs/editing.md#technical-overlay) to check symbols and mounting heights. Review the measured spans and room areas before applying. If the connection drops after a checked batch, choose **Continue** to resume the preview.

To [build custom furniture](docs/automation.md#build-custom-furniture), describe it or attach a photo. Try “Recreate this cabinet. It’s 30 cm wide. Match the black frame, curved pulls and wood grain.” Drag the close-up to turn it. Check the dimensions, parts and sampled textures in **Details**. Ask for changes such as “Open just the bottom drawer by 15 cm.” New pieces go into the project catalogue on approval by default.

Turn on **Live** to watch the plan and 3D view update together. **Stop** or **Esc** restores the previous design or preview. You can also start from a brief such as “Create a furnished two-bedroom apartment of 65 square metres”.

In Alder, try “Move the kitchen against the north wall and add an island”. The model can inspect the floor and use the placement solver to check door swings, aisles and access. Ask for a revision in the same chat. Check **Details** and both views, then choose **Apply** or **Discard**. **Ctrl+Z** undoes the accepted batch.

![Alder apartment with the chat, floor plan and 3D preview showing a revised sofa placement and colour](docs/images/assistant-preview.png)

*The sofa’s new position and colour are waiting for approval.*

Click an attachment to zoom and pan before or after sending. **Chats** reopens past conversations saved locally on this device. **Delete chat** removes a conversation and its images. Chat history stays outside the project file.

Sending shares your conversation, the most recent set of attached images and requested project details with the provider. **Read only** allows design questions without editing. Clear **Enable editor tools** to keep project data out of requests. See [provider setup and privacy](docs/automation.md#connect-a-model) for credentials and compatible endpoints.

Editor tools are ready when you start chatting. For a separate MCP client, choose **Edit → External tools → Copy MCP connection settings** or run `open-home3d mcp PATH.oh3d` for one saved design. See [external clients](docs/automation.md#connect-to-a-live-window) and the [example client](examples/mcp_client.py).

## What you can do in 1.3

| Workflow | Features | What to check |
| --- | --- | --- |
| [Draw and build](docs/editing.md) | Straight and curved walls, sloped ceilings, floor openings, fitted doors and windows, straight, turning and spiral staircases, balconies and six roof profiles | Verify dimensions, landings and clearances. The program does not certify structural safety. |
| [Trace a scan](docs/editing.md#trace-a-blueprint) | Calibrated photos, drawings and PDF pages, perspective correction, diagonal walls, openings and swing detection | Review uncertain strokes and symbols before applying them. |
| [Draw a technical plan](docs/editing.md#technical-overlay) | Fixture symbols, mounting heights, labelled connections, separate terrace areas and printed legends | Check measured spans, door swings and symbols against the original sheets. |
| [Furnish rooms](docs/editing.md#furnish-light-and-visit) | [Furniture catalogue](docs/images/catalogue.png), editable cabinetry, 29 finishes, fitted trim, libraries, style presets and saved alternatives | Clearance checks use footprints and heights. Imported pieces can have irregular outlines. |
| [Check a product online](docs/automation.md#search-the-web) | Ask the Assistant to look up dimensions, open the sources and preview how the piece fits | Web search is optional. Choose a provider that supports search and verify measurements before applying an edit. |
| [Match finishes](docs/automation.md#apply-a-product-schedule) | Sample a swatch from a photo or catalogue, lay measured boards, tile a wall or refit a vanity | Check provisional matches, pattern direction and scale. Lighting affects the colour you see. |
| [Reconstruct a piece](docs/editing.md#model-recesses-and-curved-surfaces) | Front, side and top masks, stereo pairs, depth maps, measured carving and smoothing | One silhouette gives an extrusion. Use more views or enter depth to describe hidden geometry. |
| [Visit and share](docs/editing.md#walk-between-floors-and-share-a-tour) | First- and third-person navigation, day and night, ray-traced stills, movies, WebGL 2 and software tours, optional WebXR | Headset mode requires a capable device and secure browser context. Check privacy and credits before sharing. |
| [Print and estimate](docs/editing.md#estimate-materials-and-furniture) | Scaled plans, elevations, sections, drawing sets, measured quantities, stock, labour, tax, expenses, supplier prices, budget comparisons and CSV | Enter exchange rates, check supplier offers and verify a measured span on paper. |
| [Move models between tools](docs/editing.md#import-and-export-models) | Import and export OBJ, DAE, 3DS, KMZ, self-contained glTF and GLB. Review scale and orientation before placement | Include referenced textures with the model. Animated rigs and procedural shaders can look different. |
| [Migrate a home](docs/reference.md) | Sweet Home 3D XML and legacy projects, embedded furniture, poses, surface assignments and local catalogues | Conversion is one-way. Read the import report, inspect unusual openings and keep the original file. |
| [Save and recover](docs/project-format.md) | Undo and redo, background recovery, earlier versions, atomic saves and change detection | Version 1.3 saves format 2. Keep a separate copy when sharing with someone who uses an older editor. |
| [Use Linux](docs/linux.md) | Wayland and X11, Vulkan and OpenGL, keyboard insertion, accessible object controls and four languages | Some technical messages remain in English. See [graphics tests](docs/testing.md#graphics-coverage) for tested drivers and remaining coverage. |

See the [implementation plan](docs/implementation.md), [workflow checks and benchmark results](docs/testing.md) and [original design brief](document.md). [REA](https://github.com/morluto/rea) was used to inspect the reference application and public example during development. The [interoperability notes](docs/reference.md) record the observations and migration differences.

## Development

[Project format](docs/project-format.md) · [Test results](docs/testing.md) · [Release workflow](https://github.com/fossgap/open-home3d/actions/workflows/release-ci.yml) · [Build the packages](docs/linux.md#build-the-packages)

```sh
cargo test --locked --workspace -j2
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

[home-model](crates/home/) owns the editable geometry, history, file formats, renderer and design commands. [The desktop](src/) uses Bevy, wgpu and egui. The [interface guide](DESIGN.md) describes the layout and interaction rules. [The offline viewer](viewer/) uses WebGL 2 with Rust WebAssembly navigation and a software rasterizer. The checked-in modules are ready for normal builds. Rebuild both with `scripts/build-viewer.sh` after installing the `wasm32-unknown-unknown` target and changing its Rust sources.

## Licence

Open Home 3D is free to use and its original code is [MIT licensed](LICENSE). The supplied furniture is generated by the application. The [Meadow panorama](assets/environments/NOTICE.md) by Sergej Majboroda is included under [CC0](https://polyhaven.com/en/license). [Lato](assets/fonts/LICENSE-Lato.txt) and the [Liberation fonts](assets/fonts/LICENSE-Liberation.txt) are bundled under the SIL Open Font License. Linux packages include dependency notices. Imported models, photos and textures keep their own terms. Review **Project → Embedded files & credits** before sharing a home or its exports.
