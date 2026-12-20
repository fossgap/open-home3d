# Local assistant, scripting and MCP

All three interfaces use the same [validated edits](../crates/home/src/edit.rs). Coordinates and lengths are millimetres. Positive X is right and positive Y is down on the plan. Rotation is clockwise in degrees. Stable object IDs come from the project. Display units do not change this API.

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

In the editor choose **Assistant**, type a request or paste a JSON command array and choose **Preview changes**. Review both views, edit the JSON if necessary and choose **Refresh preview**. **Apply** creates one undo step. **Cancel** returns to the previous design. The CLI's `apply` command is a separate, explicit write to the specified output. It refuses to overwrite an existing destination unless you pass `--force`.

Simple requests work offline in English, French, German and Spanish. The interface language sets the examples. You may type a request in any of the four languages. The [local vocabulary](../assets/locales/commands.tsv) and translated catalogue names feed the same [intent classifier](../crates/home/src/assistant/language.rs), measurement checks and placement search. Useful requests include “Draw a room 4 x 3 m”, “Furnish the living room”, “Add a plant to the bedroom” and “Apply Scandinavian style”. Select an object in the editor before using “it”. Layout requests support up to five variants. For example, append `--variant 2` to a CLI suggestion. A layout can fail in a crowded room. Review door clearances and navigation before applying. This is a limited design vocabulary. It can misinterpret an ambiguous instruction. There is no remote model or upload option.

For example, try “Déplace le canapé de 0,1 m vers l’est et peins le canapé en bleu”, “Verschiebe die Küche an die Nordwand und füge eine Insel hinzu” or “Aplica el estilo industrial al dormitorio”. Common commands accept names without accents. Keep a request in one language, describe the edits you want made and avoid negations. A project retains its saved room and object names. Use an ID such as `#8` or select an object when names repeat.

**Preview changes** runs on a private copy of the active home. You can keep editing while the assistant searches or choose **Stop**. If the home, floor, selected object or request has changed by the time the result arrives, start a new preview.

You can combine requests. Try “Add two blue plants and a lamp to the bedroom. Rotate it 20 degrees, then paint it red.” Each plant needs a separate clear spot. Here “it” refers to the lamp. Choose a single piece before using “it” after a plural command. Use up to 24 matching pieces per instruction. A request such as “Add a blue sofa 170 × 82 × 88 cm to the bedroom” checks the new dimensions before proposing a position.

**Compare layouts** appears for single-room furniture proposals. You can look at the first result while the remaining options arrive. Click a thumbnail to see its plan and 3D view. Hover for an enlarged view and the room’s furniture total. **Current** shows the unchanged room and disables **Apply**. The editor omits duplicate or unavailable options. **Keep layouts when applying** saves the current room and each distinct option with the chosen design. This is on by default for multi-command arrangements with space to keep all six. With this option on, **Apply** waits until the search finishes. Turn it off to apply the selected option immediately. **Cancel** also stops the search. Reopen saved layouts with [Ctrl+L](editing.md#keep-room-layouts). If you edit commands, the new text becomes your custom option. Refresh it before applying.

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

## Local language model

Simple design requests, room layouts, styles and plugins work without a download. For free-form questions and requests, the 1.0 Linux packages include a CPU runner. The [Qwen2.5 1.5B Instruct Q4_K_M model](https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF/tree/91cad51170dc346986eccefdc2dd33a9da36ead9) is a separate 1.12 GB file distributed under [Apache 2.0](../packaging/linux/LICENSE-Qwen.txt).

1. Use the GGUF file from the optional offline pack, or [download the pinned file](https://huggingface.co/Qwen/Qwen2.5-1.5B-Instruct-GGUF/resolve/91cad51170dc346986eccefdc2dd33a9da36ead9/qwen2.5-1.5b-instruct-q4_k_m.gguf). For Flatpak, put it in Downloads or Documents.
2. Open **Assistant → Local language model → Install from GGUF…**. Choose the file. Allow 1.12 GB for a private copy. The editor checks the size and SHA-256 while copying. You can stop the installation. A cancelled or failed copy is discarded. An existing model is never replaced.
3. When **Interpret** and **Get advice** appear, you can move the original file. The editor uses `$XDG_DATA_HOME/open-home3d/assistant/model.gguf`, defaulting to `~/.local/share/open-home3d/assistant/model.gguf`. Flatpak uses its own data directory.

To check the current runner and model, run `open-home3d local-ai`. To install from a file, run `open-home3d local-ai /path/to/the/model.gguf`. The optional [setup script](../scripts/setup-assistant.py) can download the same pinned file with Python 3.11 and curl. Use `python3 scripts/setup-assistant.py --binary /path/to/open-home3d`, or add `--source /path/to/the/model.gguf` for offline setup. To prepare a transferable pack with its licence and checksums, use `--export /new/directory` in place of `--binary`.

A build from Cargo alone needs [llama-completion](https://github.com/ggml-org/llama.cpp/tree/v1.2.0) on PATH or in the per-user assistant directory. The packaged runner takes priority over both. To choose another trusted runner or local ChatML instruction model, set `OH3D_LLM` or `OH3D_MODEL` to absolute paths. A sandboxed installation needs access to both. The built-in installer accepts only the pinned data file.

In **Assistant**, type a request and choose **Interpret**. The built-in planner handles requests it understands directly, so explicit measurements, quantities and actions survive intact. For other phrasing a local process translates your request into English design instructions. When the request mixes both forms, the editor checks that the translated action list still matches the explicit steps. Only the request and a description of the command vocabulary are sent to the translator. The editor resolves references and quantities in the actual home. It rejects model-generated deletions, raw commands, invalid changes and conflicting placements. Review the exact objects and colours before applying. Language models can misunderstand requests. **Stop** cancels a running model. Any change to the request, level or revision invalidates its answer.

**Get advice** answers questions from a summary of the active floor. Try “What room is the lounge sofa in? What does it cost and how wide is it?” in Alder. The editor supplies net floor areas, approximate positions on the plan, dimensions, finishes and prices in euros. Room furniture counts and subtotals use the centre of each item. Openings are priced separately. Up to 24 rooms, 64 items and 16 openings can be included. The selection, named objects and explicit IDs such as `#23` take priority in large homes. Partial lists are marked. The summary excludes asset bytes, file paths and notes. Advice is generated text and cannot change the design. Verify its measurements in the plan. The runner receives a private temporary prompt file and runs with `--offline`. No model is downloaded when interpreting or answering.

For a follow-up, type “What about its depth?” in the same box and choose **Follow up**. The editor keeps up to two recent question and answer pairs in memory. Long messages are shortened to leave space for the actual measurements. **Clear answer** forgets the conversation. Changing the home, active floor or selected object also clears it. **Interpret** and **Preview changes** use the current request only. Advice never becomes part of a saved project or an edit command.

```sh
open-home3d interpret home.oh3d "Je voudrais rendre la chambre plus verte avec une plante"
open-home3d consult home.oh3d "How could I create a reading corner?"
python3 scripts/test-assistant.py target/release/open-home3d
```

## Command arrays

Supply 1–512 commands, executed in order on a draft of one level. Unrecognised fields, missing IDs, invalid numbers and protected layers are rejected. A failure discards the draft. Geometry validation is separate from advisory clearance warnings. In CLI commands, `--level 1` means the first floor in the saved list. **MCP uses the persistent level ID**, which need not equal that position.

| `op` | Other fields | Meaning |
| --- | --- | --- |
| `add_wall` | `a`, `b`, optional `thickness`, `openings` | Centreline endpoints and thickness (default 120 mm). Each opening has `kind`, `offset`, `width` and optional `height` and `sill` as for `open`. Doors also accept `swing` with optional boolean `flip`, `right` and `double` fields. The wall and all openings are added together |
| `add_room` | `a`, `b` | Opposite centreline corners, reusing shared wall runs |
| `add_measured_room` | `a`, `clear` | Starting centreline corner and signed inside width and depth, e.g. `[4000,3000]` |
| `add_floor` | `points`, `name` | A simple polygon of 3–4,096 points on this level |
| `cut_floor` | `id`, `points` | Cut a closed polygon inside a room by ID. The opening passes through that room’s floor and ceiling. |
| `open` | `wall`, `kind`, `offset`, `width`, optional `height`, `sill` | Wall ID, `door`, `window` or `passage`, centre distance from the start, clear width and height, sill above the floor |
| `place` | `kind`, `at`, optional `angle` | Catalogue key, bottom centre, rotation defaulting to zero |
| `fit` | `id`, `settings`, optional `flip` | Replace [opening settings](project-format.md#walls-openings-and-rooms). Set `original` to `true` to use an attached model. For example `{"op":"fit","id":9,"settings":{"style":"double","glazed":true,"rows":3,"open":80,"price":470},"flip":true}` |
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
| `note` | `at`, `text`, optional `end` | Place a label, or a dimension if a second point is provided |
| `delete` | `id` | Delete an editable object. Open a detected room by removing a boundary wall |

For example, the following array moves the partition in the **Adjoining rooms** fixture and adds a chair. The opening remains attached to the wall.

```json
[
  {"op":"move","id":8,"delta":[250,0]},
  {"op":"place","kind":"chair","at":[1400,1200],"angle":-20}
]
```

“Add a laptop on the standing desk” checks the actual desk angle and dimensions and searches its free surface. A tabletop proposal requires a supporting piece. The raw `place` command uses the highest work surface that contains the full footprint and falls back to the floor. Overhead fixtures use the ceiling at their centre.

For a measured unit, start with **File → Adjoining rooms** and try “Add a wardrobe 210 x 60 x 220 cm with three compartments, four shelves and 2 drawers in the bedroom”. The search uses the requested footprint. Shelf and drawer counts apply to each compartment. Preview the size and fittings before accepting the change. To vary the layout by compartment, select an existing wardrobe and load the [Fitted wardrobe plugin](../examples/plugins/fitted-cabinet.json).

### Parameterised plugins

[Reading corner](../examples/plugins/reading-corner.json) and [Move selected partition](../examples/plugins/partition.json) are self-contained examples. A template is a version 1 JSON object with `name`, optional `description`, optional `parameters` and `commands`. Each parameter declares a label, minimum `min`, maximum `max` and numeric `default`. A placeholder such as `$dx` substitutes a whole numeric value. `$selection` supplies the current ID. Templates perform substitution only. The file limit is 256 KiB with up to 32 parameters and 512 commands.

```sh
open-home3d plugin target/tutorial/guide.oh3d examples/plugins/partition.json --selected 8 dx=250 > target/tutorial/move.json
open-home3d apply target/tutorial/guide.oh3d target/tutorial/move.json target/tutorial/wider.oh3d
open-home3d plugin target/tutorial/guide.oh3d examples/plugins/reading-corner.json rotation=30
```

## Scripted plugins

Use **Assistant → Design plugins → Open design plugin** or `open-home3d plugin home.oh3d script.rhai`. The editor accepts a UTF-8 [Rhai](https://rhai.rs/book/) script or a version 2 JSON file. Version 2 uses the same parameter declarations as a template, with a `script` array of source lines in place of `commands`. The [bookcase row](../examples/plugins/shelf-row.json) centres a run along the north edge of the selected room. [Room area notes](../examples/plugins/room-areas.json) filters the current rooms by a configurable area.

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

Choose **Assistant → Live MCP → Start live session**. Use **Copy settings** to configure your local MCP client. The copied command runs `open-home3d mcp --live SOCKET` with a private Unix socket for this window. The desktop creates a random directory readable only by the user. Anyone running as the same user with access to the socket can read design data and submit proposals while sharing is on. Connect only trusted clients. A hosted client may pass the data to a service.

The connection shares each committed edit, including unsaved edits, new blank homes, undo and redo. **Assistant · Live** shows when sharing is enabled. Transient drag positions, pending proposals and asset bytes stay private. A client sees `live: true` in `get_project`. A stale proposal cannot be accepted until the designer returns to that exact revision. Decline it to make room for an updated one. Use **Disconnect** to end sharing and discard the in-memory proposal. Closing the window or switching to a different home also ends the session. A new session gets a new socket. There is no network listener. The original file-based inbox resumes after disconnect.

For example, replace the quoted socket path below with the one from the Assistant panel.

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
