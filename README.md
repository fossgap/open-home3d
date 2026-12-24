# Open Home 3D

Draw a measured plan, furnish it and walk through the result on Linux. Open Home 3D starts with **Alder apartment**, a furnished home you can edit immediately. The plan and live 3D view share the same walls, openings and furniture. Design, save and share tours offline without an account. Optional chat connects to the model provider you choose.

![Open Home 3D showing the furniture library, measured plan and matching live cutaway of Alder apartment](docs/images/alder.png)

[Editing guide](docs/editing.md) · [What's new](CHANGELOG.md) · [Linux packages](docs/linux.md) · [Project format](docs/project-format.md) · [Assistant and MCP](docs/automation.md) · [Test results](docs/testing.md)

For a first edit, select a chair in the plan and press an arrow key to move it 10 mm. **Ctrl+Z** puts it back. Press **F1** to search the offline guide and keyboard shortcuts.

## Run on Linux

For a local 1.0 package, see [installation and file access](docs/linux.md#install-from-a-local-build). The extracted tarball runs directly from `bin/open-home3d`. The repository also builds Debian, AppImage and Flatpak packages.

To build from source, use Rust 1.89 or later, Cargo, a C toolchain, pkg-config, Wayland development files and a working Vulkan driver. For example, on Debian or Ubuntu with Rust already installed, install the following build and desktop libraries. Use the driver for your graphics card.

```sh
sudo apt install build-essential pkg-config python3 libwayland-dev libwayland-bin \
    libegl-dev libgbm-dev libdrm-dev libxkbcommon-dev \
    libxkbcommon-x11-0 libx11-dev libxi-dev libxrandr-dev libxcursor-dev libvulkan1
cargo build --release --locked -j2
./target/release/open-home3d
```

Run from the repository root. The first build downloads the locked crates. Subsequent builds can use `--offline` once the dependencies are cached. For machines with limited memory use `-j1`. The desktop targets Wayland and X11. The status bar shows the graphics backend and whether the adapter is a GPU or a CPU. Hover for driver details or click it to [choose a GPU](docs/linux.md#graphics). To try the OpenGL fallback, set `WGPU_BACKEND=gl` before the executable.

**Plan and movie tools** · The 1.0 packages read PDF and SVG plans offline. A source build can use MuPDF’s `mutool` or the [bundled reader](docs/linux.md#include-the-offline-plan-reader). MP4 export uses FFmpeg with libx264 or libaom-av1. PDF, SVG, PNG and HTML exports are built in. See [Linux distribution](docs/linux.md) for sandbox and driver details.

## Try the editor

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

To build from a plan, start a blank home with **Ctrl+N** and choose a model with image and tool support. Use the paperclip, drop an image on the chat, or paste it with **Ctrl+V**. Try “Build this plan. The top wall is 7.24 m long.” Check the inferred measurements before applying.

To [build custom furniture](docs/automation.md#build-custom-furniture), describe it or attach a photo. Try “Recreate this cabinet. It’s 30 cm wide. Match the black frame, curved pulls and wood grain.” Drag the close-up to turn it. Check the dimensions, parts and sampled textures in **Details**. Ask for changes such as “Open just the bottom drawer by 15 cm.” New pieces go into the project catalogue on approval by default.

Turn on **Live** to watch the plan and 3D view update together. **Stop** or **Esc** restores the previous design or preview. You can also start from a brief such as “Create a furnished two-bedroom apartment of 65 square metres”.

In Alder, try “Move the kitchen against the north wall and add an island”. The model can inspect the floor and use the placement solver to check door swings, aisles and access. Ask for a revision in the same chat. Check **Details** and both views, then choose **Apply** or **Discard**. **Ctrl+Z** undoes the accepted batch.

![Alder apartment with the chat, floor plan and 3D preview showing a revised sofa placement and colour](docs/images/assistant-preview.png)

*The [desktop test](scripts/test-desktop.py) uses a local test provider to move the sofa and change its colour. Both edits are waiting for approval.*

Click an attachment to zoom and pan before or after sending. **Chats** reopens past conversations saved locally on this device. **Delete chat** removes a conversation and its images. Chat history stays outside the project file.

Sending shares your conversation, the most recent attached image and requested project details with the provider. **Read only** allows design questions without editing. Clear **Enable editor tools** to keep project data out of requests. See [provider setup and privacy](docs/automation.md#connect-a-model) for credentials and compatible endpoints.

Editor tools are ready when you start chatting. For a separate MCP client, choose **Edit → External tools → Copy MCP connection settings** or run `open-home3d mcp PATH.oh3d` for one saved design. See [external clients](docs/automation.md#connect-to-a-live-window) and the [example client](examples/mcp_client.py).

## What you can do in 1.0

| Workflow | Features | What to check |
| --- | --- | --- |
| [Draw and build](docs/editing.md) | Straight and curved walls, sloped ceilings, floor openings, fitted doors and windows, straight, turning and spiral staircases, balconies and six roof profiles | Verify dimensions, landings and clearances. The program does not certify structural safety. |
| [Trace a scan](docs/editing.md#trace-a-blueprint) | Calibrated photos, drawings and PDF pages, perspective correction, diagonal walls, openings and swing detection | Review uncertain strokes and symbols before applying them. |
| [Furnish rooms](docs/editing.md#furnish-light-and-visit) | [204 models](docs/images/catalogue.png), editable cabinetry, 29 finishes, fitted trim, libraries, style presets and saved alternatives | Clearance checks use footprints and heights. Imported pieces can have irregular outlines. |
| [Reconstruct a piece](docs/editing.md#model-recesses-and-curved-surfaces) | Front, side and top masks, stereo pairs, depth maps, measured carving and smoothing | One silhouette gives an extrusion. Use more views or enter depth to describe hidden geometry. |
| [Visit and share](docs/editing.md#walk-between-floors-and-share-a-tour) | First- and third-person navigation, day and night, ray-traced stills, movies, WebGL 2 and software tours, optional WebXR | Headset mode requires a capable device and secure browser context. Check privacy and credits before sharing. |
| [Print and estimate](docs/editing.md#estimate-materials-and-furniture) | Scaled plans, elevations, sections, drawing sets, measured quantities, stock, labour, tax, expenses, supplier prices, budget comparisons and CSV | Enter exchange rates, check supplier offers and verify a measured span on paper. |
| [Move models between tools](docs/editing.md#import-and-export-models) | Import and export OBJ, DAE, 3DS, KMZ, self-contained glTF and GLB. Review scale and orientation before placement | Include referenced textures with the model. Animated rigs and procedural shaders can look different. |
| [Migrate a home](docs/reference.md) | Sweet Home 3D XML and legacy projects, embedded furniture, poses, surface assignments and local catalogues | Conversion is one-way. Read the import report, inspect unusual openings and keep the original file. |
| [Save and recover](docs/project-format.md) | Undo and redo, background recovery, earlier versions, atomic saves and change detection | Version 1.0 writes format 2. Open older files as copies before sharing with users of 0.1. |
| [Use Linux](docs/linux.md) | Wayland and X11, Vulkan and OpenGL, keyboard insertion, accessible object controls and four languages | Some technical messages remain in English. See [graphics tests](docs/testing.md#graphics-coverage) for tested drivers and remaining coverage. |

See the [implementation plan](docs/implementation.md), [workflow checks and benchmark results](docs/testing.md) and [original design brief](document.md). [REA](https://github.com/morluto/rea) was used to inspect the reference application and public example during development. The [interoperability notes](docs/reference.md) record the observations and migration differences.

## Development

```sh
cargo test --locked --workspace -j2
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

[home-model](crates/home/) owns the editable geometry, history, file formats, renderer and design commands. [The desktop](src/) uses Bevy, wgpu and egui. The [interface guide](DESIGN.md) describes the layout and interaction rules. [The offline viewer](viewer/) uses WebGL 2 with Rust WebAssembly navigation and a software rasterizer. The checked-in modules are ready for normal builds. Rebuild both with `scripts/build-viewer.sh` after installing the `wasm32-unknown-unknown` target and changing its Rust sources.

## Licence

Open Home 3D is free to use and its original code is [MIT licensed](LICENSE). The supplied furniture is generated by the application. The [Meadow panorama](assets/environments/NOTICE.md) by Sergej Majboroda is included under [CC0](https://polyhaven.com/en/license). [Lato](assets/fonts/LICENSE-Lato.txt) and the [Liberation fonts](assets/fonts/LICENSE-Liberation.txt) are bundled under the SIL Open Font License. Linux packages include dependency notices. Imported models, photos and textures keep their own terms. Review **Project → Embedded files & credits** before sharing a home or its exports.
