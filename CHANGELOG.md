# Open Home 3D release notes

## 1.3.0 · 29 December 2026

### Match colours and textures from product images

- Attach a close-up of a swatch to the Assistant, or enable [Web search](docs/automation.md#search-the-web) to find product images and PDF colour charts. A vision model locates the finish and the editor samples its colour and texture. An attached image works with search off.
- Compare sampled and estimated finishes in the preview. Hover over a swatch to enlarge it, check provisional matches and ask for adjustments before choosing **Apply**. **Inspect** shows the measured colour, label and source when available.
- The project embeds the textures so you can reopen and render it offline. Lighting, screen settings and the source image affect the result. Check a physical sample before ordering.

### Apply a list of finishes

- [Give the Assistant room names, products and dimensions](docs/automation.md#apply-a-product-schedule). Lay staggered planks at the specified size or tile the inside of a room with a different pattern on one wall. The plan and cost estimate use the same plank layout for joints and cuts.
- Refit a basin in place as an editable vanity. The cabinet and drawers can use a sampled finish while the bowls, taps and handles keep their own materials. The existing position and price are preserved.

### Rendering and compatibility

Fixed a crash that could occur when several render jobs started at once and checked for Vulkan devices.

Version 1.3 continues to save [format 2](docs/project-format.md#coordinates-and-identities). Version 1.2 can display the embedded textures, but saving there removes product references and plank layout details. Keep a separate copy when sharing with an older editor.

## 1.2.0 · 28 December 2026

### Check a product against your floor plan

- Turn on [Web search](docs/automation.md#search-the-web) above the Assistant message box. Ask for a manufacturer’s dimensions and check whether a piece fits. Use **Read only** for advice or review a proposed edit in plan and 3D before applying it.
- Open a numbered citation or a title under **Sources** to check the original page. Saved chats retain their links. Copying an answer or a whole chat includes the source URLs.
- Search starts off in new chats and when you reopen the app. It requires a compatible provider and may incur search fees. **Stop** cancels a lookup in progress.
- Use `--web-search` with `chat`, `consult` or `interpret` to allow a lookup for one command. The `chat` result includes a `sources` array.

Version 1.2 uses the same [project format](docs/project-format.md) as 1.1. Conversations and sources stay in local chat history, separate from the home file.

## 1.1.0 · 28 December 2026

### Build a home from several drawings

- [Attach up to four images](docs/automation.md#build-from-multiple-sheets) in one Assistant message. Combine a dimensioned floor plan, an electrical layout and a legend, even when the sheets use different scales or orientations.
- The Assistant can enlarge details, compare the draft with each sheet and fit adjoining rooms to printed areas and dimensions. It can revise a wall, opening or fitting while retaining the rest of the proposal.
- Review room areas, door swings, paths through the home, ceiling fixtures and lighting connections before applying the edits together. If the provider disconnects after a successful batch, **Continue** resumes the last checked preview.

### Technical plans and fittings

- Toggle the [technical overlay](docs/editing.md#technical-overlay) to show symbols, mounting heights, service lines and legend entries. Export the same plan with or without these details. Connections can follow fixtures as they move, and you can adjust bends independently.
- Count a terrace or balcony separately from the interior and exclude a service shaft from usable floor area. Fit cupboard doors without dividing a room. Set the door swing symbol independently of its position during a 3D visit.
- Imported doors keep their original swing arcs on printed plans. When tracing drawings, the editor distinguishes bathroom fixtures and dashed section guides from walls and doors more reliably.
- Choose tilt-and-turn windows, fixed lower panes and shutter controls. The library adds 16 items, including light points, outlets, an electrical cabinet, soffits, beams, guardrails and drainage fittings.

### Opening and sharing projects

Version 1.1 opens existing homes and continues to save [format 2](docs/project-format.md). Keep a separate copy for anyone still using 1.0. Older editors may omit new details when saving. Check inferred dimensions and ambiguous symbols against the original drawings before relying on them.

## 1.0.0 · 25 December 2026

### Budget and supplier prices

- **Costs & shopping list** opens on a project budget with an optional limit, overspending alerts, spending and the amount left to pay. Review measured quantities, track ownership and purchases, add expenses and compare named scenarios. Set the project currency using your own exchange rate.
- Save supplier names and product links. Request published prices from supported product pages or feeds, review offers and apply the ones you want. Export quantities, statuses, supplier details, spending and budget totals to CSV.
- **Find with AI** searches local stores for products still to buy. Choose a country, optional city and price range, then click **Search prices**. Search for entry-level, mid-range or premium products, or compare all three and pick a different range for each item. You can stop the search and review completed offers. Only selected prices are applied to the draft. Manual pricing remains available offline.

### Editor controls

- **Project** lists floors in elevation order. Use the pencil for a level’s settings and preview. Add a new floor or copy above the house, add a basement below it, or open a separate workspace for the blueprint.
- **Inspect** keeps the selection and **Actions** in view as you scroll. Choose a wall face, adjoining room, floor or ceiling before applying a finish or texture.
- **Export** groups walkthroughs, images and video, drawings, 3D models and project details. Check the floors included and the output before saving. Cancelling the file chooser returns to the settings.
- **File → Open templates** groups the four editable examples. **Open recent** remembers ten projects. **Floor plan picture** saves the plan exactly as displayed.
- **Ctrl+A** selects visible objects on the active floor. **H** hides the selection. **Edit → Show hidden** restores individual objects and **Shift+H** restores the whole floor.
- Drag a side handle to change only the width or depth of a piece of furniture. The opposite edge stays in place. Move, resize and rotate cursors follow the desktop theme, including when you move a selection in **Orbit**.
- Type part of a name in a file chooser to filter files and folders as you type.
- Ctrl-click furniture or Shift-click a range to insert multiple library pieces in one step.
- Hold Ctrl and drag on the plan to select with a rectangle. Choose Ctrl, Shift or Alt in **Edit → Preferences**. Drag right to enclose or left to include anything you cross.
- Change shared properties such as locks, colours, finishes and label formatting for the whole selection. Mixed values are marked and a batch edit takes one step to undo.
- **Text** offers searchable system fonts, four included typefaces, point size, bold, italic, underline, alignment, colour, background and rotation. Double-click to edit a label. Formatting follows the label into printed sheets and exports.
- Turn on **Rulers** beside **Grid** to read coordinates and track the pointer at any plan zoom.
- Click the graphics indicator in the status bar or open **Edit → Preferences → Graphics** to select a Vulkan adapter. Apply it to new renders immediately and restart when ready to switch the 3D view.
- Drag the visitor on the plan to move or turn in **Walk** and **Follow**. Set visitor height in the 3D toolbar or **Edit → Preferences**.

### Assistant and live previews

- [Assistant](docs/automation.md) connects to OpenAI, Ollama or another compatible provider. Ask questions, inspect tool activity and refine a preview in chat. Apply changes together or discard them.
- Chats and sent images are saved locally, separately from the home. Click an attachment to zoom and pan before sending or in a saved conversation.
- Attach a PNG, JPEG or WebP to chat with the paperclip, drag and drop, or paste. A vision model can turn a measured drawing into editable walls, rooms and openings.
- [Build custom furniture in chat](docs/automation.md#build-custom-furniture) from a description or photo. Review a rotating close-up, check material samples, refine individual components and reuse the approved piece in other projects.
- Watch checked assistant edits in the plan and 3D view with **Live**. Toggle it during a request or stop to restore the earlier preview.
- A single editor tool can build a furnished apartment with one to four bedrooms. Longer requests get more tool rounds, and **Continue** can resume a validated partial preview.
- Use session credentials or the Linux keyring. To use a local model, connect to a server such as Ollama. Flatpak permits network access for provider requests.
- Place furniture at a measured elevation or let the editor find the supporting surface. [Watch Assistant build Alder](https://github.com/fossgap/open-home3d/releases/download/v1.0.0/alder-assistant.mp4).
- Design plugins and external MCP sharing are under **Edit**. Chat has direct access to checked editor tools. The offline `suggest` command remains available for scripts.

### Before you open an existing home

Open Home 3D reads earlier `.oh3d` homes and upgrades them in memory. Saving writes [format 2](docs/project-format.md). Use **Save as** to keep an older copy if someone still uses 0.1. The older editor rejects format 2.

A [Sweet Home 3D conversion](docs/reference.md) always opens as a separate, unsaved home. The import report lists notices and any dimensions used in place of unsupported geometry. Review these before saving.

### Design and compare

- Start in the furnished Alder apartment with a plan and live 3D view side by side. Open the three-storey Rowan townhouse to explore stairs, roof forms and balconies.
- Edit fitted doors, windows, jambs, opening angles, wall finishes by room, baseboards, floor openings and sloping walls. Move a shared wall or duplicate connected rooms and their contents.
- Draw straight, quarter-turn, return or spiral staircases. Walk on suitable imported treads and check access in both directions with `check PROJECT --walk`.
- Press **F1** to search the guide and keyboard shortcuts in English, French, German or Spanish. Press **Esc** to return to the same selection. Backspace and arrow keys keep working in newly focused text fields when a Linux input method is enabled.
- Browse [204 built-in pieces](docs/images/catalogue.png), configure a cabinet bay by bay and place objects on worktops. Choose from 29 materials or load colour, normal, occlusion/roughness/metallic and emissive maps. Adjust scale, offset, gloss and metal content.
- Seat cushions, throw pillows and bedding have shaped edges. Repainting furniture preserves the finishes on feet, fittings, books and other details.
- Try **Ctrl+L** to save alternative arrangements in a room and **Ctrl+Shift+L** to preview a style or reference palette. Choose which colours and materials to keep.

### Bring in a drawing, photograph or model

- [Trace angled walls and fittings](docs/editing.md#trace-a-blueprint) from images, SVGs and PDF pages. Linux packages include an offline plan reader. Light lines on dark paper and transparent CAD drawings are detected automatically. Correct perspective, set the scale and review the inferred rooms and openings. If a first pass leaves aligned gaps, try **Find doors and windows** directly from the preview. The recognizer can exclude graduated scale bars.
- Use [photo modelling](docs/editing.md#model-recesses-and-curved-surfaces) with front, side and top masks, stereo photographs, a depth image or manual depth strokes. Original source images stay in the project.
- Import and export OBJ, DAE, 3DS, KMZ, glTF and GLB. Inspect a model in 3D, set its units and up axis and preserve measured proportions. Open Sweet Home 3D XML and legacy projects, and import local furniture and texture libraries. Export textured OBJ, DAE and 3DS bundles and multi-part KMZ files with optional location sharing.

### Visualise, estimate and share

- The OpenGL editor can present on NVIDIA Wayland and start on Mesa drivers without the optional cube-shadow lookup extension. On multi-GPU systems the editor respects your choice of rendering device. See [Linux graphics](docs/linux.md#graphics).
- The renderer supports CPU and Vulkan compute, directional sky lighting, two diffuse bounces, normal maps, soft lamp shadows, glass and reflections. Choose a [landscape or your own HDR panorama](docs/editing.md#set-the-view-through-the-windows) to see through the windows.
- [Adjust a saved viewpoint](docs/editing.md#edit-a-camera-path) by position, lens and direction. Reorder a tour, then preview stills, panoramas and individual video frames before exporting at full resolution.
- Turn on **Recovery** when exporting video to keep finished frames after a restart. The command-line equivalent is `render --resume`. MP4 export now works with AV1-only FFmpeg builds.
- Take a walkthrough into a browser as a single offline file with WebGL 2 and a WebAssembly software renderer. Change the tour language in **ⓘ** and use J, L, I and K to look around without a mouse. Capable secure browser contexts can enter WebXR.
- Prepare [drawing sets](docs/editing.md#print-plans-elevations-and-sections) with plans, four elevations, two sections and a graduated scale bar. Check estimated material quantities, pack sizes, edge cuts, labour and tax before exporting a CSV.
- Larger homes keep the lights in every room. Renders and tours find nearby lamps by position, including individual bulbs in imported fixtures.
- Dense walkthroughs can use a native-resolution path with simplified lighting. [Performance results](docs/testing.md#performance) identify backend, resolution, quality and adapter.

### Automate, access and recover

- The layout tools check working space and access routes when placing furniture.
- Preview commands from a JSON template, a restricted Rhai script or an MCP client. An opt-in local socket exposes the editor’s unsaved revision for review. Only the editor approves live proposals.
- Navigate individual objects with **F6**, reach the inspector with **F7** and insert measured geometry with **Ctrl+K**. The Linux accessibility tree exposes names, measurements and actions.
- Browse session edits and saved versions with **Ctrl+H**. Recovery saves run in the background with a local fallback for disconnected or read-only project destinations.

See [Linux installation](docs/linux.md) and the [verification report](docs/testing.md) for package formats, optional programs, observed results and hardware checks that remain open.

## 0.1.0

Initial Linux editor with measured floor plans, live 3D views, a 42-piece catalogue, project files, undo, local command previews, drawings and offline tours.
