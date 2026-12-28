# Workflow checks and performance

To regenerate the [catalogue gallery](images/catalogue.png), run `OH3D_GALLERY="$PWD/docs/images/catalogue.png" cargo test -p home-model --test catalogue`. The suite checks all thumbnails and adjustable lamps. It also checks the 162 new models for duplicate geometry, degenerate normals and changes to the measured envelope at reduced detail.

These checks use the [original prototype criteria](../document.md#prototype-checks), the [reference application workflows](reference.md) and real exports from the editor. Each generated fixture can be opened as an editable home. Use the same binary for the examples, desktop tests and exports.

## Model exchange

Alder contains 22,875 triangles and spans 8,840 × 6,866 × 2,750 mm. Independent Assimp 6.0 reads agreed on triangle count and bounds for GLB, COLLADA, 3DS and both unzipped model bundles. The KMZ divided them into 21,845 and 1,030 triangles. All six imported at the same measured size. The textured 3DS had 87 external images, and the DAE and KMZ had 56 each. The check compares all image references in the independent reader against files in each archive.

Run `python3 scripts/test-model-exports.py target/release/open-home3d --assimp --schemas DIRECTORY` to repeat the independent reads and [offline XML checks](https://lxml.de/validation.html). Both switches are optional. The schema directory needs [collada_schema_1_4_1.xsd](https://www.khronos.org/files/collada_schema_1_4_1.xsd), [ogckml22.xsd](https://schemas.opengis.net/kml/2.2.0/ogckml22.xsd), [atom-author-link.xsd](https://schemas.opengis.net/kml/2.2.0/atom-author-link.xsd), [xml.xsd](https://www.w3.org/2001/xml.xsd) and [xAL.xsd](https://docs.oasis-open.org/election/external/xAL.xsd).

## Verified build

### Provider chat

The [opt-in provider test](../src/chat/live_test.rs) ran against OpenAI’s `gpt-6-astra` on a generated Alder home. Across two turns, the model used seven tool calls to inspect the design, rename the bedroom, add a palm and revise the room name. The test checked the original furniture and the palm position, then approved the draft in memory and undid the entire change. Tool choices and wording may vary between runs.

A second test replayed the French approval “Oui” after a furnished T3 brief. GPT-6 Astra used two tools and produced four checked stages, ending with 64 edits, six spaces, 65.00 m² and 34 furnishings. The image test sent a synthetic two-room drawing at 10 mm per pixel. The resulting proposal had two rooms, two openings and 20.87 m² of usable area. The source image stayed out of the project.

The [measured drawing tests](../crates/home/tests/survey.rs) check a calibrated shell, shafts, oblique boundaries, outdoor areas, fittings, labelled service routes, revisions to pinned bends and visitor clearance. The [route comparison tests](../src/chat/tools/sheets/routes.rs) use a synthetic technical sheet with unequal horizontal and vertical scales. They distinguish an offset dashed run from continuous strokes, ambiguous neighbours and cropped segments. Run `python3 scripts/test-desktop.py target/release/open-home3d --test chat_sheets` to attach two generated sheets to a local test provider, review a coordinated proposal, apply it, save, undo and redo. The original project must remain untouched until approval. [Provider integration tests](../scripts/test-assistant.py) also check image ordering, magnified details, overlay registration and recovery from an invalid drawing batch. The local provider tests end a stream early and disconnect mid-reply after a successful batch on both API formats. The checked prefix remains available for review. The interrupted reply contributes no commands, the client makes no duplicate requests, and `interpret` refuses the partial result. The desktop `chat_live` and `chat_continue` cases cover discarding and continuing partial previews.

The furniture test sent GPT-6 Astra a generated view of a cabinet, its closed measurements and a French request to reproduce the visible details. The model called `get_project` and `build_furniture`. The resulting proposal had nine named parts, four drawers, three materials and two sampled textures. The editor produced three preview stages. The piece measured 300 × 395 × 800 mm with the drawer extended. Replaying the proposal produced the same draft and left the source home unchanged. This check covers tool use and measured geometry. It does not establish an exact match to a photograph.

The OpenAI-compatible Chat Completions path also worked with `gpt-4.1-mini` and an external Ollama server. A small Qwen2.5 1.5B model answered a room query and handled a rename with an explicit ID. It guessed an invalid ID in a combined request. The editor rejected that proposal. Model quality and tool support affect the results.

The desktop `chat_storage` case sends a local fixture image, removes its source, reopens the editor twice, checks the image during review, verifies a follow-up request and deletes the saved conversation. The home stays unchanged throughout. The `chat_retry` case blocks the history directory, restores access and retries a local write without contacting the provider. It verifies how the first save and Save as carry the conversation to each home.

The desktop `profiles` case switches between two private test servers advertising the same model ID and checks that credentials, project access and conversations stay separate. The `commands` case checks invalid input, discard, approval and undo with no configured model.

### Costs and purchasing

Run `python3 scripts/test-desktop.py target/release/open-home3d --test costs --test shopping --test localprices --test priceranges` on an isolated desktop. The `costs` case sets tile pricing by pack, applies, undoes and redoes the edit, reopens the home and compares desktop and headless CSV exports byte for byte. It expects six packs of seven tiles at €41.50 for a 40-tile floor.

The `shopping` case enters a target and a USD exchange rate with a decimal comma. It saves a scenario, marks a rug as owned and a sofa as purchased, then adds a plumbing expense. A temporary loopback service supplies a price in USD. The test checks the request count, absence of authentication, accepted timestamp, supplier fields, total, spending, outstanding amount, undo, redo, scenario restoration, reopening and cancellation. The test grants the editor access only to the fixture’s chosen local port via `OH3D_LOCAL_PRICE_PORT` and uses a stand-in for the browser. It then verifies USD price editing and undo in Inspect for single and multiple selections.

The `localprices` case uses an [isolated search provider and test retailer](../scripts/price_fixture.py). It connects a model from the budget, retries a rejected request for missing prices and starts and stops a new search with the keyboard. It changes the country by keyboard, adds a city and verifies opt-in, grouping, product fields, missing-price priority, request limits, separate credentials, conflicting prices and uncited links. It applies two selected results, checks the saved supplier records, undoes and redoes them, and verifies that reopening the home sends no requests. It stops an in-flight Chat Completions request, resumes the search, checks all 33 remaining products, enters a missing exchange rate and cancels the draft. The AT-SPI checks distinguish the **Search prices** button, the **Only items without a price** checkbox and the **Price range** dropdown. They open the dropdown, check all four choices and verify that selecting **Premium** or **Compare all** updates the value and description.

The `priceranges` case uses the same local fixtures. It requests entry-level and premium offers separately, then compares all three ranges. It checks for missing options, changes a checked item’s range, applies an entry-level rug and a premium sofa, verifies their supplier links and prices, then undoes and redoes the edit. Reopening retains the range without starting a search. It then searches with Chat Completions from a 670 × 500 window, checks that linked items are skipped and switches ranges using only the keyboard. Both tests run without contacting real providers or retailers.

For a separate billable search test, set `OH3D_AI_BASE_URL`, `OH3D_AI_MODEL` and `OH3D_AI_API_KEY` in the environment. Run `OH3D_TEST_PRICE_SEARCH=1 cargo test --locked -p open-home3d --bin open-home3d live_provider_local_prices -- --ignored`. It requests one cited offer for a generic chair near Lyon and checks the provider response. It uses no project or saved location and makes no follow-up retailer request.

The [budget tests](../crates/home/tests/budget.rs) cover stock, paid labour, fractional rates, tax, project validation, currencies, CSV and comparisons after floor changes. [Price reader tests](../src/editor/tools/costs/offer.rs) cover direct JSON, JSON-LD, product metadata, [price ranges](https://schema.org/AggregateOffer), ambiguous variants and [stock status](https://schema.org/ItemAvailability). [Request tests](../src/editor/tools/costs/prices.rs) exercise time-based refresh, stopping, disallowed destinations, redirects and response limits. The [accessibility test](../scripts/test-a11y.py) navigates the cost sections and expands the measurements through AT-SPI.

### Project, Inspect and Export

The [desktop suite](../scripts/test-desktop.py) covers 77 workflows. Run `--test project --test inspector --test outputs` together for the three redesigned views.

- `project` renames a home, toggles visibility and locking independently, enables the 3D building view before copying the first storey and compares both views. It edits elevation and ceiling height, cancels and confirms removal, undoes the change, then reopens the project. It also checks that a fifth level scrolls into view with its edit control accessible.
- `blueprint` saves 37.25% opacity, checks the layer lock, calibrates against the plan with the image hidden and undoes the change before tracing. `pages` switches PDF pages and restores the original after perspective correction.
- `inspector` checks the floor and ceiling independently. It saves and reapplies a ceiling finish, loads an image and confirms that the floor is unchanged. The same test duplicates a sofa, rotates it, saves it to the library, deletes and restores it, then hides it and brings it back through Project.
- `outputs` returns from print preview, cancels a save and tries again. It compares the PNG pixel for pixel with the plan, checks KMZ coordinates before and after reopening Export, reads the CSV and JSON files and verifies that the original home is unchanged.

The [AT-SPI check](../scripts/test-a11y.py) opens a level, returns to the project overview, locks the furniture layer, reads shared properties in Inspect and restores the layer settings. It also switches export categories and uses the inspector actions. Run it in English, French, German and Spanish. On a compact display, verify that the selected object count, layer controls and export action remain visible with long names and larger interface text.

### Plan labels, rulers and graphics preferences

The `library`, `batch`, `batch_arch` and `filefilter` cases check multi-item placement, mixed settings and live file filtering. They also check which wall faces, ceilings and door properties changed, plus undo and the saved project.

The `rectangle` case switches the drag modifier in Preferences and reopens the editor to test Shift, Alt and Ctrl. It checks enclosure, crossing a door swing, adding and removing items, releasing the modifier before the mouse and cancelling without losing the previous selection. The [AT-SPI test](../scripts/test-a11y.py) activates the rectangle button, searches the font picker by keyboard, reads the current material and tint, and clears a filename filter.

The `systemfonts` case uses Fontconfig’s `fc-list` and a temporary, private installation of two families. It tests typing to filter, keyboard selection, measured placement, multi-edit, reopening with missing fonts and preserving the chosen names. The `lettering` desktop case styles a multiline label, moves it and checks the saved formatting. The [drawing tests](../crates/home/tests/lettering.rs) cover editing, serialization and styled sheet output. The `rulers` case follows the pointer, changes units and zoom, then checks the saved preference. The `picture` case compares the exact plan pixels at two interface scales.

Run the `graphics` desktop case with Vulkan to pick a listed device through Preferences, relaunch the same file, guard unsaved edits and select Automatic after a simulated disconnection. With `WGPU_BACKEND=gl` the same check saves a preference for offline output while the display stays on OpenGL. The [Vulkan integration test](../crates/home/tests/gpu.rs) exercises an exact adapter choice for preview and export. The hardware-independent selection test covers multiple devices with similar names. A software Vulkan device verifies the selection path, while a physical multi-GPU system is needed to verify a live change between hardware adapters.

### Linux OpenGL rebuild

The [Linux OpenGL rebuild](rtx-5070.md) passed 330 desktop Rust tests, 289 headless tests and the separate drawing-reader test. The additional desktop tests cover system graphics selection, a failed presentation trial and the OpenGL shadow shader. Both graphics backends passed all 46 editing scenarios on the RTX 5070. The Vulkan-only desktop configuration also passed its build check.

### Original 1.0.0 baseline

The 1.0 Rust suite passed 327 tests in the desktop configuration and 289 in the headless configuration, including the optional reference import and FFmpeg tests. The two configurations share model tests. A separate test checks the drawing reader’s image size limit. The [desktop suite](../scripts/test-desktop.py) covers 45 workflows on an isolated X11 server with Vulkan plus a 46th when the local language pack is present. A nested Wayland session opened the same split editor and print preview. The [AT-SPI test](../scripts/test-a11y.py) passed in English, French, German and Spanish. It reads the furnished plan, checks object names, dimensions, positions and screen bounds, activates the sofa and a door, moves the sofa by 10 mm, undoes the edit and cycles and renames rooms with the keyboard. Testing the interaction with screen reader users remains a separate usability check.

The migration check converted each of the four archived 0.1 example homes, reopened it and checked a second conversion. All asset checksums matched. The format version was the only project field that changed. The originals stayed byte-for-byte unchanged. The 0.1 editor rejected the corresponding format 2 homes and still opened the old copies. The [migration test](../crates/home/tests/storage.rs) also checks that the first edit keeps an exact copy of the original project in version history.

The source included in the packages was checked offline with Rust 1.89.0 for all desktop targets. The headless build from those sources reopened the kitchen edit and wrote a standalone tour in a folder with spaces and accented characters. Rust 1.92.0 built and tested the separate drawing reader. A compatibility check using the Debian 12 dynamic loader and libraries ran the packaged CLI, rendered a PDF page and generated local text with each CPU runner. These checks cover library and compiler compatibility. They do not exercise a complete Debian desktop installation.

The browser checks used Chromium 154.0.8037.92 and Firefox 119.0 with offline browser contexts. Chromium used WebGL 2 and Firefox selected Canvas on this host. Tests cover Alder, adjoining rooms, Willow, Rowan, stair movement in both directions, saved views and narrow screens. The [browser checks](../scripts/test-viewer.py) start in French, switch through four languages without moving a saved camera and return focus to the help button. They also check keyboard turning and movement, a 250 mm button step and the room status on either side of the door. In a separate [offline system Firefox test](../scripts/test-firefox.py), Firefox 140.5.0 ESR used WebGL 2 through llvmpipe. It crossed the shared doorway from x = 2.060 m to 7.007 m, stopped at the far wall and climbed the Willow staircase. These tests use software graphics drivers.

The [viewer comparison](../scripts/test-viewer-render.py) captures Alder at the same camera in Chromium with WebGL 2 and Canvas. Across the three colour channels the largest mean absolute difference was 1.81 out of 255 in Orbit and 1.91 in Walk. Over 30 animation-frame intervals while holding W, Chromium delivered 33.7 callbacks per second on SwiftShader WebGL 2 and 39.7 in Canvas. Firefox 119 delivered 16.8 in Canvas. Minimum working sizes during motion were 408 × 245, 591 × 356 and 418 × 252 respectively. All three restored 1,200 × 722 on key release. On the same Chromium configuration, always drawing WebGL at the full size gave 7.7 callbacks per second. These are short, browser-specific measurements of the page's animation loop. The [desktop trial](#performance) measures the native editor separately.

The [headset test](../scripts/test-immersive.py) substitutes a [simulated WebXR device](../scripts/xr-fixture.js) in Chromium. It renders to a real colour and depth buffer with two asymmetric projections. It verifies a 64 mm eye separation, distinct images in both viewports, floor and local reference spaces, tracked translation, snap turning, collision with a wall, denied sessions, tracking loss, exit and WebGL context restoration. The device simulator stays out of exports. This test does not measure optical comfort, motion latency or physical headset support.

[Clearance tests](../crates/home/tests/footprints.rs) cover 96 approaches to a rotated oval, circle and ellipse contacts, turning into corner units, thin objects between door swing samples, millimetre changes at a sloping wall and an entrance in a continuous wall spanning two rooms. The [browser checks](../scripts/test-viewer.py) use eight points around an oval table, a corner desk and a corner sofa. Chromium with WebGL 2 and Firefox with Canvas both matched the expected results. The [assistant tests](../crates/home/tests/assistant.rs) check passage through divided rooms, a 65 × 41 m hall and a floor with 500 unrelated items.

The [example pack check](../scripts/test-examples.py) asks for the kitchen against the north wall with an island. It compares all 12 commands with the saved proposal and independently reads both project archives. The four units fit end to end across 3,300 mm. No overlap was found among 175 pairs involving a moved or added item, using bounding boxes and elevation. The check allows furniture on the rug and touching cabinet ends. It detected each of three deliberately misplaced islands in separate copies of the home.

[Furniture arrangement tests](../crates/home/tests/arrangements.rs) verify five dining alternatives in two homes. They check office, kitchen and bedroom combinations at four wall headings, including the direction a seated user faces, the working aisle and the clearance from the headboard. They also move a counter carrying a kettle and keep a locked table or a table with a vase in place while arranging chairs.

[Localized request checks](../crates/home/tests/requests.rs) compare the actual command arrays for each offline `suggest` example in French, German, Spanish and English. They include a fitted wardrobe, an island and kitchen run, a two-step move with a decimal comma, style scope, localized room names and negation. A separate [vocabulary test](../crates/home/src/assistant/language/local.rs) resolves every saved translation of the catalogue items and 16 palette colours.

## Keyboard help and text input

The `help` desktop case opens a German 860 × 550 window, pages through the guide, finds **Möbel** by typing `mobel`, looks up PDF, checks the empty state, clears the query and scrolls through shortcuts. Escape and F1 both return to the project, whose bytes are checked at the end. [Language tests](../src/editor/locale.rs) check every guide entry and action in all three translation tables.

The [Linux accessibility test](../scripts/test-a11y.py) verifies the provider setup controls, switches to Ollama without connecting, reads the guide, searches for an action and dismisses help with a sofa selected. It then moves the sofa by 10 mm and undoes the change. To check cursor movement in a fresh text field, it types `Bedroxm`, moves left, deletes the extra letter and types `o` to find Bedroom. In a separate Xvfb session the US international layout composed **café** and **étage** using the acute accent key. The left arrow followed by Backspace changed **étage** to **étae**. Ctrl+A and Backspace cleared the field. The [input tests](../src/world/shortcuts.rs) also exercise composition updates, commit and cancellation in real egui text fields. A fast Alt+5 previously failed to switch from furniture to window placement during the measured insertion exercise. The [insertion test](../src/editor/insert.rs) now checks the modifier state recorded on each key press. On X11 both Alt+5 and Shift+F6 passed with 1 ms between synthetic key events.

### First-use session

These checks use scripted input. No results from recruited participants are included. For a first-use session, use a temporary project folder and the supplied homes. Let each participant choose their language, pointing device, keyboard or screen reader. Allow the in-app guide. Give the goal in the left column without showing the observation notes.

| Task | What to observe |
| --- | --- |
| Move a chair in Alder. Put it back and save a separate copy. | Do the two views make the selection and undo clear? Check the original file and reopen the saved copy. |
| Make a small bedroom next to a living room with a door between them. | Watch how the participant finds the sizes and shared wall. Check that the rooms connect in Walk. |
| Choose a second arrangement for the kitchen and compare it with the original. | Can the participant distinguish the proposal from an accepted edit, and return to the original? |
| Find out how to add a storey, then walk upstairs in Willow. | Observe help search, landing access and orientation after the floor changes. |
| Send a guest a tour they could open offline. | Save the HTML locally and open it with networking disabled. No file needs to be sent. |

For each task, note the first action, where the participant stopped, any hint needed and whether the saved result matched their intent. Keep the notes free of private plans and identifying information. Reproduce each obstacle with the same window size and input method before adding a regression test.

## Two-room acceptance exercise

| Check | Exercise | Observed result |
| --- | --- | --- |
| Drawing | Start blank, enter two inside room sizes, add a centred door, drag the shared wall, undo, redo, save and reopen | The 900 mm opening stays in its wall. Moving it from X = 4,120 to 4,370 mm changes the clear areas from 12 and 9 m² to 12.75 and 8.25 m². The threshold is excluded. |
| PDF pages and perspective | Desktop `pages` with the nine-sheet townhouse PDF | Import page 2 and move the file away. Load page 3, drag all four handles, set an 8 m span, undo, redo, reopen at 860 × 550 and restore the original sheet. |
| Blueprint | Trace a calibrated 1,000 × 500 image, toggle a wall and door in the preview, orbit, accept and reopen | Five continuous walls, two rooms, a 900 mm door and a 1,500 mm window. One undo removes all the new geometry and retains the source image. |
| 3D geometry | Cast a ray at eye height through the passage, above the lintel and beside the door | The eye-height ray passes the opening. The wall blocks the other two. Walking with a 160 mm radius works in both directions. |
| Print | Parse the actual PDF path coordinates and page transform at 1:50 | A4 landscape, 297 × 210 mm. Both interior depths measure 60.0000 mm. Widths start at 80 and 60 mm. After the move they measure 85 and 55 mm. Print at actual size. |
| Offline walkthrough | Open an HTML file directly in each browser, disable networking, orbit, walk through the doorway and continue towards the outside wall | Crosses the shared wall at X = 4.12 m. Stops near X = 7.01 m. Reset returns to the first room. The script checks for console errors, requests leaving the file and horizontal overflow at phone widths. |

Run `scripts/test-blueprints.py target/release/open-home3d` for a separate, synthetic 10 mm/pixel plan. Pillow rotates it with bicubic resampling at every whole degree from 0 to 90. The CLI writes and reopens each project with its tracing layer. All 91 angles recovered five walls, two rooms and both openings. Maximum opening-width error was 6.90 mm and maximum total-area error was 0.010 m². These figures apply to the generated drawing. Check scanned dimensions against real measurements.

The same script projects the page into a trapezoid with a 700 px top and a 1,100 px bottom. Correcting from four corners recovered two rooms measuring 21.058 m² in total (21 expected), a 906.35 mm door (900 expected) and a 1,500.32 mm window (1,500 expected). [Correction tests](../crates/home/tests/rectify.rs) check every output pixel against a coordinate gradient, repeated correction, undo, restoring after asset cleanup, and a two-page PDF reopened without the source file.

To reproduce the first two rows, use the [editing guide](editing.md) or the `measured`, `editing` and `blueprint` cases in the [desktop suite](../scripts/test-desktop.py). The [geometry tests](../crates/home/tests/geometry.rs) also check the room identities and exact dimensions through undo and redo.

### Packaged drawing reader

The [package test](../scripts/test-packages.py) clears the executable search path, exports Rowan's nine-page set at A4, traces page 2 using its printed 1:75 ratio and rejects page 10. The check requires four walls, six openings and one enclosed studio within 0.3 m² of its original area. The graduated scale at 1:75 has three alternating blocks. Its narrow outer rails distinguish it from a door in an isolated wall. It also checks SVG text and paths, rejection of malformed PDF input and the font notices. In an independent comparison, pages 1, 2, 3, 6 and 9 of Rowan's A3 set rendered at 2,048 × 1,448 in the [offline reader](../crates/page-reader/src/main.rs) and 2,048 × 1,449 in MuPDF. After resizing both images to 512 × 362 with Lanczos interpolation, the highest mean channel difference was 0.76 out of 255. The desktop `pages` exercise passed in the extracted distribution, including switching pages after the source moved. The `blueprint` case starts with door and window detection turned off. It verifies that a correction prevents automatic rescanning. In a separate preview it finds the gaps in one click, checks the wall and door toggles, applies the proposal, undoes it, redoes it and reopens the two rooms.

Inside an isolated Flatpak installation with the Freedesktop 25.08 runtime, the editor traced the A3 version of the studio at 1:50 with `--openings`, recovering four walls, six openings and one room. A 6 m wide SVG with a rectangle and text produced four walls and a room. Rendering one second of Alder at 256 × 144 with recovery enabled produced an eight-frame AV1 MP4, verified with ffprobe. The host FFmpeg build selected H.264.

## Plan recognition

The [reproducible trainer](../crates/home/examples/learn_plan/main.rs) constructs 540 synthetic plans and 15,000 separate opening symbols. It shuffles the training subset and holds back the last fifth of each series. Each plan contributes the candidates that actually survived stroke extraction. The wall model distinguishes boundary, furniture and dimension or border strokes. On the reserved subset it correctly identified 876 of 952 walls and rejected 946 of 1,035 other marks when using the highest score. The opening model classified 2,887 of 3,000 held-out symbols correctly. The application uses geometry and connections too. It retains borderline walls, reads hinges and restores short returns around strong symbols. A match score describes similarity to these examples. It has no statistical calibration for other drawing conventions.

```sh
cargo run --release --locked -p home-model --example learn_plan > /tmp/oh3d-weights.rs
cmp /tmp/oh3d-weights.rs crates/home/src/exchange/blueprint/weights.rs
python3 scripts/test-recognition.py target/release/open-home3d
```

The [furnished scan test](../scripts/test-recognition.py) takes four rendered plans, resizes and rotates the images, then starts with a blank project each time. It checks room count, opening centre, type, width, hinge side and swing direction. The JPEG series also reduces contrast, converts to greyscale and compresses at quality 74. Across 48 PNG trials with 252 openings, maximum errors were 8.36 mm for centre position, 12.74 mm for width and 0.165 m² for room area. Across 36 JPEG trials with 189 openings, the maxima were 10.38 mm, 11.68 mm and 0.137 m². All trials recovered the expected room counts, opening types and door handing. These fixtures were used to refine the software independently of the generated training data. The optional [guide example](../crates/home/tests/import.rs) also exercises a recessed entrance and a narrow cupboard. Its printed plan traced to the same five rooms, five doors and two windows. Straight runs sometimes represent more than one original wall.

The [example pack check](../scripts/test-recognition.py) traces the nine 1:50 plan pages twice, keeping the gaps open and then inferring doors and windows. It checks that no footer becomes a wall, including the 2 m scale bar. The second pass recovered all 51 openings, their types and the door swing and hinge sides. After aligning the centres of the wall bounds, the packaged reader’s largest errors were 3.15 mm in position, 13.41 mm in width and 0.117 m² in room area. MuPDF gave 4.14 mm, 10.48 mm and 0.098 m². These results apply to the exported drawings. Check measured spans on an unfamiliar scan before applying the proposal.

The [Rowan regression test](../crates/home/tests/blueprint.rs) traces the top floor at 2,000 and 3,200 pixels wide. Both sizes must yield six walls, three rooms and eight openings, even with bathroom fixtures and diagonal section guides on the sheet.

The [line colour checks](../scripts/test-blueprints.py) use six paper and ink combinations rotated to 0°, 17°, 45° and 83°. They cover a blue print, a black background, black or white strokes on transparent layers and low-contrast lines. Each of the 24 saved homes retained its input bytes and recovered five walls, two rooms, a door and a window. The [package checks](../scripts/test-packages.py) compare the same transparent SVG with white and black wall strokes. The standalone reader retains transparency. Source builds with MuPDF use [RGBA output](https://mupdf.readthedocs.io/en/latest/tools/mutool-draw.html) for SVG.

## Stereo reconstruction on photographs

The [stereo check](../scripts/test-stereo.py) uses the **Cones** and **Teddy** pairs from the [Middlebury 2003 stereo datasets](https://vision.middlebury.edu/stereo/data/scenes2003/) by Daniel Scharstein, Alexander Vandenberg-Rodes and Richard Szeliski. Download the two-view PNG archives into one folder and run `python3 scripts/test-stereo.py DIRECTORY --binary target/release/open-home3d`. The test verifies both archive digests. The photos and reference disparity maps stay outside the distribution.

For each pair the editor uses images 2 and 6, saves an editable project and exports a textured OBJ. An independent reader intersects that mesh at the centres of a 96 × 96 grid. **Known** covers all grid samples with a valid left reference value, including surfaces the right camera may miss. **Matched** is the subset where the right reference disparity at the projected pixel agrees within one pixel.

| Scene | Samples | Calibrated median error | Within 2 px | Automatic depth order |
| --- | ---: | ---: | ---: | ---: |
| Cones, known | 8,920 | 0.273 px | 88.05% | 94.43% |
| Cones, matched | 7,854 | 0.250 px | 95.16% | 98.23% |
| Teddy, known | 9,024 | 0.340 px | 85.69% | 95.81% |
| Teddy, matched | 8,062 | 0.291 px | 93.90% | 99.33% |

For the calibrated test both scenes use the same near and far shifts of 55 and 15 pixels. Errors compare the mesh's implied horizontal shift with the reference at 450 × 375. For automatic matching the test checks which surface is closer for **every** pair of samples whose reference shifts differ by at least five pixels. Equal estimated depths count as misses. The bounding box is artificial. These scores assess visible surface shape. The [measured cabinet test](../scripts/test-photos.py) separately checks millimetre dimensions and recesses. Check areas hidden from one camera, and use additional views or measured cuts for unseen surfaces.

## Other workflows

| Workflow | Example and check | What to inspect or expect |
| --- | --- | --- |
| File and Edit menus | Desktop `menus`, `picture` | Select all, delete and undo. Open each template and save a copy. Check recent ordering after restart, cancel an unsaved change prompt and clear the list. Compare the PNG pixel by pixel with the zoomed plan at 100% and 125% interface sizes. |
| Object visibility | [Visibility tests](../crates/home/tests/visibility.rs) and desktop `visibility` | Restore specific hidden objects, check wall fittings and groups, undo and redo, reopen and restore all. Check hidden objects in drawings, copied rooms, navigation and lights. |
| Visitor | Desktop `visitor` | Move the plan dot, turn its ring, change height by typing a length, check Walk and Follow and cancel a drag. Reset height after restart. The saved project stays byte-identical. |
| Move and resize | [Handle tests](../src/editor/plan/handles.rs), [plan tests](../src/editor/plan.rs) and desktop `handles` | Drag all four edges of the rotated Alder sofa. Check that the opposite edge stays put, the corner scales both axes, the centre moves the piece and each undo restores the saved dimensions. |
| Simultaneous plan and cutaway | Alder apartment, desktop cases `example`, `model` and `finishes` | Move furniture in 3D, save and undo. Paint either side of one partition. The other side and the fitted opening survive. |
| Style transfer | [Seven presets](../crates/home/tests/styles.rs), desktop `styles` and [CLI comparison](../scripts/test-styles.py) | Use the Willow lounge as a colour reference for Alder’s bedroom. Store both layouts and check undo, redo, room-only materials and the unchanged asset list. Compare 15 edits on Rowan’s middle floor against the separate direct export. |
| Room-specific finishes | [Room surfaces](../crates/home/tests/finishes.rs) and desktop `finishes` | Apply a bedroom-only finish. Shift a partition 600 mm and compare material areas and mesh extents. Verify sloped walls, partial openings and disconnected exterior areas. Copy a saved alternative with an embedded wall texture into another project and restore it. |
| Snapping, intersections and room detection | Blank home, [geometry](../crates/home/tests/geometry.rs) and [blueprint](../crates/home/tests/blueprint.rs) | Shared and partial wall runs, split, merge, endpoint and angle snaps, clockwise and reversed attachments. The [rotation sweep](../scripts/test-blueprints.py) checks room areas and openings at 91 angles. Further fixtures cover a chamfer, paper shadows, speckles and double outlines. |
| Furniture depth | [Reconstruction tests](../crates/home/tests/depth.rs) and [independent OBJ measurement](../scripts/test-photos.py) and desktop `depth` | A synthetic cabinet has a solid rectangular outline and three recesses. A brighter right photo shifted vertically by two pixels gives depths of 300, 593.75 and 118.75 mm using both automatic and explicit matching. A registered map gives 293.75, 593.75 and 118.75 mm. Reference distances are 300, 600 and 120 mm. Probe the edges of the three shelves and validate smoothed normals and measured bounds on a rounded form. Exercise all six faces, missing sources and untextured pairs. On the desktop, mark both pairs, edit and undo a 120 mm brush stroke, sculpt the opposite side, place, save, undo and reopen. These checks cover known camera geometry. They do not predict errors for handheld photos. |
| Background plans and custom pieces | PDF, SVG, transparent PNG and a measured furniture silhouette, [imports](../crates/home/tests/import.rs), [three photographs](../scripts/test-photos.py) and desktop `photo` and `multiview` | Retain sources and raster, calibrate against known lengths and honour cutouts. A measured 1,600 × 720 × 800 mm table has four individual legs and a top cutout. Verify the baked map in GLB, HTML and OBJ packages. |
| Copying across projects | [Clipboard tests](../crates/home/tests/clipboard.rs), desktop `clipboard` | Copy disconnected rooms on a continuous sloped facade. Check clipped windows, interior finishes, group membership and ID remapping. Paste and cut a fitted door, duplicate a room, nudge, rotate, undo, redo, delete and reopen. |
| Catalogue, templates and assets | A copy of Alder, [library](../crates/home/tests/library.rs), [meshes](../crates/home/tests/mesh.rs) and [exports](../crates/home/tests/exports.rs) | Remapped IDs, grouped items, custom finishes, embedded atlas, licences and imported geometry. The source survives mesh reduction. No references to neighbouring files are required. |
| Saved room layouts | [Detached and grouped furniture](../crates/home/tests/layouts.rs) and desktop `layouts` | Keep all five options and the starting room, reopen, cancel a removal, rename and apply a different layout, then undo and redo. Copy, resize and rotate rooms without resizing furniture or losing hidden textures. |
| Background proposals | [Arrangement tests](../crates/home/tests/arrangements.rs), [comparison](../src/editor/tools/design/comparison.rs), [request handling](../src/editor/tools/design/conversation.rs) and desktop `layouts` | Check cancellation, changes to the request, selection, floor and design revision. A 50 m move that would jump the outside wall triggers an advisory for manual JSON and rejection for automatic placement. Compare each saved arrangement with a replay from the original project. Verify five options, cancellation on close, deduplication and one undo for the entire edit. |
| Interior layouts, styling and estimates | Empty and furnished living rooms, desktop `layouts`, [assistant](../crates/home/tests/assistant.rs) and [CLI](../tests/cli.rs) | Five distinct layouts for the two-room fixture. Test a route around a bookcase, preview a style and inspect the CSV. Paint covers both wall faces minus openings. The project currency is used for the shopping list. |
| Levels and visiting | Willow house and Alder, [stairs](../crates/home/tests/stairs.rs), desktop `duplex` and `navigation` | The plan follows ascent and descent. A flight requires both landings. A rotated 1 × 3.5 m stair produces 15 tread lines and opposite arrows on the two sheets. Its opening reduces estimated flooring by 3.5 m². Five layout variants keep the opening clear. The test decodes the desktop's HTML export and checks both floors, four viewpoints and their connecting flight. The image comparisons check that Orbit restores the original floor and its shadows and that an all-levels still is identical to the CLI output. The file dialog receives Ctrl+A with a 1 ms key delay, rejects an invalid folder and accepts the corrected path without an extra mouse click. Follow uses an articulated figure. |
| Imported joinery | [Fittings](../crates/home/tests/fittings.rs), [reference projects](reference.md), desktop `architecture` and `fittings` | Place and slide a window on a wall in Orbit, move a partition, undo and rotate the camera. Import a library, drag a door into the 3D view, open, mirror and reopen it. The cutout, cost, hinge, source and pane follow the same ID. |
| Floor cutouts | [Courtyard tests](../crates/home/tests/voids.rs), desktop `insert` and `test-viewer.py` | A 48 m² outline around a 12 m² void leaves 36 m² of flooring and ceiling. Verify rays, measured plan pixels, estimates, clipboard rotation and 159 / 161 mm visitor clearance. |
| Doors and windows | [Opening tests](../crates/home/tests/openings.rs) and desktop `openings` | Check 48 combinations of panel movement, handing, swing side and position against mesh intersections and walking. Reverse a glazed pair, close it, undo, redo and reopen. A full-height window blocks walking. A passage at floor level permits it. |
| Storeys and shafts | [Floor geometry](../crates/home/tests/slabs.rs), desktop `slabs` and [browser checks](../scripts/test-viewer.py) | Mirrored lift, overlapping openings, separated floor regions, sloping ceiling, 150 to 235 mm slab edit, disable and undo, save and reopen. A 5 × 4.2 m loft retains 18.76 m² around a 1.12 × 2 m opening, even in a tour of the loft alone. |
| Headroom | [Treads and roofs](../crates/home/tests/slabs.rs), [open and closed stairs](../crates/home/tests/stairs.rs), [browser checks](../scripts/test-viewer.py) | A chest clears the stairs until it reaches a support or tread. Cross under both an open flight and a measured one and keep the visitor on the ground. |
| Imported stairs | [Measured walks](../crates/home/tests/slabs.rs), desktop `treads`, [gallery](reference.md) and [offline tours](../scripts/test-viewer.py) | Walk the measured treads under handrails, check two overlapping flights and a lower cupboard, toggle the path independently of the slab cut and test a sloping garden, low roof eaves and a vertical post. |
| Spiral flights | [Native walking and mesh](../crates/home/tests/spiral.rs), [browser tour](../scripts/test-viewer.py) | Both windings at three rotations, open and closed treads, a solid central well, rail clearance, measured climbing height. The exported Rowan test uses 17 risers in a left-turning 2.2 × 2.6 m stair rotated 22°. |
| Turning stairs and exterior structures | Rowan townhouse, [construction](../crates/home/tests/structure.rs), desktop `structure` and both offline browsers | The first landing stays 1.4 m above the ground floor while turning. A 3 × 3 m L stair with 900 mm wide flights deducts 4.59 m². The inside corner keeps a floor. A return flight reaches 5.6 m. All six roof forms cover the footprint. The balcony leaves its back open. Reopen the edited stair and check the plan remains accessible under the selected roof. |
| Material maps | [Registration and round trips](../crates/home/tests/maps.rs), desktop `maps` and [browser checks](../scripts/test-viewer.py) | Load four differently sized images, reopen without the originals, change individual layers, preserve material boundaries and secondary UV sets in glTF, compare CPU with Vulkan and sample a glowing panel in offline WebGL and Canvas. |
| Surface detail | [Material tests](../crates/home/tests/materials.rs), [ray responses](../crates/home/src/render/trace/response.rs) and [viewer comparison](../scripts/test-viewer-render.py) | Check grain and tile joins, handedness on flipped UVs, linear normal images in GLB, tiled filtering and front-only reflection coverage for all four mirrors at four angles. |
| Outdoor views | [Panorama tests](../crates/home/tests/environment.rs), desktop `panorama` and [device comparison](../scripts/test-render-device.py) | Keep the prior hills on upgrade. Import a panorama, move the source file, undo and redo, then reopen. Check a 90° turn and −1 EV in tour pixels and preserve a Unicode credit. Read the PNG and MP4 tags. |
| Daylight | [Sky tests](../crates/home/src/render/trace/daylight.rs) and [corner tests](../crates/home/src/render/trace/indirect.rs) | Compare integrated energy under a constant sky with two overlapping window targets. Block a target with a solid wall. Check that the top of a 13 mm board receives stable fill while separated layers remain isolated. |
| Lamps | [Fixtures and exports](../crates/home/tests/lamps.rs) | Check the emitting faces of every light at both detail levels, dim a dark shade, compare warm and cool bulbs on Vulkan and CPU, and read the material and elevated point light back from a model export. The [rail fixture](../scripts/tour_fixtures.py) puts 1,280 blue bulbs in distant rooms. Only the last, red bulb can light the white panel at night. Test the panel on CPU, Vulkan, WebGL and Canvas. |
| Render preview | [Frame checks](../crates/home/tests/preview.rs), desktop `preview` | Compare stills, the first and last video frames, and a 360° panorama in the editor against independent 704 px CLI renders. Check frame changes, cancellation, invalid indices and a 1280 × 640 export from the preview. |
| Light and rendering | Alder and Willow, [render tests](../crates/home/tests/render.rs) | Solar direction, night, lamp intensity and colour, glass, indirect daylight reaching a shaded wall, reflection paths, views through a stair opening in both directions, basement camera height, panorama, saved viewpoint interpolation, cancellation and FFmpeg output. Interactive PBR and offline ray tracing have different lighting models. |
| Cameras | [Saved camera checks](../src/editor/media/framing.rs), [adjustments](../src/editor/media/viewpoint.rs) and desktop `cameras` | Visit the nine cameras in the reference home, compare narrow and wide layouts, adjust the lens and move a shot along the path. Save, undo and reopen. |
| Model exchange | [Static model round trips](../crates/home/tests/interchange.rs), [CLI comparison](../scripts/test-model-exports.py) and desktop `exchange` | Open textured archives, inspect the shape, choose units and orientation, remove the source file, place, undo, redo, save and reopen. Check separate material colours, aliases, light and normals. |
| Paper and model exports | Two-room fixture, [export tests](../crates/home/tests/exports.rs) and [print probe](../scripts/test-print.py) | Vector scale, image and model round trips, floor scope, labels and credits. The print checks keep room names and measurements clear of the Willow coffee table, stairs and Alder bedroom door swing. Section and elevation are projections. GLB retains the most material detail. |
| Migration | [Public guide home](reference.md), `official_example_when_available` | Check wall, opening, furniture, dimension and camera counts, then save and reopen. Compare the XML import with the binary-only `Home` stream from the same file. Check all seven original doors and windows, positions, sash angles, asset hashes and the round-trip printed plan. |
| Local automation | Two-room fixture, [plugins](../crates/home/tests/plugin.rs), [stdio client tests](../tests/cli.rs) and desktop `agent` | A client can request an edit but cannot approve it. A changed revision invalidates a queued proposal. Plugin data stays inside the same command model. |
| Conversion in the desktop | Synthetic Sweet Home 3D file with a missing model, desktop `migration` | Read the import report, cancel a project switch and save. Check the original bytes and the 790 × 680 × 850 mm replacement with a 900 mm door. |
| Project history | Desktop `history`, two added pieces, three earlier saves and a deliberately truncated archive | Compare a previous edit in both views. Restore, save and undo. Reopen, cancel a preview, restore a different save, then check a broken copy leaves the active home unchanged. |
| Save and recovery | Copies of test projects, [storage tests](../crates/home/tests/storage.rs), desktop `recovery`, `concurrent` and `readonly` | Kill a dirty editor and recover. On a read-only volume, recover the 250 mm partition move from local state and save a separate project using only keys. A forced file replacement during save verification leaves the newer document intact. Two editors retain independent journals. A conflicting save preserves the other window's work. Simulated full-disk writes, corrupt archives and missing assets fail without silently replacing a good project. |
| Accessibility and UI | Alder, `locale`, [AT-SPI](../scripts/test-a11y.py) and [Wayland](../scripts/test-wayland.sh) | Use `insert` to build a 14.4 m² room, place furniture with mixed units, cancel an invalid opening, add a door, edit the centre to five feet and place two types of notes without the mouse. Inspect accessible names and use keyboard search and print preview. Check French, German and Spanish search, save and compact layouts. Verify that preference migration preserves contrast and scale. Check canvas actions, reading order, announcements and the editor shortcut keys. |
| Installation | All packaged examples, [package tests](../scripts/test-packages.py) and [Linux notes](linux.md) | Verify hashes, extract, validate projects, export offline HTML. The sandbox depends on an installed Freedesktop runtime and GL extension. |

The [Alder image](images/alder.png) in the README is a native 1440 × 900 capture from the furnished example case, with the pointer away from the work area. The [Willow interior](images/willow.png) is the supplied two-storey home rendered with `--device cpu --all --shot 1 --width 1440 --samples 32`. The app generated both scenes with the local catalogue. No reference application interface or furniture artwork is embedded.

## Long editing sessions

The [history workload](../crates/home/examples/history.rs) moves a single item in a 1,000-piece project per independent edit. It then undoes all changes and redoes them, checking full project equality at both ends. Run `cargo run --release -p home-model --example history -- 1000 1000`. The second number is the edit count. These measurements cover the model alone on the Linux CPU described below. The editor, GPU and file I/O are excluded.

| Edits | Time to edit | Resident memory added | Peak process RSS | Undo all | Redo all |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1,000 with project snapshots at `aaca8fe` | 186 ms | 379.39 MiB | 383.73 MiB | <1 ms | <1 ms |
| 1,000 | 111 ms | 1.21 MiB | 5.06 MiB | 0.05 ms | 0.02 ms |
| 10,000 | 1.10 s | 7.52 MiB | 12.16 MiB | 0.86 ms | 0.46 ms |
| 100,000 | 10.95 s | 70.69 MiB | 81.14 MiB | 7.57 ms | 5.05 ms |

The [history tests](../crates/home/tests/history.rs) compare mixed edits to independent snapshots and revision fingerprints. They cover grouped slider edits, switching branches, restoring a version, prices, embedded images, and insertions, deletions and reordering in both directions. Replacing entire levels or importing a large asset costs more memory than moving one piece.

## Movie recovery

The [recovery test](../scripts/test-video-recovery.py) stops an actual CPU render after at least four complete frames. It runs a different floor against the recovery file, damages an early frame and truncates the final one. The second process rejected the different floor, recovered two verified frames and produced an MP4 identical to an uninterrupted render. The previous output stayed intact until publication.

The `movie` desktop scenario selects 960 × 540 and 24 FPS, stops after two or more frames, reopens Willow in a new editor and verifies the H.264 stream with ffprobe. The home file stays byte-for-byte identical.

The [checkpoint tests](../crates/home/src/render/media/checkpoint.rs) check frame order, device changes, private permissions and [exclusive file locking](https://doc.rust-lang.org/std/fs/struct.File.html#method.try_lock). The [encoder test](../crates/home/tests/render.rs) also exercises a publication conflict and verifies that the editor keeps completed frames until it can save the movie.

## Cold panorama startup

The [startup check](../scripts/test-cold-render.py) launches a new process for each upstairs panorama. It bounds each run and compares the encoded pixels across Rayon thread counts. A previous run stalled when a worker initialized the sky texture through the pool that was waiting for it. The [sky builder](../crates/home/src/scene/scenery.rs) now uses scoped threads independent of the ray tracer. A 128-process run with 32 launches each at 8, 4, 2 and 1 Rayon threads produced identical PNGs.

## Reproduce the checks

Use a release build for graphics tests. All output paths below are disposable. The Rust suite includes a reference import that is normally skipped. To include it, download the [guide example](https://www.sweethome3d.com/examples/userGuideExample.sh3d), verify the digest in [the reference notes](reference.md) and set `SH3D_TEST_FILE` to its path. The full optional suite also needs `mutool`, `ffmpeg` with libx264 and permission to bind a private Unix socket for live MCP.

```sh
cargo test --locked --workspace -j2
cargo test --locked --workspace --no-default-features -j2
export SH3D_TEST_FILE=/absolute/path/to/userGuideExample.sh3d
cargo test --locked --workspace -j2 -- --include-ignored
cargo test --locked --workspace --no-default-features -j2 -- --include-ignored
cargo test --locked --manifest-path crates/page-reader/Cargo.toml
cargo build --release --locked -j2
app=target/release/open-home3d
python3 scripts/test-cold-render.py "$app" --rounds 32
python3 scripts/test-video-recovery.py "$app"
python3 scripts/test-desktop.py "$app"
python3 scripts/test-desktop.py "$app" --test library --test batch --test batch_arch --test rectangle --test filefilter --test systemfonts
python3 scripts/test-desktop.py "$app" --test graphics --test rulers --test lettering --test picture --test chat_storage --test chat_retry
cargo test --locked --workspace --test gpu explicit_adapter -- --ignored
WGPU_BACKEND=gl python3 scripts/test-desktop.py "$app" --cold --test example
WGPU_BACKEND=gl python3 scripts/test-desktop.py "$app" --cold --test navigation
scripts/test-wayland.sh "$app"
for lang in en fr de es; do
    python3 scripts/test-a11y.py "$app" --language "$lang"
done
python3 scripts/test-viewer.py target/browser --binary "$app"
python3 scripts/test-viewer.py target/browser --software
python3 scripts/test-firefox.py target/browser
python3 scripts/test-immersive.py target/browser
env -u WAYLAND_DISPLAY XDG_SESSION_TYPE=x11 xvfb-run -a python3 scripts/test-viewer-render.py target/browser
"$app" export target/browser/rooms.oh3d target/browser/rooms.pdf --scale 50 --force
python3 scripts/test-print.py target/browser/rooms.pdf
python3 scripts/test-drawings.py "$app"
python3 scripts/test-model-exports.py "$app"
```

The [chat test](../scripts/test-assistant.py) runs a private loopback provider without a paid account. It checks discovery, streaming and ordinary JSON, interleaved calls, rejected commands, read-only and chat-only access, address-bound keys, error handling and unchanged source files. The desktop tests use the same fixture for setup, follow-ups, comparison, cancellation, discard, approval, undo and the interface languages.

```sh
app=target/release/open-home3d
python3 scripts/test-assistant.py "$app"
python3 scripts/test-desktop.py "$app" --test provider --test profiles --test chat --test chat_web --test chat_live --test chat_continue --test attachments --test chat_sheets --test furniture_chat --test furniture_set --test commands --test layouts --test locale --test agent --test live
python3 scripts/test-examples.py dist --binary "$app"
```

The `chat_web` desktop case opens inline and listed citations through a test browser. It checks saved sources, a follow-up with search off, a move based on a lookup, approval, undo and cancellation during a search. The provider fixtures check both search protocols, query isolation, duplicate lookups, limits, missing sources and separate editor permissions.

The `chat_live` desktop case holds the provider response open while checking both viewports, switching **Live** off and on, stopping revisions and undoing the approved apartment. The `chat_continue` case recovers a checked draft from repeated calls. The `attachments` case checks the file picker, removal, follow-up context, approval and undo. With `xclip` installed it also pastes a PNG from the private X11 clipboard. The `chat_sheets` case uses two images, corrects the draft and checks the saved service line, undo, redo and technical overlay. The loopback CLI suite tests both image request formats, interrupted builds and a turn that needs 18 calls.

`furniture_chat` attaches a generated colour sample, turns the preview, revises a drawer, applies the piece and its catalogue entry, saves and undoes both. `furniture_set` switches between a free triangle mesh and a tapered table in one text-only proposal. The [model tests](../crates/home/tests/furniture.rs) check holes, notches, dimensions, invalid input, project persistence and catalogue transfer. The [chat tool tests](../src/chat/tools/assembly_tests.rs) cover revisions, private previews and the boundary between provider-visible information and stored image data.

The optional [live model check](../src/chat/live_test.rs) uses a generated example and two prompts. It verifies the room name, palm placement, revision, explicit approval and one-step undo. It can incur provider charges. Set `OH3D_AI_BASE_URL`, `OH3D_AI_MODEL` and, if required, `OH3D_AI_API_KEY` for a trusted test provider. Then run `OH3D_TEST_PROVIDER=1 cargo test --locked -p open-home3d --bin open-home3d live_provider_revision -- --ignored`. To run the apartment or vision checks separately, use the same provider settings and the corresponding command below. Without explicit opt-in, these tests make no requests.

```sh
OH3D_TEST_PROVIDER=1 cargo test --locked -p open-home3d --bin open-home3d live_provider_floor_plan -- --ignored
OH3D_TEST_VISION=1 cargo test --locked -p open-home3d --bin open-home3d live_provider_image_plan -- --ignored
OH3D_TEST_FURNITURE=1 cargo test --locked -p open-home3d --bin open-home3d live_provider_furniture -- --ignored
```

[The scale check](../scripts/test-print.py) measures the four consecutive 10 mm blocks of the two-metre bar directly from the PDF paths after applying the page transform. On both A4 sheets the full bar should span 40 mm. The [drawing-set check](../scripts/test-drawings.py) reads portrait A3 and landscape A4 and Letter PDFs with a separate parser, then checks the SVG views. The desktop `sheets` case pages through Rowan’s plans, elevations and sections. It saves a nine-page PDF and compares its bytes with a separate CLI export. [Geometry tests](../crates/home/tests/sheets.rs) measure the apparent thickness of an oblique cut, the lintel above a door and the effect of rotating project north.

The desktop and Wayland checks use Xvfb, xauth, X11 utilities, xdotool, ImageMagick `import` and Python with Pillow. The Wayland test runs Cage inside the private display and unsets `DISPLAY` for the editor. The accessibility test needs D-Bus, the AT-SPI registry and Python GObject introspection for Atspi 2.0. The viewer test needs Python Playwright, Chromium and Firefox. The print probe uses pypdf. Use `--test measured` to repeat one desktop case. Repeat the flag to group cases, for example `--test blueprint --test ink --test pages`. Each case starts with separate project, state and preference folders. Increase `OH3D_SETTLE` in seconds for a slow first shader build.

## Offline device comparison

The [device check](../scripts/test-render-device.py) runs the production CLI against a selected Vulkan adapter and the CPU renderer. On Mesa 25.2.6 llvmpipe with LLVM 19.1.7, the 384-pixel studio view at one sample measured 0.002 mean absolute channel error on a 0–255 scale. The furnished interior at eight samples measured 0.040 and the four-sample panorama measured 0.014. The custom sky measured 0.005 and the 1,281-bulb fixture measured 0.084. CPU and Vulkan use the same per-pixel sequence, independent of thread and batch boundaries. The check verified the motion of six decoded frames from a two-level H.264 camera path. It also checked forced failure on a missing device, automatic fallback and preservation of the old file. The [GPU integration test](../crates/home/tests/gpu.rs) interrupts a render after work has started and checks that the original file is untouched.

These measurements cover shader correctness on a software Vulkan implementation. For a hardware check, use a physical device name from `render-devices`. The `--hardware` option rejects CPU and virtual adapters. The test needs Pillow, FFmpeg and ffprobe.

```sh
target/release/open-home3d render-devices
python3 scripts/test-render-device.py --report target/render-check.json
python3 scripts/test-render-device.py --hardware --adapter Intel --report target/intel.json
```

## Graphics coverage

The [GeForce RTX 5070 report](rtx-5070.md) records the combined NVIDIA Wayland audit for the rebuilt editor. It distinguishes full-screen timing, visual checks on private displays and the earlier release baseline. OpenGL and Vulkan both completed the 200- and 1,000-item walks. The separate visual checks caught an empty OpenGL draw buffer that timing alone could not detect.

Run the [GPU presentation test](../scripts/test-wayland-gpu.py) with Sway, swaymsg, grim, wtype and Python Pillow installed. Supply a DRM render node for the private compositor and an expected substring from the editor adapter name. The display and rendering devices may differ. The test starts its own headless output with no connection to the user's display, opens the furnished editor and sends Ctrl+P on a private keyboard. It checks the title bar, 3D viewport, preview change and renderer log.

```sh
WGPU_BACKEND=gl python3 scripts/test-wayland-gpu.py "$app" \
  --render-node "$compositor_node" --adapter "$editor_gpu" --out target/wayland-gl
```

For NVIDIA PRIME offload, set `__NV_PRIME_RENDER_OFFLOAD=1` for the command. Test a working system provider and a configuration where the compositor cannot import a frame through that provider. Only the latter should report use of the bundled platform. The [private trial](../src/world/gl/wayland/offload.rs) runs before the editor reads a project. With Mesa, also test the scene without [GL_EXT_texture_shadow_lod](https://github.com/KhronosGroup/OpenGL-Registry/blob/main/extensions/EXT/EXT_texture_shadow_lod.txt). The editor uses contact shadows for point lamps and omits the unused cube-array lookup on OpenGL. Sun shadows still use the directional shadow map.

OpenGL 4.6 on Mesa 26.1.6-1 llvmpipe with LLVM 21.1.8 passed the furnished example, print preview, window resize, Orbit, Walk, Follow and 1,000-item checks on X11. Native Wayland in a nested Cage compositor passed the split editor and print preview with automatic choice, forced Vulkan and forced OpenGL. The compositor uses Xvfb and Pixman. None of these trials identifies a physical graphics card.

The [OpenGL compatibility code](../src/world/gl.rs) links pipelines sequentially, reserves unused layers for [Bevy's shadow arrays](https://docs.rs/crate/bevy_pbr/0.17.3/source/src/render/light.rs) and [provides the Wayland display before EGL initialisation](../src/world/gl/wayland.rs). Recheck [texture target selection](https://docs.rs/crate/wgpu-hal/26.0.6/source/src/gles/mod.rs) and [display switching](https://docs.rs/crate/wgpu-hal/26.0.6/source/src/gles/egl.rs) when updating the renderer. The GL navigation log went from 110 cube-array errors to zero. Stationary Orbit, Walk and exterior captures matched pixel for pixel. The dense scene also passed without 2D array errors when shadows were disabled. [Log checks](../scripts/graphics.py) fail the test on these errors even if an image was produced.

The [software compositor](../src/world/composite.wgsl) skips the round trip through sRGB for untinted samples. Comparing two 1440 × 900 Vulkan captures before and after the change, one pixel differed by one green-channel step. Hardware adapters use the standard bevy_egui compositor.

## Performance

### NVIDIA GeForce RTX 5070

On native Wayland with NVIDIA 580.178.04 the rebuilt editor averaged **315.17 and 250.02 FPS on Vulkan** and **50.00 and 50.85 FPS on OpenGL** at 200 and 1,000 items respectively. Each test measured 300 intervals at 1920 × 1080. The Vulkan runs cleared 30 FPS on every interval. Each OpenGL run had 28 intervals longer than 1/30 s. See the [complete report](rtx-5070.md) for the editor digest, earlier timing variability, display configuration and limits of the measurements.

### Software rendering

Measurements use the 1.0 x86-64 release profile at 1920 × 1080 in Xvfb and a nested Wayland session on Kali GNU/Linux Rolling, Linux 6.16.8, eight available logical processors on an Intel Core i9-12900KF and 15.6 GiB RAM. Vulkan selected Mesa 25.2.6-1 llvmpipe with LLVM 19.1.7. This is a **software adapter**. The available virtual display did not provide hardware acceleration. Graphics memory is part of process and system memory here, so dedicated GPU memory is unavailable.

| Preview | Objects | Source triangles | 3D target | First UI / image | Mean FPS | Slowest FPS | Median / p95 frame | RSS |
| --- | ---: | ---: | --- | ---: | ---: | ---: | ---: | ---: |
| Automatic | 200 | 97,998 | 1920 × 1080 | 165 / 417 ms | 103.8 | 48.8 | 9.3 / 12.4 ms | 340 MiB |
| Automatic | 1,000 | 483,430 | 1920 × 1080 | 162 / 451 ms | 88.2 | 53.8 | 11.0 / 14.9 ms | 432 MiB |
| Full | 200 | 97,998 | 1920 × 1080 | 156 / 649 ms | 6.5 | 5.1 | 155.4 / 181.8 ms | 606 MiB |
| Full | 1,000 | 483,430 | 1920 × 1080 | 186 / 574 ms | 3.7 | 2.7 | 262.2 / 333.5 ms | 769 MiB |

The table above uses X11 and Vulkan with vertical sync requested. The automatic runs cover 300 frame intervals and the full runs cover 120 intervals along an 11.5 m walk after at least two seconds and 20 warm-up frames. First UI measures entry to the editor callback. First image measures elapsed time from process launch until a sample in the middle of the private display shows geometry. The times include OS and shader cache effects. RSS is sampled at the end of the run. In a large home, Faster preview draws Walk directly into the native editor surface with indexed geometry, distant meshes, vertex lighting, mipmapped finishes and contact shadows. The desktop `dense` check exercises the same renderer alongside the plan, resizes the window during a walk and switches cameras. Full keeps 4× MSAA and shadow maps. Counts describe the unsimplified model.

The [drag probe](../scripts/drag-probe.c) sends an XTest pointer motion and polls the selected wall's new position in window pixels. For each row below, 40 motions follow four warm-ups. On Wayland, the probe sees the nested compositor's X11 output. All eight p95 measurements were within the 50 ms target. The probe measures visible plan feedback. On software rendering in dense homes the mesh can catch up on a short pause or on release.

| Automatic preview | Objects | Mean / slowest FPS | Frame p95 | Drag median / p95 |
| --- | ---: | ---: | ---: | ---: |
| X11 Vulkan | 200 | 103.8 / 48.8 | 12.4 ms | 13.2 / 16.4 ms |
| X11 Vulkan | 1,000 | 88.2 / 53.8 | 14.9 ms | 15.6 / 18.6 ms |
| Wayland Vulkan | 200 | 114.4 / 53.2 | 11.8 ms | 33.3 / 34.6 ms |
| Wayland Vulkan | 1,000 | 95.2 / 49.8 | 14.2 ms | 33.2 / 35.7 ms |
| X11 OpenGL | 200 | 98.6 / 61.8 | 13.2 ms | 13.8 / 17.5 ms |
| X11 OpenGL | 1,000 | 82.5 / 52.1 | 15.4 ms | 17.1 / 21.7 ms |
| Wayland OpenGL | 200 | 60.0 / 49.9 | 17.5 ms | 33.3 / 34.7 ms |
| Wayland OpenGL | 1,000 | 60.0 / 45.1 | 17.5 ms | 33.3 / 34.4 ms |

Only X11 Vulkan requested vertical sync in this comparison. The four Vulkan trials met the walkthrough's 60 FPS mean and 30 FPS minimum. Wayland OpenGL delivered 59.997 FPS at 200 objects. It rounds to 60.0 but sits just below the strict 60 FPS threshold. No automatic trial recorded a frame longer than 33.3 ms. Full quality remains slow on software. Use automatic preview for large projects on CPU-only systems. Both object counts are exercised sizes, with simple repeated furniture. A small number of complex imported models can be more demanding.

A second series used the stripped release build immediately before the scale-bar recognition change. At 200 and 1,000 items respectively, the Vulkan means were 112.3 and 81.9 FPS on X11, then 115.5 and 95.3 FPS on nested Wayland. OpenGL averaged 98.3 and 79.9 FPS on X11, then 60.002 and 59.999 FPS on nested Wayland. All eight automatic runs drew at 1920 × 1080, the slowest frame rate was 47.3 FPS and the largest drag p95 was 35.4 ms. On X11 Vulkan, full quality averaged 6.3 and 3.9 FPS. The 200-item automatic trials cleared both frame-rate thresholds in this series. At 200 items the two Wayland OpenGL means differed by only 0.005 FPS across the strict 60 FPS threshold.

The JSON reports include the logical CPU count, requested vertical sync and host activity. The test samples the aggregate [Linux CPU counters](https://man7.org/linux/man-pages/man5/proc_stat.5.html) for half a second before starting the editor and again through process exit. The first figure helps identify competing workloads. The second includes the benchmark itself. Both exclude idle, I/O wait and stolen cycles. Missing or invalid counters produce a null value. All frame intervals still count toward the performance target.

To repeat the isolated measurements, install a C compiler and X11 and Xtst development headers for the latency probe. Avoid running builds or another test at the same time.

```sh
WGPU_BACKEND=vulkan python3 scripts/test-benchmarks.py --quality auto --frames 300 --gate --drag
OH3D_VSYNC=0 WGPU_BACKEND=vulkan python3 scripts/test-benchmarks.py --platform wayland --frames 300 --gate --drag
OH3D_VSYNC=0 WGPU_BACKEND=gl python3 scripts/test-benchmarks.py --platform x11 --frames 300 --drag
OH3D_VSYNC=0 WGPU_BACKEND=gl python3 scripts/test-benchmarks.py --platform wayland --frames 300 --drag
WGPU_BACKEND=vulkan python3 scripts/test-benchmarks.py --quality full --frames 120
WGPU_BACKEND=vulkan scripts/test-latency.sh
```

Use `--items 200` or `--items 1000` with `--quality auto` or `--quality full` to repeat one measurement.

### Physical GPU protocol

For a physical GPU trial, launch directly in a 1080p desktop session. Record the reported viewport, adapter, driver, rendering resolution and quality settings. Use a single logical screen with 100% scaling. Run on X11 and Wayland separately and keep the JSON output for each driver. `--hardware` uses the real desktop at full screen and rejects software and virtual devices. It does not capture the screen. `--gate` checks the native 1080p resolution, 60 FPS mean and 30 FPS minimum for the 200-item scene. Failures retain the report and driver log.

```sh
WGPU_BACKEND=vulkan python3 scripts/test-benchmarks.py "$app" --hardware --frames 300 --gate --out target/hardware
WGPU_BACKEND=gl python3 scripts/test-benchmarks.py "$app" --hardware --frames 300 --gate --out target/hardware-gl
```

For a complete graphics check, use [the hardware test](../scripts/test-hardware.py) in a native desktop login with `XDG_SESSION_TYPE` set. It runs the editor fullscreen without sending input or capturing the desktop. It measures the capacity of the renderer with `OH3D_VSYNC=0`. A display can still limit presentation. It also checks native window handles, driver logs and CPU/GPU agreement for a still, interior, panorama and movie. The script keeps a separate folder for each run. Run in each native session on each GPU. Use `--adapter` with an exact name from `render-devices` on a multi-GPU laptop and select the corresponding GL device through the system driver.

```sh
python3 scripts/test-hardware.py "$app" --out target/hardware
python3 scripts/test-hardware.py --against "$app" --verify target/hardware/*/hardware.json
```

Verification matches the SHA-256 digest of one release executable, both project sizes, both graphics backends and all six combinations of Intel, AMD and NVIDIA with X11 and Wayland. At least one session must use integrated graphics for the [laptop target](../document.md#prototype-checks). The audit compares source triangle counts across the runs, checks frame timing consistency and requires all five CPU and Vulkan comparison images. `--against` checks the reports against the executable on disk. Use the same extracted package on all machines. The 60/30 FPS target applies to the automatic Vulkan walk with 200 items. GL and the 1,000-item scene record performance separately. XWayland does not count as a native X11 session. An OpenGL adapter reported as Other or with device ID zero must have an open DRM device matching the selected vendor and device ID on a recognised driver. [Classifier tests](../scripts/test-graphics.py) check for missing runs, duplicates, fallback devices and mismatched builds. Run the separate drag probe on the isolated display. The physical test never takes control of the mouse.

The benchmark reads per-client memory counters from DRM fdinfo when a driver supplies them. A null result means no comparable counter was available. These values are separate from Rust allocations and RSS.
