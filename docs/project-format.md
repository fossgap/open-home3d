# Open Home 3D project format, version 2

An `.oh3d` file is a ZIP archive. The design is in UTF-8 `project.json`. Original imported models, pictures, drawing sources and processed textures are stored under `assets/<sha256>`. All references are local. A project does not depend on the importing machine’s catalogue, preferences or file paths. Keep the whole archive private when it includes photographs, location, a blueprint or pricing. For sharing a rendered floor, see [HTML export](../README.md#share-a-home).

To inspect an example without editing the ZIP by hand, run the following in a fresh directory.

```sh
open-home3d example two-rooms.oh3d --prototype
open-home3d check two-rooms.oh3d
unzip -p two-rooms.oh3d project.json
```

Use the [command interface](automation.md) to create another revision. It updates dependent geometry and validates the whole result. [Model types](../crates/home/src/model.rs), [geometry](../crates/home/src/geometry.rs) and [archive code](../crates/home/src/storage.rs) are the reference implementation.

## Coordinates and identities

- Plan positions are two-element arrays `[x,y]` in millimetres. X increases right and Y increases down. Values are finite double precision. The plan origin can be anywhere. Each coordinate is limited to ±1,000,000 mm. `imperial` changes display and input conversion.
- Plan angles are clockwise degrees. North points toward decreasing Y at zero compass rotation. The 3D coordinate corresponding to plan (x,y) at height h is `[x,h,y] / 1000` in metres, with Y up.
- Level, wall, opening, room, placed item, group and note IDs are positive integers unique across a project, less than `next_id`. Members of the same group share the group ID. Object IDs survive edits and saving. New copies get new IDs. Catalogue definitions use ID zero. A level's array index, persistent ID and displayed name are separate concepts.
- Colours are `[red,green,blue]` in 8-bit sRGB. A surface has `color`, `finish` and optionally `texture`. Built-in finishes are `matte`, `oak`, `tile`, `linen`, `metal`, `gloss`, `stone`, `walnut`, `bamboo`, `herringbone`, `parquet`, `brick`, `terrazzo`, `marble`, `slate`, `concrete`, `carpet`, `velvet`, `leather`, `cork`, `rattan`, `steel`, `brass`, `copper`, `plaster`, `mosaic`, `subway`, `shingle`, `wallpaper`. A texture reference is a content hash, and its pixels are multiplied by the colour. Optional `repeat` is the physical width and height in mm of one texture tile.

## Manifest

| Field | Meaning |
| --- | --- |
| `version`, `name`, `imperial`, `next_id` | Format number 2, project title, preferred units and next free ID |
| `levels` | Ordered list of 1–128 storeys |
| `assets` | Object mapping lowercase SHA-256 digests of the original bytes to `name`, `source`, `media`, `license` and `credit` |
| `custom` | Up to 5,000 reusable furniture definitions with unique library keys |
| `sun` | Latitude, longitude in degrees east, Gregorian year, one-based day of year, decimal hour UTC and north angle in degrees |
| `paint_cost`, `floor_cost` | Default prices per installed square metre in euros |
| `pricing` | Optional ceiling rate, labour per m², waste and tax percentages, `outside` flag and `materials` map of overrides. Defaults keep both wall faces and existing rates with no extra costs. |

A level has `id`, `name`, `elevation` in mm, `walls`, `rooms`, `items`, `notes`, optional `blueprint`, optional `shots` and four `layers`. The layer order is architecture, furniture, notes, blueprint. Each layer stores `hidden` and `locked` flags.

### Walls, openings and rooms

```json
{
  "id": 8, "a": [4120,0], "b": [4120,3120],
  "thickness": 120, "height": 2650, "end_height": 2650, "arc": 0,
  "surface": {"color": [233,230,220], "finish": "matte"},
  "openings": [
    {"id": 9, "kind": "door", "offset": 1560, "width": 900,
     "sill": 0, "height": 2100, "flip": false}
  ],
  "locked": false
}
```

Endpoints `a` and `b` are on the wall centreline. Optional `left` and `right` surfaces override the wall's base surface on one face, looking from `a` toward `b`. A wall running horizontally to the right has its left face on the upper side of the plan. `arc` is a signed circular sweep. The two faces are offset by half the thickness on each side. Height varies linearly over centreline distance. Heights range from 0 to 50,000 mm with at least one end 10 mm or taller. An opening belongs to exactly one wall. Its offset is the centre's distance along the wall from `a`. A `door`, `passage` or `window` removes the interval from `sill` to `sill + height`. The opening must fit the wall at both jambs and cannot overlap another opening in both horizontal and vertical extent. Distinct sill intervals allow a fanlight directly above a door. `flip` reverses the swing or changes the slide face.

An opening can have an independent `finish` surface and a `joinery` object. Defaults are omitted on old and unmodified openings. The `style` of a door is `hinged`, `double`, `sliding` or `folding`. `right` switches the hinge or slide end, `glazed` enables glass and `open` is a percentage from 0 to 100, default 100. Windows and glazed leaves support 1–8 `columns` and `rows`. Zero columns chooses the width-based default. The optional `price` is in euros. Converting to a different kind keeps the same ID and top elevation. A fitted model adds a neutral `source` item to its opening. Its `mount` records the wall thickness and distance as fractions of the original model depth. Its `sashes` use relative hinge coordinates and angular limits in radians. A recognised articulated model stores the original travel percentage in `rest`. With `joinery.original` enabled, changing `open` rotates each grouped leaf, handle and pane. In a saved catalogue `mount` marks a piece for automatic attachment when placed. The independent `finish` can override the source finish.

An attached imported frame may have `alignment`. Its `along` and `normal` offsets are in mm relative to the centre of its opening, and `yaw` is the angle in degrees relative to the wall. The normal follows the selected facing. With alignment present, the model keeps the source depth. Without it, the mount's thickness ratio and the host wall determine the depth.

A loose item with `mount` can cross several straight walls or floors. The visible recess is recomputed from its world position, depth interval and profile. Each wall loses only the parts of its solid surface intersecting the recess. The model, materials and price remain on the floor of origin. Moving, hiding or removing the item updates cuts on all storeys. The derived strips, cost deductions and visitor barriers are omitted from storage.

The optional `mount.profile` holds up to 256 normalised points measured from the top left. The converter reads [SVG paths](https://docs.rs/kurbo/latest/kurbo/struct.BezPath.html#method.from_svg) and [flattens their curves](https://docs.rs/kurbo/latest/kurbo/fn.flatten.html) with a 0.00055 tolerance in the unit square. An omitted or empty profile denotes a rectangle. The wall is divided at the horizontal coordinates of the profile vertices. Each strip has independent sill and lintel heights at both ends. See the [fitting tests](../crates/home/tests/fittings.rs).

The [door checks](../crates/home/tests/openings.rs) cover paired and folding motion, panel intersection, clearance, glass, history and cost.

The room detector splits centrelines at crossings and junctions in a temporary graph. It joins points within 0.5 mm and approximates arcs with chords at most 6° apart. It walks the bounded faces, removes dangling excursions, offsets by each wall's half-thickness and intersects adjacent inside lines. Very long mitres use a midpoint fallback. Invalid or collapsed polygons are excluded. Unchanged boundary sets keep their identities. Split and merged faces reuse the best available match by shared walls and centre containment.

Rooms contain `id`, `name`, inside `points`, sorted wall IDs in `boundary`, floor `surface`, optional `ceiling` and `slope`, the ceiling rise from minimum to maximum X in mm. Empty boundary means a manually drawn floor. Floor area is the area inside the boundary less its inner contours, in square metres. Door thresholds are excluded. Separate custom polygons can overlap other floors and are counted separately.

The optional `voids` array holds up to 256 inner contours in plan coordinates. All loops must be simple and separate, with at most 4,096 total vertices per room. Inner loops are strictly inside the outer loop. Winding is immaterial. Inner loops affect the room area, drawings, floor and ceiling meshes, item placement, visitor clearance and material estimates. A `floor_hidden` flag removes the slab and excludes the room from floor area and flooring purchases while keeping the ceiling editable.

A room's optional `wall_finishes` maps boundary wall IDs to surface overrides. The centreline runs that enclose this room determine the painted extent and side. As the partition moves, the same intervals define the 3D surfaces, opening deductions and priced material areas. Changing a whole face replaces any matching room overrides.

A room can contain up to 32 named `layouts`. Each holds a `name`, `floor`, optional `ceiling`, a `walls` map of effective inside finishes keyed by wall ID, `items`, the room centre at capture (`anchor`) and a later clockwise `turn`. A saved item keeps its project ID and optional group ID. Multiple snapshots may refer to the same piece. Inactive IDs stay reserved below `next_id`. Copying a room or floor remaps active and saved IDs together. The asset cleaner retains files for inactive layouts. Only the active furnishings appear in tours, renderings and shopping lists.

A connected straight, quarter-turn or return stair generates the corresponding opening, landing guard, plan arrows and tread lines. These are derived when the project is opened. Room labels give the inside polygon area after manual cutouts. The shopping estimate deducts each linked stair opening from the upper flooring quantity once, including when a drawing layer is temporarily hidden. The deduction uses the actual outline. Each quarter-turn flight occupies one leg of an L with a square landing. Return flights share one full-width landing.

The optional `swatches` array holds named finishes. Each entry has a `name`, `category` and full `surface`, including the asset hash and optional physical repeat. Saved finishes keep their referenced assets even before being painted onto geometry.

An optional item `model_style` stores a column-major three-by-three transform applied before fitting the model into its dimensions. A negative determinant reverses triangle order. `repaint` suppresses the source colours and maps. Otherwise named `materials` can override individual diffuse colours and images. Original models remain shared. Copying, library export and cleanup follow the material asset references as well as the final texture.

Imported panes use the editor’s glass shading. It recognises Sweet Home 3D window-pane groups, named glass and MTL opacity (`d` or `Tr`), a translucent glTF base colour in BLEND mode, COLLADA transparent colours and 3DS transparency chunks. The editor uses a common glass transmission value. Source alpha textures, cutout masks and animated material effects need separate review. The [pane round trip](../crates/home/tests/mesh.rs) checks that the frame and glass stay together through edits and GLB, glTF and OBJ package exchange.

The model reader accepts `model/vnd.collada+xml`, `model/3ds`, `application/vnd.google-earth.kmz` and `model/vnd.openhome3d.scene+zip` for static scenes, in addition to OBJ and self-contained glTF. A scene ZIP normally has one model. For [KMZ](https://developers.google.com/kml/documentation/kmzarchives), the KML model link selects the local file. The [COLLADA](https://www.khronos.org/collada/) reader applies scene transforms, material bindings and up-axis conversion. The [3DS chunk IDs](https://github.com/assimp/assimp/blob/master/code/AssetLib/3DS/3DSHelper.h) identify static meshes, face assignments and colour maps. Skinning, animations, geolocation and external files are outside the furniture format.

A `model/vnd.openhome3d.obj+zip` asset contains one Wavefront OBJ and can include MTL libraries and diffuse maps. Relative dependencies resolve inside the archive. No external files or links are fetched. A packed display map travels as the item's texture, which is also carried by the furniture clipboard.

### Contents and views

- An item stores `id`, `kind`, `name`, `pos`, `width`, `depth`, `height`, `elevation`, `angle`, `surface`, `price`, `locked`, optional `group` and optional `model` hash. The pivot is the centre of its bottom face. Width is along local X, depth along local plan Y. Dimensions are 0.1–100,000 mm. `sections` is 1–20. Optional `preset` identifies a reusable item. A lamp may store `lamp.color` and `lamp.power`, a percentage from 0 to 300.
- A photo item's `photo_mask` stores a background sample, a tolerance of 0–765 and up to 256 outline vertices. Coordinates are fractions of the source image scaled to 0–10,000. The original picture remains embedded. Optional `corrections` hold up to 128 brush strokes with a total of up to 4,096 points. Each stroke has `keep`, `radius` in 25–2,000 ten-thousandths of the shorter image dimension, and `points` in the same coordinates as the outline. Apply the strokes in order.
- A single, unsculpted photo lives at `surface.texture`. With extra views or depth layers, `photo_views.front` points to the original front photo, `photo_mask` continues to describe it, and `surface.texture` contains the combined colour map. Optional `photo_views.side` and `photo_views.top` store `image` (source hash), `mask` and `reversed` for the depth axis. Each outline fits the measured dimensions of its face. The [surface builder](../crates/home/src/exchange/photo/hull.rs) intersects these projections on a grid of up to 96 cells per axis and joins exposed faces. For noisy images it reduces resolution to bound triangle counts. The mesh remains editable through its source masks. Optional `photo_views.smooth` replaces stepped faces with a surface net, fits the measured bounds and shares normals across texture seams. The default keeps sharp edges. Both modes limit the piece to 32,768 triangles before scene detail reduction.
- `photo_views.depths` holds at most six [distance layers](../crates/home/src/model/depth.rs). Each `view` (`front`, `side`, `top`) permits one layer from that face and another with `opposite` set. A `source` of type `map` contains a greyscale asset `image` and an optional `invert` flag. A `stereo` source on a visible face stores the right photo in `image`, the horizontal disparities `near` and `far` in ten-thousandths of the frame width and `vertical` in ten-thousandths of its height. Zeros select automatic matching. [Stereo matching](../crates/home/src/exchange/photo/depth/stereo.rs) works in the original frame and checks texture inside the outline. It maps inverse disparity to the measured distance. Optional `strokes` use the same point and radius rules as corrections, with `inset` from 0 to 10,000 as a fraction of the full length along the viewing axis. The last brush mark at a pixel wins. The [reconstruction](../crates/home/src/exchange/photo/depth.rs) removes material from the corresponding face after intersecting the silhouettes.
- Notes have `id`, `pos`, `text` and optional `end`. A second point makes a dimension. A blueprint stores a display `asset`, optional `original` hash, upper-left `origin`, `width` in mm and `opacity` between zero and one. For a PDF, `pdf.page` is one-based and `pdf.pages` gives the sheet count. A corrected scan has a `correction` with the unmodified raster hash `source`, its earlier `width`, four normalised `corners` in clockwise order from top left, and the corrected `aspect` (width divided by height). Coordinates increase to the right and down. Changing a PDF sheet clears this correction. The full source PDF or SVG stays embedded at `original`.
- Optional `construction` settings describe editable built-ins. An object of type `stairs` has `layout` (`straight`, `quarter_right`, `quarter_left`, `return_right` or `return_left`), `risers` (0 for automatic, otherwise 3–64), `flight_width` in mm (0 for automatic), `open_risers` and `railing`. A quarter-turn flight occupies up to 75% of the shorter dimension. A return flight occupies half the width. The landing height follows the number of risers in the first run. Reflection precedes the item's plan rotation.
- A `cabinet` stores `board` thickness (3–120 mm), `plinth` height (0–500 mm), `pull` (`bar`, `knob`, `recess` or `none`), `show_doors` and 1–20 `bays`, ordered from left to right. Each bay has an integer `weight` (1–20), `shelves` (0–16), `drawers` (0–20), a boolean `rail` and a `front` (`open`, `single`, `double`, `slatted` or `framed`). The weights divide the clear width after deducting both sides and internal partitions. The mesh limits the effective board thickness to fit the envelope on resize. Hiding doors leaves all compartment settings intact.
- Roof construction uses `type` set to `roof`, `shape` set to `gable`, `hip`, `shed`, `gambrel`, `mansard` or `flat`, and `eave`, `thickness`, `ridge` and `break_height`. Width and depth include the eaves. The ridge position and slope break are fractions in 0.1–0.9. Balcony construction uses `type` set to `balcony`, `slab`, `spacing`, `sides` (left, front, right, back) and `railing`. Railing choices are `spindles`, `horizontal`, `panels` and `none`.
- Up to 256 saved `shots` per level contain `cutaway` and a `pose`. Camera `eye` and `target` are three-element vectors in metres, relative to the owning floor. Their Y coordinates include any rise from standing on stairs. The vertical field of view `fov` is in radians. Runtime meshes, camera motion, selection and undo stacks are regenerated or session-local.

## Material pricing

The key for a material combines surface use (floor, wall or ceiling), finish, sRGB colour, physical repeat and texture identifier. A change to one of these selects a different rate. The saved overrides do not hold asset bytes. See [the calculation and grid counter](../crates/home/src/estimate.rs) and [the cost guide](editing.md#estimate-materials-and-furniture).

Each override stores a `unit` (`square_metre`, `tile`, `pack`, `litre` or `tin`), `price` per purchase unit, `labour` per net m², `waste` percentage, `tile` dimensions in mm, `per_pack`, `count_cuts`, `coverage` in m² per litre, `coats` and `litres_per_tin`. The project keeps rates and derives quantities from its geometry on demand.

## Reading, saving and recovery

Version 2 writes compact UTF-8 JSON. Export to `.json` to get an indented copy. The editor checks the manifest size and total expanded size before accepting an edit. Undo or reduce the import if a design would exceed the limits.

The native loader limits the archive to 257 MiB on disk, 4,097 members, 16 MiB of manifest data, 48 MiB per asset and 256 MiB of expanded manifest plus referenced assets. It reads named members without extracting disk paths and verifies the hashes, references, IDs and geometry. Per-level ceilings include 4,096 walls, 4,096 rooms, 20,000 items and 20,000 annotations. A single room has at most 4,096 vertices. These are validation limits. See [measurements](testing.md) for tested scene sizes.

Formats 0 and 1 upgrade in memory. Version 0 defaults missing unit and daylight settings. Version 1 defaults additions such as named layouts and page corrections. Opening an older project or saving it unchanged leaves the file intact. The first save of a changed design keeps the exact previous archive in the history folder. A new copy uses version 2. Open Home 3D 0.1.0 refuses to open it, protecting features that an old editor would otherwise lose on save. Request a fresh review for any agent proposal prepared against a previous format. Select **Save as** or run `convert` with a different destination to retain the original path. Sweet Home 3D import is a [separate XML or legacy conversion](reference.md).

Saving writes a temporary archive beside the destination, flushes it, syncs it, reopens it and compares the project. Publication uses a same-filesystem rename and directory sync. On an existing document, a verified copy of the old archive is kept in `<project>.oh3d.history/<revision>.oh3d`. The revision is SHA-256 of compact JSON reserialized by the model, including asset hashes. It is not the digest of the ZIP bytes. Treat it as opaque outside this implementation. A damaged history entry or a changed on-disk revision stops replacement. The editor reads the locked file handle and checks the destination's identity, size and timestamps again immediately before publication. Read-only projects require **Save as** for changes. Advisory locks coordinate participating editors. Another program ignoring locks can still race the final rename.

New projects and exports are published only after the write succeeds. Unless replacement was confirmed, an existing file at the destination prevents publication, even if another program created it while the editor was working. The CLI uses the same rule unless you specify `--force`.

The editor checks for unsaved changes every two seconds. A background worker writes a full checkpoint after two seconds without edits, or about every 30 seconds during continuous editing. It finishes a pending write before discarding a checkpoint. A saved project uses `<project>.oh3d.autosave`. An untitled one uses `$XDG_STATE_HOME/open-home3d/recovery.oh3d`, with the usual fallback under `~/.local/state`. When the source folder is read-only, full or disconnected, the editor can instead write a named home's checkpoint under `$XDG_STATE_HOME/open-home3d/recovery/` using a hash of the canonical autosave path as its filename. After reconnecting a volume, reopen the same project path to find that checkpoint. Simultaneous editors reserve numbered alternatives with local [file locks](https://doc.rust-lang.org/std/fs/struct.File.html#method.try_lock). Reopen the project to recover or explicitly discard a checkpoint. Saving the recovered document creates a history entry for the previous version. Use **Save as** to keep divergent edits as separate files. The `.proposal` sidecar holds a pending, unapplied agent edit. Neither sidecars nor undo history are necessary to reopen a saved project.
