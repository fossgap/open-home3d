# Open Home 3D design

## Planned features

### Architectural design

- Import existing floor plans from images and PDFs.
- Automatic floor plan recognition and conversion into editable walls.
- Precise measurements, snapping, alignment and angle constraints.
- Metric and imperial units.
- Automatic room detection and surface calculation.
- Multiple floors, basements, staircases, roofs and balconies.
- Doors and windows that automatically create wall openings.
- Curved walls, sloped ceilings and custom room shapes.
- Electrical outlets, switches and plumbing fixtures.

### Interior design

- Searchable furniture and decoration catalogue.
- Drag-and-drop placement with collision detection.
- Custom furniture dimensions and parametric furniture modelling.
- Material and texture library.
- Furniture grouping, locking, duplication and alignment.
- Clearance warnings, such as a door hitting a sofa.
- Multiple design variations for the same room.
- Shopping lists and estimated renovation costs.

### Rendering and visualization

- Physically based rendering (PBR).
- Realistic lighting, shadows, reflections and transparency.
- Sun position based on location, date and time.
- Day/night simulation.
- Automatic wall hiding when navigating.
- First-person walkthrough and orbital camera.
- Photorealistic image rendering.
- Video walkthroughs and 360° panoramas.
- Interactive HTML export that recipients can explore without installing the application.
- Optional VR support.

### Project management

- Unlimited undo/redo.
- Autosave and crash recovery.
- Project version history.
- Portable, documented project format.
- Offline operation without mandatory registration.
- Sweet Home 3D .sh3d import for migration.
- GLB, glTF, OBJ, SVG, PDF and image import/export where applicable.
- Plugin system and scripting API.
- Internationalization and accessibility.

Use the [Sweet Home 3D feature list](https://www.sweethome3d.com/features/) and [user guide](https://www.sweethome3d.com/users-guide/) as the reference for feature parity. Track each workflow against an example project, a test and any known differences. Include simultaneous 2D and 3D editing, blueprint imports, sunlight simulation and photorealistic rendering.

## Features that could differentiate Open Home 3D

| Feature | Example |
| --- | --- |
| AI floor plan recognition | Upload an apartment listing and generate an editable home |
| Photo-to-furniture | Photograph your existing sofa and generate an approximate 3D model |
| Intelligent placement | Automatically arrange furniture while preserving circulation space |
| Design alternatives | Generate and compare five living room configurations |
| Natural language editing | “Move the kitchen against the north wall and add an island” |
| Renovation estimator | Calculate paint, flooring, tiles and furniture costs |
| Parametric furniture | Generate a wardrobe from dimensions and compartment preferences |
| Style transfer | Apply Scandinavian, industrial or minimalist styling |
| Interactive sharing | Export a home as a standalone interactive experience |
| MCP integration | Allow external AI agents to inspect and modify projects |

Photo-to-3D generation should include dimension calibration and manual corrections. A single photograph cannot reliably establish an object's complete geometry and real-world dimensions.

## What's missing?

### Editing and output

- **Shared design model** — Give levels, walls, openings, rooms and furniture stable IDs. Use one model for the 2D plan, 3D view, exports, AI and MCP. A door stays attached to its wall when the wall moves.
- **Geometry and precision** — Define wall joins, intersections, room splits and merges. Store lengths in millimetres, convert units for display and distinguish inside faces, outside faces and centrelines. Specify tolerances for snapping and for closing small gaps.
- **Productivity** — Add layers with visibility and locking, keyboard shortcuts, reusable room templates and copy/paste between projects. Copy the required textures and models with each object.
- **Plans for printing** — Add room labels, dimension lines, annotations, a north arrow, elevations and cross-sections. Provide a print preview with paper size, orientation and drawing scale.
- **Furniture and materials** — Support custom catalogues. Record real dimensions, pivot points, source, licence and attribution for each asset. Optimise meshes and textures automatically while preserving the original files.

### Reliability, privacy and distribution

- **Project recovery** — Save to a temporary file, validate it and atomically replace the previous save. Keep an autosave journal. Test interrupted writes, full disks, corrupted archives and missing assets. Migrate older formats on a copy.
- **AI and agent access** — Offer local inference and require opt-in before sending plans or photos to a remote provider. Limit Model Context Protocol (MCP) tools to the active project. Preview proposed edits, allow corrections and apply accepted changes as one undoable operation.
- **Linux support** — Test Wayland and X11 on Intel, AMD and NVIDIA graphics. Evaluate Flatpak and AppImage builds for installation, file access, GPU acceleration and offline use.
- **Licensing and offline use** — Choose the application licence and identify which features will be free. Keep core editing, saving and viewing available offline without an account. Check redistribution rights and include required asset credits in shared projects and exports.
- **Testing and performance** — Cover geometry, command history, file migrations, visual regressions and complete editing workflows. Measure startup time, memory, frame rate and input latency on named hardware. Establish supported project sizes from the [prototype checks](#prototype-checks).

## Native Rust tech stack

The proposed desktop editor uses Rust throughout the application. Keep the design model in a Rust crate that can run without a window or GPU. This lets the editor, tests and automation share the same rules for geometry and undo.

| Component | Proposed technology | Responsibility |
| --- | --- | --- |
| Desktop engine | [Bevy](https://bevy.org/) | Manage windows, input, scene updates and synchronized 2D and 3D views. |
| GPU access | [wgpu](https://docs.rs/wgpu/) through Bevy | Target Vulkan on Linux. Test OpenGL as a fallback and report which backend is active. |
| Editor UI | [egui](https://docs.rs/egui/) with [bevy_egui](https://docs.rs/bevy_egui/) | Build the catalogue, property inspector, toolbars, dialogs and keyboard controls. |
| 2D floor plan | Custom vector editor using Bevy | Draw walls, dimensions and handles. Use the same geometry for hit testing, snapping and scaled vector output. |
| 3D view | [Bevy PBR](https://bevy.org/examples/3d-rendering/pbr/) and glTF/GLB assets | Generate wall and floor meshes, cut openings, apply materials and support orbit and walkthrough cameras. |
| Geometry and maths | [geo](https://docs.rs/geo/), [geo-types](https://docs.rs/geo-types/), [glam](https://docs.rs/glam/) and custom wall rules | Compute polygons, room areas, intersections and transforms. Keep full precision until rendering. |
| Collision and clearance | [Parry](https://parry.rs/) | Check furniture placement, door swings and walking clearance. |
| Parallel processing | [Rayon](https://docs.rs/rayon/) | Process independent geometry and asset jobs on desktop, keeping interaction responsive. |
| Portable project | [Serde](https://serde.rs/), [serde_json](https://docs.rs/serde_json/) and [zip](https://docs.rs/zip/) | Package a versioned JSON design, asset manifest, GLB models and textures in a ZIP archive. |
| Local catalogue | SQLite via [rusqlite](https://docs.rs/rusqlite/) | Index furniture and materials. A saved project must reopen on a machine without the original catalogue. |
| HTML viewer | [Bevy compiled to WebAssembly](https://bevy.org/examples/) | Share read-only rendering code. Target WebGL 2 first and evaluate WebGPU separately. |
| Optional AI | ONNX Runtime via [ort](https://docs.rs/ort/) or an external provider | Run compatible models locally or use an explicitly enabled remote service. |
| Agent integration | [Rust MCP SDK (rmcp)](https://docs.rs/rmcp/) | Expose project queries and validated design commands to agents. |
| Tests and benchmarks | [cargo test](https://doc.rust-lang.org/cargo/commands/cargo-test.html), [proptest](https://docs.rs/proptest/) and [Criterion](https://docs.rs/criterion/) | Test workflows, generate geometry edge cases and benchmark core operations. |

### How an edit works

1. A user drags a wall or an agent proposes a move. Both submit the same command with the wall ID and displacement.
2. The core validates joins and openings, updates affected rooms and records one undo step. If a door would no longer fit, explain the conflict and preserve the last valid design.
3. Bevy redraws the affected plan elements and rebuilds their 3D meshes. Save the editable wall and door relationships so the meshes can be regenerated after reopening.

### Prototype checks

These are proposed acceptance criteria. Record the hardware, graphics driver, active backend, resolution and scene complexity with each result.

- **Editing accuracy** — Draw adjoining rooms with clear internal dimensions of 4 × 3 m and 3 × 3 m. Add a 900 mm door to the shared wall. Move the wall 250 mm towards the smaller room. The areas should change from 12 and 9 m² to 12.75 and 8.25 m², excluding the threshold. Verify the doorway in both views, undo, redo, save and reopen.
- **Print accuracy** — Export the plan at 1:50. The unchanged 3 m depth should measure 60 mm in the PDF at actual size.
- **Desktop performance** — On a reference Linux laptop with integrated graphics, aim for 60 FPS with a minimum of 30 FPS during a 1080p walkthrough with 200 furniture items. Aim for visible drag feedback within 50 ms for 95% of inputs. Repeat with 1,000 items as a stress test and record startup time, RAM and GPU memory use.
- **Offline sharing** — Embed the read-only viewer, WebAssembly module, browser loader and required assets in one HTML file. Open it directly in Firefox and Chromium with networking disabled. Verify that the recipient can walk through the door without installing the editor or running a local server.
