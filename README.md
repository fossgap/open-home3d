# Open Home 3D

Draw a measured plan, furnish it and walk through the result on Linux. Open Home 3D starts with **Alder apartment**, a furnished home you can edit immediately. The plan and live 3D view share the same walls, openings and furniture. The editor, local assistant, project files and exported tours work offline without an account.

![Open Home 3D showing the furniture library, measured plan and matching live cutaway of Alder apartment](docs/images/alder.png)

[Editing guide](docs/editing.md) · [Linux packages](docs/linux.md) · [Project format](docs/project-format.md) · [Assistant and MCP](docs/automation.md) · [Test results](docs/testing.md)

## Run on Linux

For a local package, see [installation and file access](docs/linux.md#install-from-a-local-build). The extracted tarball runs directly from `bin/open-home3d`. The repository also builds Debian, AppImage and Flatpak packages.

To build from source, use Rust 1.89 or later, Cargo, a C toolchain, pkg-config, Wayland development files and a working Vulkan driver. For example, on Debian or Ubuntu with Rust already installed, install the following build and desktop libraries. Use the driver for your graphics card.

```sh
sudo apt install build-essential pkg-config libwayland-dev libxkbcommon-dev \
    libxkbcommon-x11-0 libx11-dev libxi-dev libxrandr-dev libxcursor-dev libvulkan1
cargo build --release --locked -j2
./target/release/open-home3d
```

Run from the repository root. The first build downloads the locked crates. Subsequent builds can use `--offline` once the dependencies are cached. For machines with limited memory use `-j1`. The desktop targets Wayland and X11. The status bar shows the graphics backend and whether the adapter is a GPU or a CPU. Hover for driver details. To try the OpenGL fallback, set `WGPU_BACKEND=gl` before the executable.

**Optional tools** include MuPDF’s `mutool` for PDF and SVG blueprint import and FFmpeg with libx264 for MP4. PDF, SVG, PNG and HTML exports are built in. See [Linux distribution](docs/linux.md) for sandbox and driver details.

## Try the editor

1. Drag a chair from **Library** onto the plan or into 3D. Select it to adjust dimensions, angle, finish and price in **Inspect**. Use **Ctrl+F** to locate a named object on any floor.
2. Select a wall and change **Left** or **Right** under **Wall finish**. The plan marks which room faces each side. Try moving the wall. Its fitted door moves with it.
3. Choose **Walk** for first person or **Follow** for third person. Drag to turn and use WASD, ZQSD or the arrow keys to move. Choose **Orbit** and scroll to zoom back out.
4. Save with **Ctrl+S**. An `.oh3d` project carries its model and texture files. **File → Project history** opens earlier saves. After an interruption, reopen the project to review its recovery copy.

| Start with | Desktop | Command-line option |
| --- | --- | --- |
| Alder apartment, three furnished rooms | File → Furnished example | No arguments |
| An empty drawing | File → New blank home | `--blank` |
| Two rooms sharing a 900 mm door | File → Adjoining rooms | `--prototype` |
| Willow house, stairs and four saved viewpoints | File → Two-storey house | `--duplex` |
| An existing project | File → Open | A path ending in `.oh3d` or `.sh3d` |

Follow the [two-room exercise](docs/editing.md#draw-two-rooms-with-a-shared-door) to draw clear internal room sizes, move the partition 250 mm and print at 1:50. Use **Project** for floors, layers and reusable templates. **Edit → Preferences** includes English and French, larger controls and stronger contrast.

## Share a home

Choose **Export → Save walkthrough**. Send the resulting HTML file to a recipient who can open it directly in Firefox or Chromium. It embeds the model, materials, viewer, navigation module and credits. There is no server to run. The default shares one floor. Choose **Include all levels** to share the building, switch floors or use connecting stairs. See [tour controls and privacy](docs/editing.md#walk-between-floors-and-share-a-tour).

For a still, panorama or MP4, open **Export → Still image / Panorama / Video**. Turn on **Include all levels** to see through connecting stairwells. A saved viewpoint keeps its position on its own floor.

The same exports work from a terminal. Try this in a fresh temporary directory from the project root.

```sh
app=./target/release/open-home3d
demo=$(mktemp -d)
"$app" example "$demo/Willow.oh3d" --duplex
"$app" check "$demo/Willow.oh3d"
"$app" export "$demo/Willow.oh3d" "$demo/tour.html" --all
"$app" export "$demo/Willow.oh3d" "$demo/upstairs.pdf" --level 2 --scale 50
"$app" export "$demo/Willow.oh3d" "$demo/house.glb" --all
"$app" render "$demo/Willow.oh3d" "$demo/lounge.png" --shot 1 --all --width 1280 --samples 8
printf 'Files saved in %s\n' "$demo"
```

The CLI refuses to replace an existing output unless given `--force`. Run `open-home3d --help` for flags and formats. Build a headless version with `cargo build --release --locked --no-default-features -p open-home3d`. It supports the file, rendering and automation commands without a display or graphics adapter.

![Willow house lounge with a sunlit sofa, oak flooring, a reading lamp and the staircase](docs/images/willow.png)

*Willow house, first saved viewpoint. The built-in CPU renderer produced this image at 1440 × 810 with 32 samples per pixel.*

## Assistant and automation

In **Assistant**, try “Add a plant to the bedroom” or “Apply Scandinavian style”. Inspect the proposal in both views, correct the commands if needed, then apply it as one undoable edit. **Compare layouts** shows the original room and up to five alternatives. Hover over a layout to see its furnishings and price. The local English intent classifier and placement search have a limited vocabulary.

`open-home3d mcp PATH.oh3d` starts a stdio Model Context Protocol server scoped to one saved home. An agent can inspect the home, preview commands and submit an edit for review. The editor accepts or rejects a proposal. Editing a changed revision requires a fresh preview. The [automation guide](docs/automation.md) includes the command schema, a [sample client](examples/mcp_client.py), parameterised [JSON plugins](examples/plugins/) and the privacy boundary for external clients.

## Scope of this release

| Workflow | Available in 0.1 | Limits to keep in mind |
| --- | --- | --- |
| Architecture | Snapping, clear dimensions, automatic rooms, curves, sloped ceilings, custom floors, openings, basements, stairs, roofs and balconies | Tracing targets horizontal and vertical strokes. Check inferred openings and thicknesses in the [preview](docs/editing.md#trace-a-blueprint). |
| Interiors | Search, drag, resize, group, lock, align, copy between projects, custom catalogues, textures, lighting, clearance warnings and shopping estimates | Costs use entered rates and prices. Collision checks approximate items by footprints and height. |
| Custom furniture | Calibrate and correct a photo outline, enter depth, import GLB, self-contained glTF, OBJ or an OBJ/MTL ZIP | A single photo produces a textured extrusion. Unseen surfaces require manual modelling. |
| Visualisation | Bevy PBR, date and location daylight, lamps, cutaway, walk, follow, offline HTML, ray-traced stills, panoramas and MP4 paths | Still and video rendering use the CPU. The browser has a simpler Canvas fallback. VR is outside this release. |
| Drawings and models | Paper preview, plans, elevation and section in PDF, SVG or PNG, GLB, glTF and OBJ export | The elevation is south-facing. OBJ export uses vertex colours. Use GLB for embedded textures. |
| Migration | [Sweet Home 3D XML import](docs/reference.md), dimensions, background, materials, lights and viewpoints | One-way conversion. A `Home.xml` entry is required. Review fitted openings and any substitute meshes. |
| Project safety | Session undo and redo, validated atomic saves, recovery journals, version history and stale-save detection | History consumes memory and storage. Keep independent backups. |
| Linux and accessibility | Wayland and X11, Vulkan and OpenGL, keyboard shortcuts, AccessKit, interface scaling, contrast and French UI | Some diagnostic text remains in English. Physical GPU performance across Intel, AMD and NVIDIA remains unverified. |

See the [implementation plan](docs/implementation.md), [workflow checks and benchmark results](docs/testing.md) and [original design brief](document.md). [REA](https://github.com/morluto/rea) was used to inspect the reference application and public example during development. The [interoperability notes](docs/reference.md) record the observations and migration differences.

## Development

```sh
cargo test --locked --workspace -j2
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo fmt --all -- --check
```

[home-model](crates/home/) owns the editable geometry, history, file formats, renderer and design commands. [The desktop](src/) uses Bevy, wgpu and egui. The [interface guide](DESIGN.md) describes the layout and interaction rules. [The offline viewer](viewer/) uses WebGL 2 and a small Rust WebAssembly navigation module. The checked-in module is ready for normal builds. Rebuild it with `scripts/build-viewer.sh` after installing the `wasm32-unknown-unknown` target and changing its Rust sources.

## Licence

Open Home 3D is free to use and its original code is [MIT licensed](LICENSE). The supplied furniture is generated by the application. Lato is bundled under the [SIL Open Font License](assets/fonts/LICENSE-Lato.txt). Linux packages include dependency notices. Imported models, photos and textures keep their own terms. Review **Project → Embedded files & credits** before sharing a home or its exports.
