# Chat, design tools and MCP

## Connect a model

Open **Assistant** in the top bar. Choose a provider, type the model ID or use **List models**, then choose **Use model**. Model discovery is optional. Some providers allow requests to a known model but do not expose a list.

| Provider | What to enter |
| --- | --- |
| OpenAI | Enter an API key and a model available to your API project. For example, `gpt-6-astra` supports tool use with reasoning through [Responses](https://developers.openai.com/api/docs/guides/migrate-to-responses/). |
| Ollama | Start Ollama separately and select an installed model that supports tools. The preset uses [Ollama’s compatibility endpoint](https://docs.ollama.com/api/openai-compatibility) at `http://localhost:11434/v1`. Choose a local model if you want inference to stay on your machine. |
| Custom | Give the profile a unique name. Enter the provider’s OpenAI-compatible API base, such as `https://example.org/v1`. Use a key if the server needs one. HTTP is accepted only for loopback addresses. Redirects are blocked. |

Use the model menu to switch profiles or **Add provider**. **Settings → More settings** lets you add preferences, disable streaming and choose an API. **Automatic** uses the stateless Responses API for GPT-5 and later on OpenAI’s official endpoint. It uses Chat Completions elsewhere. For an explicit API choice, enter the common base, without `/responses` or `/chat/completions`. Both formats support streamed text and [function calls](https://developers.openai.com/api/docs/guides/function-calling/).

### Ask, revise and approve

1. Select an object in the plan if your question concerns it. For example, ask “What’s the width of this sofa?” or “What would an extra palm cost?” Select **Read only** for advice without write tools.
2. Describe a change, for example “Move this sofa 10 cm east”. **Enter** sends, **Shift+Enter** inserts a line break. The activity list shows the tools the model used. **Stop** cancels the turn. Use **Retry** after a failure or **Edit prompt** to adjust your question.
3. Review both views and the editor’s pending edits. Ask for a refinement, such as “Keep the move and change its finish to teal”. A failed revision leaves the earlier preview intact. **Details** lists the exact edits. Compare the original with the preview, or choose **Layouts** for the available room arrangements.
4. Choose **Apply** for a single undo step or **Discard** to leave the design unchanged. Save explicitly with **Ctrl+S**. Only an editor approval changes your design. A model’s prose or a pasted command array does not execute.
5. Use **New chat** for a fresh conversation. The **Chats** menu switches, copies or deletes chats for this model. When you reopen a saved home, the last updated chat for that home and model reloads. A new home or template starts with a fresh chat. You can reopen earlier untitled conversations from **Chats**. Saving a home for the first time moves chats used in this window to the saved home's history. **Save as** keeps the original history and carries the open conversations to the new home. Switching homes cancels any in-flight request. If the editor closes during review, the conversation remains available and the pending edits are discarded.

### Search the web

Turn on **Web search** above the message box to let the model look up public information when needed. For example, ask “Check the manufacturer’s dimensions for the 80 cm wide IKEA BILLY bookcase. Would it fit between the desk and the bedroom window?” Use **Read only** to research without proposing edits.

- Open an inline number such as **[1]** or a title under **Sources** to check the page in your browser. The links come from the provider’s source metadata. Copying an answer includes its source URLs. Review measurements and units before applying an edit.
- Web search starts off in new chats and when you reopen the app. It stays on for follow-ups in the current chat until you turn it off. Saved messages retain their source links, so you can ask about an earlier citation with search off. **Stop** cancels a search in progress.
- Use a model that supports function calls and [hosted web search with citations](https://developers.openai.com/api/docs/guides/tools-web-search/). The Assistant calls `web_search` through the selected provider. Responses uses the hosted `web_search` tool. Chat Completions requires support for `web_search_options` and source URLs. The app reports an error if the provider rejects the search or returns no usable sources. It never switches providers for a lookup.
- Each search sends the model’s query in a separate request to the same model. The app adds no attachments, project snapshot, history, location or editor tools to that request. The model can include details from the conversation in its query. Avoid sensitive information. The provider may share queries with a search service. Searches and dimension checks share a limit of four distinct lookups per turn. Repeating a lookup within that turn reuses its result.
- With compatible Responses models, `read_product_sheet` checks drawing labels in a cited public PDF. The provider receives the [public PDF URL](https://developers.openai.com/api/docs/guides/file-inputs) and a fixed measurement request. This request runs separately from the chat. Chat Completions uses the search summary for dimensions.
- With a vision model, `inspect_product_image` can inspect a public image, a product page’s preview or a catalogue page. The tool accepts a source number from this turn and an optional PDF page. Open Home 3D contacts the cited site directly, so the site can see your IP address. The app accepts HTTPS, checks the destination, blocks redirects and sends no provider credentials, cookies or project data to the site. It uses a fresh raster of the image or the selected PDF page for a separate vision request with no editor tools. The provider receives the raster and a fixed request to locate material patches. Sampling public PDFs requires the bundled page reader.
- A turn can include up to six vision requests across ten public source checks. When a listing has no usable preview or only a styled photo, up to two extra searches can look for flat swatches. Each uses the listing’s public title and URL and, when available, the original public product query and image URLs already checked. Only source links reported by the provider are eligible. Your provider may charge for search, document and image processing. Turn off **Web search** to prevent these lookups.
- **Web search** works independently of **Enable editor tools**. With editor tools off, the Assistant can research a question without access to the project. [Supplier price search](#shopping-search-and-privacy) has separate controls.

### Apply a product schedule

Open the existing home, enable editor tools and turn on **Web search** if you want the Assistant to check product sheets. Give it the rooms, model names, finishes, known sizes and any public product links. For example, “Lay the specified 18 × 110 cm oak-effect planks in both bedrooms. Refit the bathroom basin with the two-drawer model in the supplier sheet. Use the smooth grey tile in the bathroom and its relief version behind the shower.”

While a preview is open, you can ask for a different tile size or extend the same sampled floor into another room. The Assistant can reuse the patch by its exact product name, finish and decorative variant. The editor keeps the source and provisional status. No second image request is needed for an unambiguous match.

The Assistant can research each product range, inspect existing objects and stage the changes in one preview. Review the sources, room list, board direction and feature wall before applying. A room-specific tile finish only affects the face inside that room. Without a layout the Assistant can propose full-height tiling and an accent wall by the shower or basin. **Provisional** flags an uncertain match or dimension. The preview distinguishes **Sampled colour** from **Estimated appearance**. Hover over a swatch to see a larger image. Repeated finishes share a swatch in the summary. **Details** lists the individual targets. Use **Inspect** to check the measured hex colour, the printed swatch label and the source when available.

A vision model identifies the relevant area of an image. Open Home 3D reads the pixels, measures the mean sRGB colour and maps the sampled pattern to the actual piece dimensions. Planks retain their staggered joints. A cabinet’s finish leaves ceramic and metal parts alone. The room lighting, display and any simulated relief affect how the result looks. A digital sample cannot certify the colour of the physical product.

You can also attach a close-up of a swatch and say “Use this grain on the vanity drawers and the two shelves.” This works with **Web search** off. Use a well-lit photo without glare or a colour cast. The saved project carries the sampled material so you can reopen and render it offline. Check image usage rights before sharing a project.

- `sample_material` reads a patch from a chat attachment. Both sampling tools issue a `sample_id` for the current turn. Supply it to `apply_finishes`, `fit_vanity` or a `build_furniture` material. It takes precedence over an estimated `color`. Only the measurements, labels and sample numbers go into the tool result.
- `apply_finishes` takes a list of products. Use room IDs for `floor` and `ceiling`, furniture IDs for `item`, or a `room` with optional wall IDs for `walls`. A named wall takes precedence over a whole-room finish in the same call. Plank and tile sizes describe a single piece in millimetres.
- `fit_vanity` refits an existing basin in place. It keeps its identity, rear edge, angle, elevation and existing price. The cabinet, drawers, pulls, feet, ceramic deck, bowls and taps become an editable assembly. The reported height to the top excludes taps. To add a new vanity, place a basin first.
- The model can associate a product with a `source_id` returned by a search in the current turn. The editor resolves that ID to the provider's source link. Products and their measurements remain available in the inspector after you close the chat. The cost estimate uses the project's rates. Looking up specifications does not update supplier prices.

### Build a plan from an image

1. Open a blank home with **Ctrl+N** or choose an empty level. Select a model that supports images and function calls. Leave **Read only** off to request an editable plan.
2. Click the paperclip beside **Send**, drag an image onto the chat panel, or focus the message box and paste with **Ctrl+V**. Attach up to four PNG, JPEG or WebP images per message. Each image can be up to 20 MiB and 32 megapixels. Click the thumbnail before or after sending to open the prepared image. Scroll to zoom, drag to pan, or double-click to zoom in and back out. **Fit** restores the whole image. **Esc** closes just the image, including while reviewing proposed edits. Click the cross in the composer to remove an attachment before sending.
3. Include a measurement, for example “Build this plan. The top wall is 7.24 m between wall centres. Keep the two rooms unfurnished.” Sending just the image uses the prompt shown in the message box. A model can also ask for a measurement in a follow-up.
4. Compare the preview against the drawing. Check scale, room shapes, door swings and window positions before approving. Ask for a correction if needed, for example “Hinge the bedroom door on the west jamb and open it into the bedroom.” Dimensions inferred from a picture are approximate. For a precise reference or PDF, use [the calibrated blueprint workflow](editing.md#trace-a-blueprint).

### Build from multiple sheets

Attach the floor plan, technical sheet and any separate legend **together**. Start on an empty level with a model that supports several images and tool calls. Keep **Live** enabled to watch the proposal develop in the plan and 3D views. A detailed build can require many provider requests. Watch usage and use **Stop** to interrupt it.

> Build the whole apartment as one editable proposal. Use the first drawing for the wall geometry, dimensions, room areas and door swings. Use the second for fixed equipment, lighting, sockets and their heights. Check its scale separately. Preserve the angled walls, shafts and outside floor. Trace only the connections shown. Leave out loose furniture. Check the result against both sheets, correct discrepancies and list anything uncertain.

The Assistant can measure lines and colour clusters, magnify a region and compare the staged geometry with either drawing. Each sheet can have a different origin, scale or rotation. The editor fits shared wall axes to the requested internal areas and spans. Estimated wall thicknesses can vary within a specified tolerance. Dimensioned walls can stay fixed. A span can run across a room at a particular point or measure the overall width or depth to its furthest corner.

When a sheet is registered, the editor compares hinged door symbols with nearby straight strokes and swing arcs. It also checks for misplaced ceiling points when a coloured symbol repeats consistently. On a technical sheet it looks for nearby, parallel sequences of dashes along horizontal and vertical service lines. Short, oblique or ambiguous runs can go undetected. These are visual clues. Closely spaced marks, a rough calibration or a faint line can hide a discrepancy or suggest a false match. Check the enlarged detail before moving a fixture or reversing a hinge.

Ask the Assistant to compare overlapping lighting lines with the dotted routes on the technical sheet. With a registered frame, `review_drawing` gives the projected paths in `sheet_pixels.route_id_path`. A hint in `sheet_checks.route_id_segmentIndex_axis_possibleSheetPixel` identifies the line, the zero-based segment, the axis to check and a possible pixel coordinate. Check the original and the overlay before moving a bend. In `draw_connections` send the same frame and an entry in `reroute` with the line ID and all desired `via` points in order, excluding the endpoints. A pinned endpoint follows its device.

If a cupboard shares a hall floor, ask for a fitted front. Indicate the pivot and how far the door should open. The editor checks the 3D panels for intersections and checks new swings against existing furniture. Nearby doors may still pass through each other’s travel paths as they move. If a sheet shows a line without a readable legend, ask to retain it as an unclassified line in its original colour.

After each drawing batch the model receives the indoor and outdoor totals and a check of the whole preview. It can act on unreachable rooms, overlapping door panels, gaps at ceiling mounts and lighting points without a pinned route. A light without a route can be intentional when the source drawing omits the connection. For an attached terrace, the editor can align both ends of a slightly skewed edge with a straight facade while preserving the measured area and lengths. It checks for gaps at the door separately from the walking simulation.

After saving, you can ask for a fresh drawing review without attaching the sheets again. It includes a list of ceiling fixtures that may need adjustment. A positive gap means the fixture sits below its support. A negative gap means it extends above the support. A missing measurement indicates there is no ceiling at that point. For example, ask the Assistant to check which rooms the visitor can reach. The check starts in the largest indoor room and tests paths on the same level with the default 160 mm visitor radius. It uses the actual door positions. A very large or complex floor can exceed the grid limit and return no result. This check is an estimate for the 3D tour and cannot establish accessibility or emergency egress. To keep the original door symbol while opening the door farther for a visit, use [Separate plan symbol](editing.md#fit-a-door-window-or-passage).

For a full floor, the review shows the proposed indoor and outdoor areas, room and opening counts, placed items and any service lines or legend entries. **Details** lists the individual commands and shows any custom assemblies. The deletion warning counts removals from the original floor. Replacing a temporary component created in the same proposal leaves that count unchanged.

Before approving, compare the room areas and the printed dimensions independently. A matching total can conceal a shifted partition. Check openings, the direction of each swing and the alignment of fittings. Inspect the [technical overlay](editing.md#technical-overlay) for misplaced connections or heights. Drawings can disagree, and small or overprinted symbols can be ambiguous. The result is a design model. Confirm measurements and service details with the source documents before relying on them for work on site.

![A plan attached in chat and the two editable rooms awaiting approval](images/assistant-plan.png)

*The file picker, clipboard and review steps in this example use a local test provider and a generated plan.*

### Build custom furniture

1. In **Assistant**, enable editor tools and leave **Read only** off. Describe the piece, or use a model with vision and attach a photo. You can start on a blank floor or specify a room in an existing home.
2. Give any known measurements. For example, “Reproduce this four-drawer chest in the bedroom. It’s 30 cm wide. Match the black metal frame, wood grain and curved finger pulls. Leave the lower drawer open.” If you know the closed depth, include it. A single view leaves the scale, hidden faces and internal construction uncertain.
3. Drag the close-up to rotate the model. In **Details**, switch to **Front** or **Side** and check the parts and material samples. A menu lets you inspect each piece in a set. Dimensions include projecting handles, feet and open drawers. **Live** can show the structure in stages while the model works.
4. Ask for a revision, such as “Close the lower drawer and make the frame 12 mm thick.” **Apply** keeps the result as one piece and normally adds a reusable copy to the project catalogue. Ask for a one-off piece to skip that copy. **Discard** drops the pending changes. **Ctrl+Z** undoes an approval.

![A pending drawer revision in the assistant with the changed footprint and open drawer visible in the two editor views](images/assistant-furniture.png)

*The desktop test uses a local test provider and a plain colour sample. Extending the drawer increases the overall depth from 30 to 45 cm while the cabinet stays in place.*

After reopening the home, select the piece and ask for another change. The assistant can read its named components even in a fresh chat. Editing a placed instance leaves existing copies and presets alone. Ask to save the revision as a new catalogue variant to reuse it. Drawer positions are part of the design. To change one, request a new position in chat.

New custom pieces start at €0. Enter a price in **Inspect** if you want to include the piece in your cost estimate.

The provider chooses the geometry. The editor builds it locally from the returned dimensions and checks the placement. For a fully offline workflow that uses outlines, side views and depth maps, use **File → Furniture from photo**.

### Watch the assistant work

**Live** is on by default. After a successful editing tool call, both views show the checked proposal while the assistant continues. A large apartment can show the walls, openings and furnishings in stages. Turn **Live** off to see the starting design and on again to see the latest stage. Changing the view makes no extra provider request. **Stop** or **Esc** during a request restores the previous preview or the original design. A fast reply can go straight to review.

![The assistant building a furnished two-bedroom apartment, with the live plan and 3D view](images/assistant-live.png)

*The desktop test uses a local test provider to stage a 65 m² home with 34 furnishings. At this point nothing has been applied.*

Try “Create a fully furnished 65 m² T3 with a separate WC” on an empty floor. The apartment tool supports one to four bedrooms. For a French T3 it creates two bedrooms and a living area with an open kitchen. The other spaces include a bathroom, separate WC and entrance hall.

If the provider disconnects, a turn times out, reaches its tool budget or stops making progress after successful edits, **Partial preview** keeps the last validated draft. An interrupted reply contributes no edits. The editor waits for you to choose **Continue** before sending another request. You can also request a revision, approve the visible subset or discard it. Unresolved validation errors block the new proposal. A rejected or cancelled revision leaves any earlier preview available.

### What leaves the editor

Opening Assistant and editing settings do not contact a provider. Listing models sends a discovery request. Sending a message shares the current conversation, the active set of images, preferences and interface language with the selected provider. With **Enable editor tools** on, the initial request also reports the active level, selected IDs, display units and number of pending edits. The provider can ask for names, dimensions, positions, finishes, notes, prices, cost estimates and catalogue information. Names and notes may contain personal information. Turn tools off for a separate chat without project context. Read-only mode still allows project queries.

The client sends selected fields from the in-memory design, including unsaved edits. It does not automatically attach project archives, file paths, coordinates from the sun-location settings, textures, blueprints or model geometry assets.

`get_estimate` returns the project currency, breakdown, tax, expenses total, amount paid, outstanding amount and any budget limit and balance. It omits supplier names, links, individual expense descriptions and saved alternatives. Fields explicitly named `price_eur` or `estimate_eur` always use euros.

The editor prepares each attached image by applying its orientation, limiting the longest side to 2048 pixels and re-encoding without the filename or original metadata. Text visible in the image remains visible to the provider. The most recent set of attachments in the retained conversation travels with follow-ups and tool rounds. Sending another set replaces it. Use **New chat** to start without a reference.

With editor tools enabled, a model can request magnified crops of those images. It can ask to see the project's wall outlines, fitting footprints or service positions overlaid on a crop. These extra views stay within the current turn. They do not include a desktop screenshot, other files or model textures.

Sent messages, source links and prepared images are saved in private local files in `$XDG_STATE_HOME/open-home3d/chats` (normally `~/.local/state/open-home3d/chats`). These files are readable by your user account and are not encrypted. The limit is 128 MiB per conversation including its encoded images. If a save fails, the affected chat shows a warning. Fix the storage problem and click **Retry** to save again without sending a new message. For an oversized conversation, copy what you need before starting a new chat. **Chats → Delete chat** removes the local conversation and its images. The editor keeps drafts, credentials and pending edits out of chat storage and keeps chat history out of the home file. An approved piece can include 128 × 128 RGB texture samples extracted from the attachment. Review those patches in **Details** before sharing a project, catalogue or export. CLI command lists with photo materials also contain the sampled pixels. When inspecting a saved piece, the provider can read component geometry and material settings, including which materials have photo textures. Inspection never returns the saved image data or GLB file.

The provider also receives information that you type into chat. Its own retention and billing terms apply. Open Home 3D requests `store: false` on Responses. Opening a chat or previewing an image makes no provider request. Up to 32 completed exchanges within a 48 KiB history window are reused. The visible source list travels with the answer in follow-ups. Raw tool results stay within the current turn. Profiles, endpoints, models and chats without tools have separate conversation histories. History is associated with a saved home's canonical path. Moving or renaming a project outside the editor leaves its history at the old location. Replacing a key starts a fresh chat. Removing a provider also deletes its local chats across homes.

Editor tools include `get_project`, `inspect_objects`, `list_catalog`, `get_estimate`, `describe_edit`, `plan_layout`, `create_apartment`, `draw_plan`, `build_furniture`, `inspect_furniture` and `propose_edits`. When an image is attached, `trace_plan` can trace clean walls and openings, and `sample_material` can measure a colour. The optional one-based `image` number selects the reference. All these tools operate on a private snapshot. A tool call cannot read a file, run a script, approve a preview, or save a project. No MCP setup is needed. A request that outlives a change to the design, selection or floor cannot update the preview.

| Drawing tool | Purpose |
| --- | --- |
| `inspect_sheet` | Measure line runs and colour clusters or request a detail view of an attachment. Use whole-image pixel coordinates even when measuring a crop. |
| `draw_measured_plan` | Build straight and angled wall paths, open boundaries, service shafts, named rooms, openings and editable dimensions. Check the returned areas and residuals. Use `ceiling_mm` for a stated floor-to-ceiling dimension. Otherwise the editor keeps the level default. |
| `propose_edits` → `set_ceiling` | Use a known `height` in mm on an existing level. Flush soffits and ceiling fittings follow their supports. With `align_walls: true`, standard flat walls and open boundaries follow the new height. Sloping walls, fitted fronts and individually lowered fittings are preserved. |
| `adjust_openings` | Move a door or window along its wall with `at` or change its `width`, `height`, `sill` (mm), hinge, swing or glazing by ID. Omitted values are preserved. Add `fronts` for built-in cupboard doors within a room. |
| `draw_outdoor` | Add a separate floor polygon, tile size, edge dimensions, guards and privacy screens. |
| `install_fixtures` | Place batches of up to 48 catalogue items, including fixed appliances and services. Specify a room, mounting wall and centre height as needed. Use an existing ID to preserve connections. For a ceiling point, send its ID and `ceiling: true` alone to adjust only the height. |
| `install_fixtures` with `span_room` | Fit a `drop-beam` or `soffit` to an interior span using the full width of its footprint. Supply a room, a point, a wall side or angle and the section size. The plan shows its dashed outline. |
| `install_fixtures` with `front_of` | Place controls flush on an electrical cabinet or chase by support ID. The editor uses the actual front plane, angle and size. The devices remain independently editable. |
| `draw_connections` | Add legend codes and routes between fixture IDs or positions, with optional bends. Use `reroute` with a line ID and new intermediate points to correct bends without losing pins. Trace legible but unclassified lines as `reference` with their original colour. |
| `correct_drawing` | Revise the most recent drawing batch before another edit. The editor reruns validation on the corrected arguments and preserves prior batches. |
| `review_drawing` | Read back areas, dimensions, legends, door swings, visitor routes, fixtures and service connections. With a sheet registration, also return pixel positions for comparison. Use `checks_only: true` for repeated checks to keep measurements, counts, issues and sheet comparisons while omitting large object and pixel tables. |

Large builds can use many model requests. The provider may count the original images, instructions and previous tool results again on each request. The token total covers the full turn when the provider supplies usage. To review a saved plan without sending the drawings again, open a fresh conversation and ask for geometry checks. For an exact repeat, keep the approved home or replay its command list locally.

### Shopping search and privacy

[Find with AI](editing.md#find-local-prices-with-ai) uses a separate, read-only search with the active Assistant profile. Only **Search prices** and the explicit follow-up actions in the results start provider requests. A chat-only profile cannot start it. The request includes the chosen country, optional city, requested price ranges, product names, types, sizes, finishes, colours and selling units, including pack or tin sizes. Only the country and city go in the search tool’s location field. Product names may contain personal information. Review custom names before searching.

Each request numbers products within its batch. It omits project identifiers, floor and room names, precise coordinates, drawings, images, expense descriptions, quantities needed, current prices, budget totals, chat history and custom chat instructions. It exposes no editor tools to the search model. Local settings remember the market and price range used for the last search. The home stores only the prices and supplier details you apply. Queued work and unaccepted results last only for the open budget window. Reopening the window or editing prices never starts a new AI search.

Use a model with [hosted web search and source URLs](https://developers.openai.com/api/docs/guides/tools-web-search/). Responses uses `web_search` with live access and `store: false`. Chat Completions uses `web_search_options` and needs a compatible search model. In Auto mode the OpenAI search-specific models use Chat Completions and other OpenAI models use Responses for this task. Other compatible servers keep the selected Assistant protocol. A model that only generates text or editor tool calls cannot supply the required search evidence.

Your provider’s retention and billing terms apply. **Compare all** requests three ranges together in each batch. This can involve more web searches and higher charges. The editor also sends a read-only request to check each cited offer, with at most four retailer checks running at a time. These requests use the same public HTTPS, address, redirect and size restrictions as direct supplier checks. They carry neither provider credentials nor cookies. Only clicking **Open link** launches the system browser.

### Credentials and upgrades

The key stays in memory for the session by default. **Remember in Linux keyring** uses the desktop [Secret Service](https://docs.rs/secret-service/5.2.0/secret_service/) if available. **Forget key** removes a saved or session key. Flatpak uses session or environment keys. Settings live in `$XDG_CONFIG_HOME/open-home3d/providers.json` (normally `~/.config/open-home3d/providers.json`). They include the provider address, model, authentication method and instructions. Keep secrets out of instructions. Keys are scoped to their configured addresses.

Earlier installations may have a model in `$XDG_DATA_HOME/open-home3d/assistant/` (normally `~/.local/share/open-home3d/assistant/`). The editor no longer uses this data and leaves it untouched. You can [import a compatible model into Ollama](https://docs.ollama.com/import). There is no model installation step in Open Home 3D.

## Try a design

From the repository root with `open-home3d` on PATH, use a fresh working directory for the outputs.

```sh
mkdir -p target/tutorial
open-home3d example target/tutorial/guide.oh3d --prototype
open-home3d suggest target/tutorial/guide.oh3d "Add a plant to the bedroom" > target/tutorial/plant.json
cat target/tutorial/plant.json
open-home3d apply target/tutorial/guide.oh3d target/tutorial/plant.json target/tutorial/planted.oh3d
open-home3d check target/tutorial/planted.oh3d
open-home3d target/tutorial/planted.oh3d
```

For a building with stairs, `open-home3d check house.oh3d --walk` adds `stair_access` to the JSON report. Each entry identifies the item, lower and upper floor numbers starting at one, and whether the flight was measured from an imported mesh. A null `blocked` means the visitor could trace the centreline up and back. Otherwise inspect `level`, `position_mm`, `elevation_mm` and `descending` for the first stop. The check leaves closed doors closed. It reports connected flights in visible layers and does not check building regulations.

The `suggest` command is an offline scripting shortcut for common layouts and measured edits in English, French, German and Spanish. It uses a limited command grammar. It does not call the provider or serve as a chat mode. The chat model can use the same local placement and clearance routines through a structured `plan_layout` call.

All interfaces use the same [validated edits](../crates/home/src/edit.rs). Coordinates and lengths are millimetres. Positive X is right and positive Y is down on the plan. Rotation is in clockwise degrees.

For a single-room furniture plan, choose **Layouts** or **Details** to compare arrangements. You can look at the first result while the remaining options arrive. Click a thumbnail to see its plan and 3D view. Hover for an enlarged view and the room’s furniture total. **Current** shows the unchanged room and disables **Apply**. The editor omits duplicate or unavailable options. **Keep layouts when applying** saves the current room and each distinct option with the chosen design. This is on by default for multi-command arrangements with space to keep all six. With this option on, **Apply** waits until the search finishes. Turn it off to apply the selected option immediately. **Discard** stops the search. Reopen saved layouts with [Ctrl+L](editing.md#keep-room-layouts).

“Furnish a dining room” places chairs facing a table. “Furnish an office” pairs the chair with a desk. The bedroom layout puts bedside tables next to the headboard and checks the space used to open a wardrobe. In an empty kitchen the search places appliances along the same wall, keeps a work surface between the cooker and sink and tests a parallel island. It omits optional additions when there is too little space. The positioning follows the actual inside wall, including angled walls. “Furnish” searches for one set of related pieces and leaves extra copies in place. “Rearrange the office” uses all matching existing pieces without adding anything.

Try “Move the kitchen against the north wall and add an island” in Alder. The assistant looks for a continuous run with working space. The preview can reposition loose chairs, floor lamps and plants in that room if they block the run. Items sitting on a moving counter follow it. Their angles relative to the worktop are preserved. Locked pieces and groups stay in place. A locked item on a counter blocks that move. If there is no clear solution, the request fails without a change. Explicit JSON previews still support intentional overlaps.

When suggesting furniture, the placement search checks footprints, door swings, stair openings, landing space and working space in front of seating and appliances. In rooms with doors or a connecting flight it checks routes between those entrances and access to seating. The same check applies after direct moves and resizes, including proposals made up of several changes. Moving an indoor piece outside every room produces a warning even if the destination clears every wall. Natural-language requests stop there. A manual command list can still place furniture outside with your approval. It preserves connections in each accessible area of a divided room. A 125 mm sampling grid covers ordinary rooms. Above 131,072 cells the spacing increases and so does the safety margin around obstacles. This can rule out tight fits in unusually large halls. Irregular outlines, narrow passages and furniture clearances still need inspection. The checks are layout aids and provide no certification of accessibility or building-code compliance.

## Material and colour suggestions

“Apply industrial style to the bedroom” picks real wall, floor and furniture materials. To get a reviewable JSON file from the same [style presets](editing.md#style-a-room-from-a-preset-or-photo), use `style`. The built-in names are `scandinavian` (default), `industrial`, `minimalist`, `japandi`, `coastal`, `mid-century` and `art-deco`. A room number is its persistent ID. An omitted room means the current storey. The CLI counts levels from one.

```sh
open-home3d example Alder.oh3d
open-home3d style Alder.oh3d --room 20 --style industrial > changes.json
open-home3d apply Alder.oh3d changes.json Bedroom.oh3d
open-home3d style Alder.oh3d --level 1 --photo reference.jpg --colours-only --project Palette.oh3d
```

The photo supplies a palette. No image bytes or path are added to the command list or the project. `--project` writes a new project directly and also supports homes exceeding the 512-command review limit. It does not replace an existing file unless given `--force`.

## Provider CLI

The CLI uses the active saved profile. Supplying the same API base through the environment preserves its model and editor permissions. A different address starts a separate configuration with editor tools enabled by default. A session key from a different process is unavailable. You can supply settings through the environment instead. For example, with a local Ollama server and a previously installed model, use a shell with `open-home3d` on PATH.

```sh
export OH3D_AI_BASE_URL=http://localhost:11434/v1
open-home3d models
export OH3D_AI_MODEL=qwen3:8b
open-home3d chat home.oh3d "Add one potted palm in the bedroom"
open-home3d consult home.oh3d "How much room is there beside the bed?"
open-home3d interpret home.oh3d "Rename the bedroom to Reading room" > edits.json
```

- `chat` returns JSON with the answer, tool activity, available usage counts, warnings, proposed commands, `incomplete` and `applied: false`. Check `incomplete` before using the proposal. If the connection drops after a successful batch, the result contains the checked commands from completed replies and the interruption message.
- `consult` allows read-only questions. `interpret` prints only validated commands and fails when the response has no proposal or only a partial one.
- Add `--web-search` to `chat`, `consult` or `interpret` to allow a lookup for that request. The `chat` JSON includes a `sources` array of titles and URLs in citation order. `consult` prints sources after the answer. `interpret` sends them to standard error to keep the commands usable as JSON.
- With a vision model, add `--image PLAN.png` to `chat`, `consult` or `interpret`. Repeat the flag for related drawings, such as `--image plan.png --image services.png`. Use `--progress` to follow tool calls on standard error. The client sends inline [image inputs](https://developers.openai.com/api/docs/guides/images-vision/) through the selected API.
- Each invocation starts a new conversation and leaves the input untouched. Pass `--level N` for a different floor. Inspect the result before using `apply` to create a separate home.
- Supply `OH3D_AI_API_KEY` through your environment or a secret manager. Keep credentials out of shell arguments. `OPENAI_BASE_URL`, `OPENAI_MODEL` and `OPENAI_API_KEY` are also recognized. Each environment key is used only at its matching base, defaulting to OpenAI’s official URL. `OH3D_AI_API` accepts `auto`, `chat` and `responses`.

## Command arrays

Use **Edit → Design plugins → Review JSON commands** to paste an array locally, preview it and make corrections before applying. This path does not contact a provider.

Supply 1–512 commands, executed in order on a draft of one level. Unrecognised fields, missing IDs, invalid numbers and protected layers are rejected. A failure discards the draft. Geometry validation is separate from advisory clearance warnings. In CLI commands, `--level 1` means the first floor in the saved list. **MCP uses the persistent level ID**, which need not equal that position.

| `op` | Other fields | Meaning |
| --- | --- | --- |
| `add_wall` | `a`, `b`, optional `thickness`, `openings` | Centreline endpoints and thickness (default 120 mm). Each opening has `kind`, `offset`, `width` and optional `height` and `sill` as for `open`. Doors also accept `swing` with optional boolean `flip`, `right` and `double` fields. The wall and all openings are added together |
| `add_front` | `a`, `b`, `width`, `height`, optional `thickness`, `settings`, `flip` | Fit a door in a recess without splitting the room. A width smaller than the frame leaves a fixed strip opposite the hinge. |
| `add_room` | `a`, `b` | Opposite centreline corners, reusing shared wall runs |
| `add_measured_room` | `a`, `clear` | Starting centreline corner and signed inside width and depth, e.g. `[4000,3000]` |
| `add_floor` | `points`, `name` | A simple polygon of 3–4,096 points on this level |
| `set_ceiling` | `height`, optional `align_walls` | Set the level ceiling and reseat flush ceiling equipment. Enable wall alignment for standard flat walls, open boundaries and full-height chases. |
| `plan_info` | Optional `project`, `level_name`, `north` | Project and floor titles and direction of north in degrees clockwise from up. |
| `set_outdoor` | `id`, `outdoor` | Count a floor separately from the internal area. |
| `set_floor_visible` | `id`, `visible` | A floorless enclosure contributes no usable area. |
| `tile_size` | `id`, `size` | Set the size of one floor tile or oak plank in millimetres. |
| `cover` | `id`, `material`, optional `part` | Apply a named product, tint and physical pattern. For a wall, use its ID with `part: {"room": 21}` to limit the edit to that room. |
| `fit_vanity` | `id`, `spec` | Refit an existing basin from the cabinet and ceramic top dimensions. |
| `connect` | `name`, `system`, `points`, optional `from`, `to`, `color` | Draw a service route, optionally pinning the first and last points to fixture IDs. |
| `reroute` | `id`, `via` | Replace the interior bends of a service line with up to 32 absolute points in millimetres. Use `[]` for a straight segment. Keeps its endpoints, pins, style, text and ID. |
| `keynote` | `at`, `code`, `text`, optional `color` | Add a short reference and a description for the legend. |
| `cut_floor` | `id`, `points` | Cut a closed polygon inside a room by ID. The opening passes through that room’s floor and ceiling. |
| `open` | `wall`, `kind`, `offset`, `width`, optional `height`, `sill` | Wall ID, `door`, `window` or `passage`, centre distance from the start, clear width and height, sill above the floor |
| `place` | `kind`, `at`, optional `angle` and `elevation` | Catalogue key, bottom centre and rotation in degrees. Omit elevation for automatic placement on supports or below the ceiling. For furniture, set the base to a measured height above the floor in mm, such as 750 for a vase on a table. Wall fittings use the opening sill. |
| `build_furniture` | `design`, `at`, optional `id`, `angle`, `catalogue` | Assemble a [custom piece](#furniture-geometry) at its bottom centre. Supply an assembled item's ID to replace its design. Set `catalogue` to `true` for a reusable copy. |
| `set_opening` | `id`, `offset`, `width`, `height`, `sill`, `settings`, `flip` | Refit an opening on its current wall in one edit. Use the centre distance along that wall in mm. A full-height fitted cupboard frame follows the new door height. |
| `fit` | `id`, `settings`, optional `flip` | Replace [opening settings](project-format.md#walls-openings-and-rooms). Set `original` to `true` to use an attached model. For example `{"op":"fit","id":9,"settings":{"style":"double","glazed":true,"rows":3,"open":80,"price":470},"flip":true}` |
| `position` | `id`, `at`, optional `angle`, `elevation` | Set the absolute centre of one ungrouped item. Keep its ID and pinned service routes. |
| `move` | `id`, `delta` | Plan displacement vector. A wall carries its openings and attached endpoints |
| `rotate` | `id`, `degrees` | Relative furniture rotation, including grouped items |
| `resize` | `id`, `width`, `depth`, `height` | Replace a furniture item's dimensions |
| `configure` | `id`, `settings` | Replace editable `cabinet`, `stairs`, `roof` or `balcony` settings. Use a matching [construction type](project-format.md#contents-and-views) |
| `paint` | `id`, `color` | Wall, opening, floor or item, using three integer sRGB channels from 0 to 255 |
| `paint_side` | `id`, `side`, `color` | Paint only the `left` or `right` face, seen from the start toward the end of the wall |
| `finish` | `id`, `color`, optional `finish`, `part` | Choose a [built-in material](project-format.md) or omit `finish` to retain the material. `part` accepts `main` (default), `left`, `right`, `left_trim`, `right_trim`, `ceiling` or `{"room":20}` for a stretch of wall in room 20. Both `id` and `room` must be editable. |
| `save_layout` | `id`, `name` | Capture furniture, the floor, wall finishes and ceiling of this room. Use a unique name of 1–80 characters |
| `restore_layout` | `id`, `name`, optional `finishes` | Restore that room’s saved furniture by ID. Include the saved floor, wall finishes and ceiling with `"finishes":true` |
| `rename` | `id`, `name` | Furniture, room or note text |
| `note` | `at`, `text`, optional `style` or `end` | Place a [formatted label](project-format.md) or give a second point for a dimension |
| `delete` | `id` | Delete an editable object. Open a detected room by removing a boundary wall |

For example, the following array moves the partition in the **Adjoining rooms** fixture and adds a chair. The opening remains attached to the wall.

```json
[
  {"op":"move","id":8,"delta":[250,0]},
  {"op":"place","kind":"chair","at":[1400,1200],"angle":-20}
]
```

“Add a laptop on the standing desk” checks the actual desk angle and dimensions and searches its free surface. A tabletop proposal requires a supporting piece. The raw `place` command uses the highest work surface that contains the full footprint and falls back to the floor. Overhead fixtures use the ceiling at their centre.

For a measured unit, start with **File → Open templates → Adjoining rooms** and try “Add a wardrobe 210 x 60 x 220 cm with three compartments, four shelves and 2 drawers in the bedroom”. The search uses the requested footprint. Shelf and drawer counts apply to each compartment. Preview the size and fittings before accepting the change. To vary the layout by compartment, select an existing wardrobe and load the [Fitted wardrobe plugin](../examples/plugins/fitted-cabinet.json).

### Product commands

In a command array, a `product` has a `name` and optional `source` (HTTPS), `thickness_mm` and `provisional`. The source is saved for reference. Applying an edit never fetches it. These examples use IDs from the furnished example.

```json
[
  {"op":"cover","id":20,"material":{"product":{"name":"Light oak LVT","thickness_mm":5},"color":[180,162,140],"finish":"oak","size_mm":[180,1100],"angle":90}},
  {"op":"cover","id":10,"part":{"room":21},"material":{"product":{"name":"Grey relief","provisional":true},"color":[163,163,160],"finish":"tile","size_mm":[600,300],"decor":true}},
  {"op":"fit_vanity","id":48,"spec":{"product":{"name":"Ash vanity"},"color":[117,107,99],"finish":"oak","cabinet_mm":[600,450,600],"top_mm":[610,460,20],"feet_mm":220,"basins":1,"drawer_rows":2}}
]
```

For oak planks the longer dimension follows the grain. For tiles use horizontal then vertical size. The angle runs clockwise from the positive X axis. Use `decor: true` for a generic raised tile texture. A vanity uses width, depth and body height for `cabinet_mm`, then width, depth and thickness for `top_mm`. Use `feet_mm: 0` for a floating unit. Optional details include `drawer_columns`, `panel_mm`, `service_gap_mm`, `drawer_depth_mm` (box depth), `drawer_front_mm` (height of each overlay front), `foot_width_mm`, `rear_lip` and `bowl_mm` (opening width and depth).

### Furniture geometry

The chat tool `build_furniture` takes `name`, `materials` and `parts` at the top level. Use `room` with an optional wall `direction` for automatic placement, or provide a plan centre `at` and clockwise `angle`. On an empty floor the first piece can stand alone at the origin. A new chat build defaults to `catalogue: true`. The result includes a placement ID, the size including projections and a catalogue key for placing copies.

Use `inspect_furniture` with that ID to read the current geometry, including pending changes. With more than 16 named parts, follow `next_offset` using `offset`. A follow-up `build_furniture` call can send just the changes, such as `{"id":42,"parts":[{"name":"Lower drawer","extension":150}]}`. Matching names update existing parts or materials. New names add entries. Use `remove_parts` or `remove_materials` with a list of names to remove them. A revision of an approved placement defaults to `catalogue: false`.

With an active attachment, a chat material can include `"sample":[left,top,right,bottom]` in image fractions from 0 to 1. For a surface seen at an angle, supply four `[x,y]` corners clockwise from the top left. The editor corrects perspective and maps the patch onto the part. `sample_material` accepts the same coordinates and returns the average RGB for choosing a solid colour. An explicit replacement colour or different finish clears an old photo sample. The provider cannot pass raw pixels, a path or a URL.

In a command array, `build_furniture` takes the **complete** `design`, a plan centre `at` and optionally an existing assembled item `id`. Set `catalogue` explicitly to keep a preset. Here is a small example for **Review commands** on a blank floor.

```json
[
  {
    "op": "build_furniture",
    "at": [0, 0],
    "catalogue": true,
    "design": {
      "name": "Side table",
      "materials": [
        {"name": "Steel", "finish": "metal", "color": [35, 40, 45]},
        {"name": "Timber", "finish": "oak"}
      ],
      "parts": [
        {"name": "Stand", "material": "Steel", "shape": "frame", "size": [400, 360, 480], "thickness": 14, "rail_height": 60},
        {"name": "Top", "material": "Timber", "shape": "box", "at": [-10, -10, 480], "size": [420, 380, 20], "radius": 4}
      ]
    }
  }
]
```

Part coordinates are local millimetres in `[right,front,up]` order. A part's `at` defaults to the rear left bottom corner at `[0,0,0]`. Its `size` is `[width,depth,height]`. Use `rotate` for rotations in degrees about its centre in axis order. `count` includes the first copy and `step` offsets successive copies. Materials accept a finish, RGB colour, roughness and metallic factors from 0 to 1, and a glass flag. `vertical_grain` turns the texture on a part by 90 degrees.

| Shape | Geometry |
|---|---|
| `box` | Rectangular solid with optional rounded edge `radius` |
| `panel` | Extruded rectangle or custom `outline` with optional through `holes`. Use local `[right,up]` polygons. A rectangular panel can have a curved top `notch` given by width and drop. |
| `frame` | Four posts and two sets of rails with square `thickness`. `rail_height` raises the lower rails above the feet. |
| `drawer` | Hollow bottom, sides, back and front. Supports the panel cuts, board `thickness`, `body_height` and forward `extension` from zero to the closed depth. |
| `cylinder`, `ellipsoid` | Round or elliptical sections. On cylinders, `top_scale` tapers the top down to a point at zero. |
| `beam`, `rod` | A square or round member between `at` and `end`. Set `thickness` for the side or diameter and omit `size`. |
| `mesh` | Free geometry. Give `vertices` as offsets from `at`, outward-facing `triangles` as zero-based index triples and optional `uv` pairs in the unit square. Omit `size`. |

One piece allows 96 named parts, 64 copies per part, 256 total instances, 16 materials, eight photo samples and 32,000 triangles. A panel allows 16 holes and 512 points. Each free mesh can have up to 1,024 vertices and 2,048 triangles. Use the [shared tool schema](../src/furniture_schema.rs) and [geometry checks](../crates/home/src/furniture/geometry.rs) for the full input rules.

### Parameterised plugins

[Reading corner](../examples/plugins/reading-corner.json) and [Move selected partition](../examples/plugins/partition.json) are self-contained examples. A template is a version 1 JSON object with `name`, optional `description`, optional `parameters` and `commands`. Each parameter declares a label, minimum `min`, maximum `max` and numeric `default`. A placeholder such as `$dx` substitutes a whole numeric value. `$selection` supplies the current ID. Templates perform substitution only. The file limit is 256 KiB with up to 32 parameters and 512 commands.

```sh
open-home3d plugin target/tutorial/guide.oh3d examples/plugins/partition.json --selected 8 dx=250 > target/tutorial/move.json
open-home3d apply target/tutorial/guide.oh3d target/tutorial/move.json target/tutorial/wider.oh3d
open-home3d plugin target/tutorial/guide.oh3d examples/plugins/reading-corner.json rotation=30
```

## Scripted plugins

Use **Edit → Design plugins → Open design plugin** or `open-home3d plugin home.oh3d script.rhai`. The editor accepts a UTF-8 [Rhai](https://rhai.rs/book/) script or a version 2 JSON file. Version 2 uses the same parameter declarations as a template, with a `script` array of source lines in place of `commands`. The [bookcase row](../examples/plugins/shelf-row.json) centres a run along the north edge of the selected room. [Room area notes](../examples/plugins/room-areas.json) filters the current rooms by a configurable area.

The script returns an array of 1–512 edit maps. Its inputs are `params`, the numeric `selection` ID or unit when absent, the built-in `catalog` with keys, dimensions and prices, and a read-only `floor` snapshot. The floor includes `name`, `id`, `elevation`, `bounds`, `area`, `rooms`, `walls` and `items`. Distances use millimetres and areas use square metres. This example moves every second unlocked tabletop plant 200 mm to the right.

```rhai
let commands = [];
let count = 0;
for item in floor.items {
    if item.kind == "pot" && !item.locked {
        count += 1;
        if count % 2 == 0 {
            commands.push(#{op: "move", id: item.id, delta: [200, 0]});
        }
    }
}
commands
```

A script has no API to read files, open a network connection, run another program or commit a change. Module loading and dynamic evaluation are disabled. The host [bounds execution](https://rhai.rs/book/safety/max-operations.html) to 100,000 operations, 12 call levels and a two-second evaluation budget. Scripts are limited to 32 KiB and results to 1 MiB. Use trusted plugins. Review the result for overlaps, unintended changes and any deletions before applying the preview. The CLI writes commands to standard output for separate review.

## Connect to a live window

For a trusted external client, choose **Edit → External tools → Copy MCP connection settings** and paste the copied configuration into the client. This starts sharing for the current home. The copied command runs `open-home3d mcp --live SOCKET` with a private Unix socket for this window. The desktop creates a random directory readable only by the user. Anyone running as the same user with access to the socket can read design data and submit proposals while sharing is on. Connect only trusted clients. A hosted client may pass the data to a service.

The connection shares each committed edit, including unsaved edits, new blank homes, undo and redo. **Edit · Sharing** shows when sharing is enabled. Transient drag positions, pending proposals and asset bytes stay private. A client sees `live: true` in `get_project`. A stale proposal cannot be accepted until the designer returns to that exact revision. Decline it to make room for an updated one. Use **Edit → External tools → Disconnect** to end sharing and discard the in-memory proposal. Closing the window or switching to a different home also ends the session. A new session gets a new socket. There is no network listener. The original file-based inbox resumes after disconnect.

For example, replace the quoted socket path below with the value following `--live` in the copied settings.

```sh
python3 examples/mcp_client.py --live "/run/user/1000/home3d-example/live.sock" "Add a plant to the bedroom" --queue
```

## Connect a Model Context Protocol client

For file-based access, save a copy of the home you intend to expose. Start the server with the path to **one** regular `.oh3d` file. Example client configuration, with absolute paths replaced for your machine, follows.

```json
{
  "mcpServers": {
    "open-home3d": {
      "command": "/absolute/path/to/open-home3d",
      "args": ["mcp", "/absolute/path/to/guide.oh3d"]
    }
  }
}
```

The server reads that saved project on every call. It does not follow the editor when you switch projects. Restart the client with the new file to change scope. Do not give an untrusted client a private plan. The client can read the names, floor geometry, notes, prices and other returned metadata, including hidden layers. It does not get source image or model bytes through these tools. A client using a hosted model may send the information it receives to that provider. Open Home 3D itself uses local pipes and opens no network listener.

| Tool | Arguments and result |
| --- | --- |
| `get_project` | Pass `{}` for the name, revision and level summary. Pass `level` to include walls, rooms, items, notes and layer settings |
| `list_catalog` | Pass `{}` to list built-in and custom keys, categories and sizes |
| `suggest_design` | Pass `level`, `request` and optional `variant` from 1 to 5. Returns a proposed command list, saved revision and warnings |
| `preview_edits` | Pass `level`, `revision` and `commands`. Returns predicted room areas, furniture count and warnings, with no writes |
| `propose_edits` | Same arguments plus an optional `message`. Creates an exclusive `.proposal` sidecar for desktop review |
| `proposal_status` | Pass `{}` for `none`, `waiting` or `stale` and the current saved revision |

Use the [standalone Python client](../examples/mcp_client.py) to try a preview with no external service. It only uses the Python standard library.

```sh
python3 examples/mcp_client.py target/tutorial/guide.oh3d "Furnish the living room" --variant 2
python3 examples/mcp_client.py target/tutorial/guide.oh3d "Furnish the living room" --variant 2 --queue
open-home3d target/tutorial/guide.oh3d
```

With `--queue`, open **Assistant → Review**. Apply, correct and refresh, or decline the proposal. Closing the preview alone leaves it pending. The server cannot accept proposals, replace pending work, choose other paths or write the project. The editor checks the saved and in-memory revision before acceptance. On a stale revision, decline and regenerate after saving the intended design. **Save** makes accepted edits visible to subsequent calls. A cleared queue alone does not establish approval. Re-read the saved design.

Both `get_project` and the results of `preview_edits` and `propose_edits` include `estimate_eur` for the entire project at the corresponding revision or draft. The editor uses the same [quantities and rates](editing.md#estimate-materials-and-furniture).

### Protocol details

The [stdio implementation](../src/mcp.rs) handles newline-delimited JSON-RPC 2.0, with a 1 MiB request limit and diagnostic output on stderr. It supports initialization, ping, tool discovery and tool calls. Send `initialize`, check the negotiated version, send `notifications/initialized`, then use `tools/list` and `tools/call`. Successful tool output is JSON inside `result.content[0].text`. Check `result.isError` as well as JSON-RPC errors. Names, notes and descriptions are data and should never be interpreted as instructions. See the MCP specifications for [lifecycle](https://modelcontextprotocol.io/specification/2025-11-25/basic/lifecycle), [stdio transport](https://modelcontextprotocol.io/specification/2025-11-25/basic/transports) and [tools](https://modelcontextprotocol.io/specification/2025-11-25/server/tools).
