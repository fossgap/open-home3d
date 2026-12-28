# Editing a home

Open Home 3D starts with **Alder apartment**. The library, plan and 3D view share the same editable project. Drag the divider to change the view sizes. **Plan**, **Split** and **3D** change the layout. Click the button at the left of the second toolbar to hide or reopen the sidebar.

Press **F1** for the guide. Try typing `door`, `PDF` or `Ctrl+K`. Search covers tasks and keyboard shortcuts in your selected language and in English. You can omit accents and change the order of the words. Use **Page Up** and **Page Down** to scroll, **Ctrl+F** to return to the search field and **Esc** or **F1** to close help. Your selection stays in place.

To move an existing project from Sweet Home 3D, open the `.sh3d` archive and check **File → Import report**. Save the editable copy as an `.oh3d` project. See the [migration guide](reference.md#review-the-converted-home) for compatibility details.

In a file dialog, browse folders or enter a file name or full path. The file list narrows to matching folders and supported files as you type. You can type part of a name, omit accents or enter words in any order. Double-click a match to open it. **Clear filter** restores the list. Use **Ctrl+A** in the name field to replace the suggested name. You can enter a folder path and press Enter to browse it. To save in a different folder, choose an existing one. The editor asks before replacing an existing file.

When a project folder is read-only or out of space, the editor tries to keep a [local recovery copy](project-format.md) instead. Use **Ctrl+Shift+S** and type a writable destination. File dialogs focus the name field so you can type the full path and press Enter.

## Open a template or recent project

**File → Open templates** starts an editable copy of any of the four examples. **File → Open recent** lists the ten homes you most recently opened or saved. Hover over an entry for its full path. Unsaved changes get the usual Save, Discard or Cancel prompt. **Clear recent projects** clears the list and keeps every file.

## Save a picture of the plan

Switch on **Rulers** next to **Grid** in the status bar. The top and left edges show the coordinates of the plan in metres or feet, switching to inches at high zoom in imperial mode. Blue marks follow the pointer. The rulers move with the plan and work independently of the grid and snapping. Their visibility is remembered on this device.

Choose **File → Floor plan picture** or **Export → Drawings → Floor plan picture** to capture the plan canvas as a PNG at its current pixel size. The picture includes the current zoom, pan, grid, rulers, blueprint, labels, dimensions, selection handles and visitor if visible. The toolbar, sidebar and 3D view stay outside the image. From 3D alone, the command opens Plan first. Press **Esc** to clear a selection before capturing or choose **Orbit** to hide the visitor. For a scaled sheet with paper margins, use **Print preview**.

## Find project and level settings

Open **Project** to rename the home or change floors. The list runs from the highest level down to the lowest. A check marks the active floor. Select a row to work on that floor, or click the pencil to open its name, elevation, slab, ceiling and plan preview. Use the back arrow or **Esc** to return to the overview.

Under **Layers**, click a layer name or its eye to change visibility on this floor. Use the padlock to prevent edits. Under **Floor plan**, choose whether the plan shows room names and inside dimensions, or open the [blueprint tools](#trace-a-blueprint). **Project tools** opens the budget, daylight, history and embedded file credits.

## Select, hide and show objects

**Edit → Select all** or **Ctrl+A** selects the visible objects on the active floor, including doors, windows and notes. Locks still protect edits. In a text or number field, Ctrl+A selects the text instead. Hold Shift while clicking objects to adjust the selection.

With **Select** active, hold **Ctrl** and drag with the left mouse button anywhere on the plan. Drag right to enclose objects in a solid blue box. Drag left to include objects that touch the dashed green box. A box inside a room selects its contents. The count updates as you drag. Release to select or press **Esc** to cancel. Plain dragging in empty space still pans.

In **Edit → Preferences → Rectangle selection**, choose the key to hold while dragging. The choice applies when you start the drag. To constrain a move or bypass snapping with a key that you’ve assigned to rectangle selection, start moving first, then hold the key.

| Select with a rectangle | Add to the selection | Remove from the selection |
| --- | --- | --- |
| Ctrl+drag (default) | Ctrl+Shift+drag | Ctrl+Alt+drag |
| Shift+drag | Shift+Ctrl+drag | Shift+Alt+drag |
| Alt+drag | Alt+Shift+drag | Alt+Ctrl+drag |
| Rectangle selection button beside plan zoom, then drag | Shift+drag | Ctrl+drag |

Press **F7** or open **Inspect**. The object type and number, or the number of selected objects, stay visible as you scroll. **Actions** offers commands that apply to the selection, including copy, duplicate, rotate, save to the custom library and delete. Select a fitted opening to save its fitting to the library.

A mixed value or split colour swatch means the selected objects differ. Changing a field applies only that property across the selection. For example, colour preserves each piece’s material and maps. Choosing a material preset replaces textures and surface settings. **Centre X** and **Centre Y** move furniture together. **Align X** and **Align Y** line the pieces up with the first selected piece. **Angle** sets each piece’s orientation, while **Rotate 90°** rotates the arrangement.

**Lock position and finish** protects all selected pieces. A dash in the checkbox means only some are locked. Click to lock the entire set or use **Unlock all** before editing. Layer locks still apply. The inspector shows controls common to the selection. Select one piece to edit its individual construction or photo. Each batch change can be undone in one step.

With multiple walls selected, choose **Both sides**, **Left side** or **Right side** before applying a finish. Left and right follow each wall from start to end. Select rooms with ceilings to switch the material controls between **Floor** and **Ceiling**. For several doors or windows, the inspector shows shared options such as door type, **Open by**, glazing and pane counts. An automatic pane count follows each window’s own width. Converting a set of openings keeps each lintel at its original height.

Click the eye beside the object title in **Inspect**, use **Edit → Hide selection**, or press **H**. Groups hide together. Hiding a wall hides its openings. Imported Sweet Home 3D furniture, groups and fitted openings keep their visibility settings. A hidden object stays in the project and its cost estimate. It is omitted from the plan, 3D view, visits and visual exports.

Use **Edit → Show hidden** or **Project → Hidden objects** to bring back one object. **Shift+H** restores all hidden objects on this floor. **Ctrl+F** also finds hidden objects and offers **Show and inspect**. Layer switches in **Project** remain independent. Hiding and showing objects can both be undone.

## Preview and restore earlier work

Choose **File → Project history** or press **Ctrl+H**. **This session** lists the edits leading to the current revision, newest first. **Earlier saves** shows archive times in UTC for previous file versions. An archive is created when a different version replaces the saved home.

Select an entry to preview the whole project. Change floors in the sidebar and drag the plan or model to examine it. **Current** goes back to your present design. **Cancel** or Esc closes the preview without a change. **Restore** brings the selected project into the editor as one undoable edit. Save as usual to update the file. **Save as** keeps both versions separately.

## Draw two rooms with a shared door

1. Choose **File → New blank home**. Choose **Room**. In **Inspect**, set Width to 4000 mm and Depth to 3000 mm. Leave the starting corner at (0, 0), with Right and Down selected. Click **Add room**. The clear floor area is 12 m².
2. With the new room selected, choose **Add adjoining room** or choose **Room** again. The new corner is on the existing wall at (4120, 0). Set width and depth to 3000 mm. The outline shows the proposed room. **Add room** creates three additional walls and reuses the partition. The new room has 9 m² of clear floor.
3. Choose **Door**, hover over the middle of the shared wall and click when **Centred** appears. In **Inspect**, verify a width of 900 mm and an offset of 1560 mm. The arc on the plan and the opening in 3D refer to the same door.
4. Save the project. Click the solid part of the shared wall above the door. Drag it to the right by five 50 mm grid steps. For a keyboard alternative, use Shift+Right twice and Right five times. Each arrow press is its own edit. The adjoining walls stretch, the doorway moves with the partition and the areas become 12.75 m² and 8.25 m².
5. Undo and redo the drag, save, then reopen. Choose **Walk** to move through the door. **File → Print preview** shows the plan on paper. Choose 1:50 and export PDF. With scaling set to actual size in the PDF reader, the 3 m inside depth measures 60 mm.

**File → Open templates → Adjoining rooms** opens the same starting geometry with named rooms. The command-line fixture uses wall ID 8 and opening ID 9. Drawing the rooms by hand allocates IDs in creation order.

## Draw freely or trace a plan

- **Wall** draws connected segments. Click to set successive endpoints and press Esc to finish. Select a wall to edit its centreline length, thickness, arc or end heights. Expand **Endpoints** for exact start and end coordinates. Moving a connected endpoint also moves the neighbouring ends.
- Set a wall’s **Start height** or **End height** to zero for a triangular gable or the side of a ramp. The other end must be at least 10 mm tall.
- **Inspect → Wall finish** can change both faces or just one. Left and Right are relative to the direction from the wall's start to its end. The plan marks the two sides. Choose the room by name in the same list to finish just the stretch inside that room. The paint line follows the partition as you move it. **Use wall finish** restores the face underneath. Replacing the whole face also clears individual room finishes on that side. Use **Texture…** for a picture and set the real width and height of a single repeating tile. **Use base finish** removes the override for one face.
- **Room** also works by clicking opposite corners or dragging a rectangle. These gestures define wall centrelines. The numeric Add room fields specify the finished **inside** size. The four direction buttons refer to the plan on screen.
- **Floor** draws a custom floor without walls. Click the first point again or press Enter to close a simple polygon. Click within a room to change its name, flooring, ceiling colour and rise.
- **Door** and **Window** cut an existing wall. The preview snaps to the midpoint within eight screen pixels, capped at 100 mm. Adjust the opening in Inspect. If a change would put it beyond the end of the wall or overlap a second opening, the editor keeps the last valid design.
- **Measure** adds a dimension between two points. **Text** adds an editable note. The scale, north arrow and automatic dimensions use the current plan.
- To work from a drawing, use the [blueprint tools](#trace-a-blueprint).

The model stores millimetres. Use **Metric** in the status bar to switch to feet and inches. Numeric distance fields then accept inches. The grid interval is still displayed in millimetres. Click a number to type or drag to adjust it. The default grid is 50 mm. Endpoint and wall snaps use nine screen pixels capped at 170 mm. Shift constrains drawing angles to 45° increments. Alt bypasses snapping while drawing. When dragging an object, Shift constrains the motion to one axis and Alt uses 1 mm increments.

### Add a label

Press **T** or choose **Text**. Type the label in **Inspect**, set its appearance, then click the plan. To choose a position first, click with an empty field and type over the selected placeholder. Press **Enter** for a new line. Double-click an existing label to replace the text, or select it and press **F7**. Drag anywhere on a label to move it.

Open **Font** and type any part of an installed family name. Click a match, or use the arrow keys and **Enter**. **Esc** closes the list. Lato, Liberation Sans, Liberation Serif and Liberation Mono are included on every computer. The remaining choices come from your [system fonts](linux.md#fonts).

Choose a size from 5 to 144 pt and apply bold, italic or underline. Alignment sets which edge or centre stays at the X and Y coordinates. **Angle** rotates around that point. Turn off **Background** for transparent lettering, or click either colour to change it. **Reset** restores the formatting and keeps the words and position. The next label uses the most recently edited style. For exact placement, press **Ctrl+K**, then **Alt+6**. Enter the label and its X and Y coordinates, adjust the same formatting controls and click **Insert**.

Select several labels to format them together. A mixed field or a short blue line on a style button indicates different values. Changing one attribute leaves all the others, the text and the positions intact.

The point size stays constant while zooming and on printed sheets. Projects store the family name. If the family is missing, the inspector shows a notice and the app uses Lato while preserving your choice. PDF and PNG draw the local font outlines. SVG keeps editable text and names the font, so an external viewer can substitute a local font if the original is missing.

### Leave a courtyard or stairwell open

Choose **Floor**, click the corners inside an existing floor, then press **Shift+Enter**. You can also hold Shift while clicking the first corner. In a stacked plan the smallest enclosing room receives the cut. For exact coordinates select the room and use **Inspect → Cut floor…** or **Ctrl+K**, **Alt+9**. Enter the room ID and the X and Y coordinates in order around the opening. Add or remove corners as needed. The preview shows the area that remains. Press Enter to apply it.

The opening passes through the floor and its ceiling. It moves with the room. Keep it away from other openings, walls and linked stairways. A connected staircase cuts its own opening automatically. To close a manual opening, select the room and expand **Floor cutouts** in Inspect. Choose **Fill cutout** beside its area. **Show floor** controls the entire slab independently from the ceiling.

### Set floor thickness and cut a service shaft

In **Project**, click the pencil beside a level and find **Floor and ceiling**. **Slab thickness** measures down from the walking surface. Choose **Follow wall heights** for rooms of different heights. Clear it to set a common **Ceiling height**. The room's own slope still applies.

Place a **Custom block** or an imported model on the lowest level. In **Inspect**, set its height to reach the underside of the floor above and enable **Cut floors above**. A tall shaft can pass through several storeys. Moving, turning or resizing it also changes the opening. The ceiling is cut where it meets the shaft, even if it slopes. Clearing the option closes the openings and keeps any saved outline.

Sweet Home 3D staircases and lifts can supply their own outline. The plan, drawings and material quantities count only the floor left around a shaft. Overlapping cuts count once.

If an imported model has a sequence of broad, regularly rising treads, **Inspect → Walk on treads** shows the count and the connected storey. A handrail above the last tread does not add to the climb. Follow the arrow on the plan. Clearing this option leaves the opening and the original model in place. If the piece is locked, unlock it to change the setting.

Check both ends of a flight before a tour. A closed door will still stop a visitor. Select it in **Inspect**, set how far it opens and try again. [Check stair access](automation.md) can test all connected flights in a saved file and give the coordinates of a blockage. For broad imported slopes and vaulted roofs, visitor clearance follows a sampled surface. Small details in an irregular imported mesh may still need manual adjustment.

**No matching landing** means the path could not connect to a storey at the measured height. Check the floor elevations, the size of the model and the space at each end. A ramp, a vertical ladder or a lift can have a cutout without a walkable path. Inspect the result after migration, especially where flights share a well or intersect a wall.

### Fit a door, window or passage

To add a fanlight over a 2,100 mm door, select the door and press **Ctrl+K**, then **Alt+5**. Keep the same wall ID, enter the door's centre distance and width, then set **Height** to 250 mm and **Sill** to 2,200 mm. Press Enter. The wall needs at least 2,450 mm of height at both ends of the window. Select either frame in 3D or use **Ctrl+F** to select it by ID.

Select the opening on the plan or in 3D. Set its **Centre** along the wall, width, sill and height in **Inspect**. For a door, choose hinged, double, sliding or folding panels. Select the hinge or slide direction, reverse the swing and set **Open by** from 0% to 100%. The solid line normally follows the 3D position. The arc ends at the drawn leaf tip on a partly open door. Closed doors show the full swing. Imported fittings retain the arc specified by the source drawing at every opening angle. Furniture clearance checks the travel of the leaf. Walk mode and exported tours use the physical position. Open the doors on your route before exporting.

To match a drawing that shows a door partly open, enable **Separate plan symbol** and set **Plan opening** to the illustrated position. You can now increase **Open by** for a walk through the room while keeping the original drawing and printed symbol. Clear the checkbox to make the drawing follow the door again.

In Orbit, select **Door** or **Window**, then click a visible wall on the current floor. Drag an already selected opening along its wall. Drag a selected wall to move it perpendicular to its length. Hold Alt to move the wall freely. Dragging elsewhere rotates the view. [Imported library doors and windows](reference.md#furniture-and-texture-libraries) also fit directly into either view. **Inspect → Actions → Save fitting to library** keeps the model for another wall.

Choose **Glazed panels** or select a window to set the number of panes across and up. **Auto** chooses one or two columns according to width. Pick a frame finish, apply a texture or use a saved finish. Doors and windows appear under **Costs & shopping list → Shopping list**. You can edit their price there or in **Inspect**. **Convert opening** changes the kind and preserves the lintel position. A passage has no leaf.

## Reuse a room or selection

Click the floor of a room and press **Ctrl+C**. Open a second home in the same editor with **Ctrl+O** and press **Ctrl+V**. On an empty level the selection keeps its original coordinates. In a furnished home the editor leaves room alongside the existing plan. **Ctrl+D** makes a duplicate in the current drawing and leaves the clipboard intact.

- A room carries its wall segments, doors, windows, surface finishes, visible furniture centred inside it and notes with both ends inside. Groups stay together. Hide furniture or notes under **Project** to leave that layer behind. Use **Shift+click** to add individual objects or neighbouring rooms.
- To copy just one door or window, select it, copy, select a destination wall and paste. The editor checks the nearest clear space and the height at both edges. A locked wall or a gap too small for the opening leaves the home unchanged. With no wall selected, it looks for the nearest suitable wall.
- Drag the copy, use arrows to place it precisely or press **R** to rotate it 15 degrees clockwise. Hold **Shift** to turn the other way. One **Ctrl+Z** reverses each change. **Ctrl+X** cuts the objects you selected. To cut a detected room, select all of its boundary walls too. Removing a shared wall affects the neighbouring room.

New objects get fresh IDs and independent locks. A copy carries original models, embedded source photos, textures and their credits. Other assets, background plans and camera shots stay in the source home. The clipboard lasts for the current editor session.

## Technical overlay

Use **Technical overlay** beside the plan zoom controls on a level with service marks. On a narrow panel, open **Project → Floor plan → Technical overlay**. Switch it off for a clean architectural plan or on for symbols, mounting heights, dashed connections and references. The 3D fittings remain in place. Select a route in the plan to see its length, system, colour, endpoints and bends in **Inspect**. A solid **Unclassified line** records a visible mark whose purpose is unclear. A pinned endpoint follows its fitting when it moves. **Detach** keeps the current point and lets you edit its position independently.

Select a floor and enable **Outdoor area** in **Inspect** for balconies or terraces. This separates their area from the interior total while keeping the flooring in material quantities. Clear **Show floor** for an enclosed service shaft that has no usable floor. Select a window to choose a fixed, casement or tilt-and-turn sash and an optional **Fixed lower pane**. Shutters can be manual, motorized or remote controlled.

A built-in cupboard’s **Fitted front** can hold a hinged, sliding or folding door without dividing the room into separate areas. Select its opening to adjust the hinges or opening percentage.

A printed plan can include the technical overlay and its legend. Leave a side margin of at least 49 mm for the legend. For a general reference such as a ceiling height, place the code at least 10 mm on paper beyond the left or right edge of the drawing. When the full reference fits in the printed legend, it appears there once. The code remains editable on the canvas. If entries run out of space, choose a larger paper size or a smaller drawing scale. To export both versions from one project, use the same paper size and scale for each.

```sh
open-home3d export apartment.oh3d plan.pdf --paper a3 --fit --no-services
open-home3d export apartment.oh3d services.pdf --paper a3 --fit --services
```

## Trace a blueprint

1. Choose **Project → Import blueprint** or **File → Blueprint from image, SVG or PDF**. The [Linux packages](linux.md#include-the-offline-plan-reader) include a reader for PDF and self-contained vector SVG files. Enter the **PDF page** number if the drawing is part of a set. An out-of-range page number leaves the current drawing in place and shows the available range. Change it later with **Project → Edit blueprint → Load page**. Each floor has its own tracing layer. The width in the file chooser refers to the whole page, including its margins.
2. The blueprint settings open after import. Click **Calibrate from two points**, click the ends of a known span and enter its real length. Choose **Set scale**. Set opacity to make the drawing easy to see. Adjust **Threshold** for faint lines and **Min. wall** to exclude short marks.
3. Expand **Scan settings**. **Line colour** detects dark or light lines automatically. If lettering, a border or a shadow confuses it, choose **Dark lines** or **Light lines** to match the walls in the original. The editor displays light lines as dark strokes for tracing, including white strokes on a transparent CAD drawing. It finds angled walls and removes isolated speckles by default. Clear **Find angled walls** for a strictly horizontal and vertical drawing. Use **Correct paper shadows** if lighting varies across a photographed page. These options leave the saved image, origin and scale intact.
4. **Estimate wall thickness** uses the width of filled strokes and can combine a pair of thin outlines. Turn it off to use 120 mm walls. For a clean plan with breaks between aligned walls, enable **Find doors and windows**. **Recognise symbols locally** reads rails, swing arcs, hinge positions and paired leaves. An empty gap can suggest a door or wider passage. Check it against the original.
5. Choose **Preview traced walls**. Hover over each row to highlight its wall. The local model leaves likely furniture outlines, dimension lines and graduated scale bars unchecked. If the first pass finds aligned gaps, choose **Find doors and windows** from the review to scan again before making corrections. After a manual edit, this shortcut is disabled. Choose **Cancel** to discard the preview and start over. Click to restore a candidate or exclude a wall. Hover over the wall or opening width to see its match score. The score describes the scanned mark and can be wrong. Drag the plan to pan and scroll to zoom. Drag the 3D view to check the cutouts. Click **…** alongside a wall for its endpoint coordinates, opening sizes and door swing controls. Shared corners move together. The centre is the distance from the wall’s start. **Edit as commands** also opens the proposed geometry in millimetres. **Refresh preview** validates changes to the commands.
6. **Apply** adds the approved walls and their openings as a single undo step. **Cancel** returns to the drawing. You can hide the tracing layer under **Project**.

Detection follows straight strokes on paper, dark prints and transparent layers. It handles a tilted page and mixed directions. Furniture, text and border lines can resemble walls. Check every opening and measured distance. Draw curves with the arc tool. For a photo taken at an angle, use **Correct perspective…** before tracing. Drag handles 1–4 around a rectangle of known size, starting at its top left and moving clockwise. The magnifier shows the exact point beneath the handle. Select a numbered corner to type its X and Y as percentages. Enter the real width and height of this rectangle and choose **Apply corrections**. The rectangle fills the corrected picture. Existing geometry and the upper-left origin stay in place. Correcting again uses the original picture. **Restore original page** also restores its original width. A new PDF sheet starts with the original scale, so check the scale on each floor.

The same tracer can write commands to standard output. Give the width of the **whole page in millimetres**. For a 10 m wide page, the following also validates and saves the traced project with its original blueprint.

```sh
open-home3d trace plan.png 10000 --openings --shadows --project plan.oh3d > walls.json
open-home3d check plan.oh3d
```

For a landscape A3 plan printed at 1:50, multiply the 420 mm page width by 50. For example, page 2 of the supplied Rowan drawing set contains a studio with four walls and six openings. The scale printed on a fitted page can differ from the requested scale. Use that page’s printed ratio.

```sh
open-home3d trace Rowan-drawings.pdf 21000 --page 2 --openings --project Studio.oh3d
```

Omit `--project` to inspect the JSON alone. Add `--review` to include match scores and unchecked candidates. If you omit `--openings`, gaps stay open. The CLI writes a hint about aligned gaps to standard error so the JSON on standard output stays usable. Use `--strokes-only` to turn off the trained recognizer. The tracer also accepts JPEG, WebP, PDF and self-contained SVG. Select a PDF sheet with `--page 2`. The default is page 1. Use `--ink light` for light strokes, `--ink dark` for dark strokes or `--ink auto` for detection. The threshold applies after light strokes are converted to dark. Set `--threshold 100` for darkness and `--min 700` for minimum wall length in millimetres. Use `--orthogonal`, `--keep-noise` and `--fixed-thickness` to restrict directions, preserve isolated pixels or assume 120 mm walls.

For a photograph, supply four X,Y pairs as fractions of the original image, in clockwise order. With `--corners`, the width and height describe the rectangle inside the four handles. Here the top edge runs from 25% to 75% of the image width and lies 10% down the page.

```sh
open-home3d trace photo.jpg 8000 --height 6000 \
  --corners 0.25,0.10,0.75,0.10,0.90,0.90,0.10,0.90 \
  --shadows --openings --project corrected.oh3d
```

## Keep room layouts

1. Select the room or an item in it. Press **Ctrl+L** or choose **Edit → Room layouts**. Choose a room on this floor from the list.
2. On **Current**, give your arrangement a name, choose **Add current layout**, then **Save changes**. Each room can hold up to 32 named layouts. Save the home as usual.
3. Try another arrangement. Reopen the panel and select a thumbnail to see a preview in the plan and 3D views, together with the furniture price difference. Turn off **Include room finishes** to preserve the current floor, ceiling and inside wall finishes. **Current** returns to the original view.
4. Choose **Apply layout** to keep the preview. To rename or remove a saved option without replacing your furniture, make the change, choose **Current**, then **Save changes**. **Cancel** discards everything staged in the panel. Undo restores the previous state in one step.

**Assistant → Layouts** can keep the starting room and up to five generated options. The choice is applied once. Only the active furniture counts toward the shopping list or appears in the shared tour.

Membership follows each piece’s centre. Stairs, roofs, balconies and structural columns stay fixed. Grouped furniture must be in one room, and a layout cannot reclaim an item moved into another room. Moving or rotating a whole room carries its saved layouts. A resized room uses the new centre and keeps actual furniture dimensions. Check clearance warnings before applying.

## Style a room from a preset or photo

Select a room or a piece inside it. Press **Ctrl+Shift+L** or choose **Edit → Style room**. You can also start with **Entire floor**. Switch between **Current** and **Preview** while looking around the room in 3D.

1. Choose Scandinavian, industrial, minimalist, Japandi, coastal, mid-century or Art Deco. Each preset pairs colours with materials for walls, flooring, ceilings, woodwork, upholstery, accents and metalwork.
2. To borrow colours, choose **Colours from photo** and open a PNG, JPEG or WebP. The editor samples up to seven colours locally, ignoring transparent pixels. It uses lighter tints on ceilings and walls. The photo stays outside the home and its exports. Changing the preset keeps these colours until **Reset**.
3. Clear any row you want to leave alone. Use a colour button or material list to adjust the preview. **Colours only** preserves existing finishes and pattern sizes. Locked or hidden objects, imported models and custom textures are protected.
4. Choose **Apply style** for one undoable edit. With a single room selected, **Keep both layouts** also saves the original and the styled room for comparison with **Ctrl+L**. To adjust commands before applying, leave that option off and choose **Review individual edits**.

Room scope uses the centre of each furnishing. The inner face of a continuous wall changes only where it bounds that room. The other room and exterior retain their finishes. A material that changes the estimate uses the rates in the project's cost panel.

## Furnish, light and visit

Browse the [catalogue gallery](images/catalogue.png) for examples. The library includes 220 items, from loose furniture to fixed equipment and service fittings. Filter **Library** by room or search for a word such as “pendant”, “pantry” or “bicycle”. Hover over a tile for the full name, width, depth, height and price. All geometry is generated locally. A resized piece uses its new measurements in the plan, 3D view and exports.

Drag furniture from **Library** onto the plan or into 3D. Alternatively click a library item, then click to place it. Select a piece to edit its dimensions, height above the floor, angle, finish, colour and price.

To insert several pieces at once, **Ctrl-click** to add or remove a tile and **Shift-click** to select a range. You can change the search or category between Ctrl-clicks. Drag any selected tile into either view, or move the pointer over the plan to preview the footprints and click to place them. **Insert** or **Enter** uses the centre of the view. Aim at a wall when placing doors and windows. **Clear** or **Esc** cancels the choice. The inserted objects stay selected and **Ctrl+Z** removes the whole set in one step.

With **Select** active, the move cursor shows where you can drag an object in the plan. In **Orbit**, select the object first, then drag it when the move cursor appears. A blocked cursor means the object, its layer or part of the selection cannot move.

Select one piece of furniture in the plan to see its handles.

- Drag a rectangular handle at the middle of an edge to change width or depth. The opposite edge stays fixed. The handles and resize cursors turn with the piece.
- Drag the round corner handle to change both dimensions around the centre.
- Drag the circle outside the outline to rotate. Hold **Shift** to turn in 45° steps.

Hold **Alt** while resizing for millimetre precision. **Escape** cancels a drag and **Ctrl+Z** undoes a completed one. Use **Inspect** for exact measurements and to check possible overlaps, blocked passages and door swings. A closed door reserves its full swing for furniture placement. Visitors encounter the panels where they actually stand. Slide or fold a door open before trying the route in Walk.

The plan, drawing exports and tours follow the curved edges of round and oval pieces and the open returns of corner desks, cabinets and sofas. The placement check compares occupied heights with sills, lintels and sloping wall tops. Imported meshes use their overall dimensions for clearance. Review intentional overlaps, such as a chair tucked under a table, in both views.

Drop a laptop, TV, book collection, table lamp, vase or small appliance fully onto a work surface to set the elevation. In 3D, aim at the top face. The highest suitable surface wins if a worktop sits on a cabinet. A piece placed away from a support sits on the floor. Pendants, track lights, fans, ceiling light points and smoke alarms hang from the ceiling height at the attachment point, including on a slope. A boxed soffit under the ceiling supplies the lower mounting face. Cutaway mode hides ceiling light points and smoke alarms with the ceiling. Switch off **Cutaway** or enter the room in **Walk** to inspect them.

Moving an individual piece from one support to another adjusts its height. An elevation you set manually takes precedence. Use a group to carry objects with a table. Placement leaves the dimensions and elevation of each piece editable.

Select a lamp and use **Light** in **Inspect** to set brightness from 0% (off) to 300% and choose a colour. The bulb or translucent shade glows separately from the housing. Choose **Export → Images and video → Preview** from Walk to check the light at eye level. Use the sun controls to compare daytime and night.

Imported light fixtures retain their individual bulb positions and colours. Changing **Light** affects the whole fitting. Setting it to 0% leaves the fixture in place. Imported lamps that use a named luminous material keep that surface separate from the surrounding housing.

GLB and glTF files include [point lights](https://github.com/KhronosGroup/glTF/tree/main/extensions/2.0/Khronos/KHR_lights_punctual) and [emissive materials](https://github.com/KhronosGroup/glTF/tree/main/extensions/2.0/Khronos/KHR_materials_emissive_strength). For exchange, a 100% lamp corresponds to an 800-lumen point source. Other viewers can vary in how they handle lights, shadows and exposure.

### Set the view through the windows

Choose **Walk** or **Follow** and open the sun button above the 3D view. **Daylight** sets the UTC time, date, location and north angle used by the sun. **View outside** changes the distant landscape. It stays centred on the visitor and adds no walls, floor area or obstacles.

- **Meadow** uses [Sergej Majboroda’s outdoor panorama](../assets/environments/NOTICE.md). **Hills** restores the procedural landscape used in older designs.
- **Import panorama…** accepts a full 360° × 180° equirectangular image, twice as wide as it is high. Use a JPEG, PNG or WebP between 64 and 8,192 pixels wide, or a Radiance HDR file up to 4,096 pixels wide. The original, up to 48 MiB, travels in the home. Use **My panorama** to switch back after trying a built-in view.
- **View angle °** turns the backdrop clockwise. **Exposure EV** changes its brightness and the indirect sky contribution. One stop doubles the light. The sun and compass keep their positions. A photographed shadow is part of the background and cannot move with the sun.

A shared HTML tour carries a 2,048 × 1,024 display copy and the credit shown under About. A still or video that uses a panorama includes the credit in its file metadata. Review private surroundings, names, credit and permission to share before sending an export.

To try a different background for one render, add `--sky hills`, `--sky meadow` or `--sky terrace.hdr`. Options `--sky-angle -90` and `--sky-ev -0.5` control orientation and exposure. Use an interior camera with `--walk` or `--shot` to see the result. These options leave the saved project unchanged.

### Model furniture from photographs

For a piece with separate named parts, such as a steel frame and wooden drawers, [build custom furniture in Assistant](automation.md#build-custom-furniture). That workflow sends the attachment to your chosen vision model. The outline and depth tools below work offline and keep the original photographs in the project.

1. Photograph the front straight on against a contrasting background. Keep the whole piece in frame. In **Library**, open the import menu, choose the photo option and give the real width. The height estimate uses the visible outline after removing the background.
2. In **Furniture from photos**, click the background or adjust **Tolerance**. The blue tint marks the part kept. **Trace outline** replaces this automatic selection with a polygon. **Brush → Erase** cuts out unwanted regions and **Keep** restores missing material. Use **Undo stroke** to take back a correction.
3. For a known distance, use **Measure**, click two points on one face, enter the distance in millimetres and click **Set scale**. Use **Width**, **Height** and **Depth** for exact measurements. With one photo, enter the depth yourself. The initial shape has uniform depth.
4. Choose **Add side photo…** for features such as individual legs, armrests or a sloping back. Use the right side with the front edge on the left. Choose **Add top photo…** for a shaped footprint with the front edge at the bottom. **Reverse depth** switches to the opposite orientation. Each view has its own background, outline and brush. **Depth from height** and **Depth from width** use the dimension shared with the front.
5. Drag the preview to inspect the shape. It starts with the volume common to all the silhouettes. To model recesses such as the shelves of an open cabinet, use **Shape depth**. Surfaces on the far side reuse colours from the matching visible face. Perspective distortion and hidden areas limit accuracy. Check the dimensions before choosing **Add to library and place**. Use **Inspect → Refine photo and scale…** to make further changes on a placed copy.

![Editing the top outline of a table using three views. The preview shows the slot being brushed out and the hole in the tabletop.](images/photo-modelling.png)

Original photographs travel in the project and any library containing the item. A single-photo texture can include the whole image. Multiple views use a combined map derived from the outlines. Review the textures and credits before sharing.

```sh
open-home3d photo front.jpg table.oh3d --width 1600 --side right.jpg --top above.jpg
open-home3d export table.oh3d table.glb
```

The CLI measures in millimetres. Use `--height` and `--depth` to supply known dimensions. Without `--depth` it uses the side view first and the top view second. Use `--reverse-side` or `--reverse-top` to invert that view’s depth axis. `--tolerance` sets the background difference threshold from 0 to 765. `--masks file.json` takes an object with optional `front`, `side` and `top` [corrections](project-format.md), one per photo provided. It writes one piece to the library and places a copy at the origin.

### Model recesses and curved surfaces

![Shape depth preview with a cabinet reconstructed from a pair of views. The central recess measures 0.60 m.](images/stereo-cabinet.png)

Choose the front, side or top photo, then open **Shape depth**. Set the physical size first. Use a straight view with minimal perspective. Blue shows the inset. Hover to read a local distance, drag the 3D preview to inspect it and turn off **Show depth** to see the source colours.

- **Depth brush** works with a single photo. Set a measured **Inset** and brush over the surface. Use zero to restore the near surface. **Opposite face** works from the back in the same picture coordinates. The two cuts can meet to make a through hole. **Undo stroke** reverses the latest correction on this face.
- **Depth map…** loads a greyscale image aligned to the whole colour photo, including its margins. White means nearest and black means furthest. Use **Invert map** if the image has the opposite convention. Transparent pixels leave the surface unchanged. Add maps on any of the six faces. When using **Opposite face**, align the image with the displayed photo.
- **Stereo photo…** adds a second, right-hand photograph. Move the camera sideways without turning, zooming, cropping or changing the light. Keep the two photos the same size, with textured near and distant surfaces visible in both. The automatic estimate uses the spread of matching details to fill the measured depth. Choose **Match points** and mark a near detail on each photo, then a far detail on each, to calibrate the two planes explicitly. Use the magnifier and press **Set depth**. Take a new pair if the object moved or the camera tilted.

Turn on **Smooth curves** for rounded items such as a cushion or vase. This reduces the steps between measurements by fitting a continuous surface. Leave it off for hard edges, legs and small carved details. The outer width, depth and height stay fixed. Use `--smooth` on the command line.

Brush edits take precedence over a distance map or stereo match. Changing a side or top photo clears the corrections tied to that view. With dark, glossy, blank or repeating surfaces the depth may be ambiguous. A second photograph cannot reveal surfaces hidden in both views. Inspect the result and correct those areas by hand. The project keeps the source photos, calibration and brush marks. Textured exports use the combined colour map.

```sh
open-home3d photo left.png cabinet.oh3d --width 1200 --height 900 --depth 600 --stereo right.png
open-home3d photo left.png measured.oh3d --width 1200 --height 900 --depth 600 \
    --stereo right.png --disparity 48,24,2
open-home3d photo front.jpg display.oh3d --width 1200 --depth 600 --depth-map front-depth.png
```

`--disparity` takes the horizontal pixel shifts of a near and a far point, followed by an optional vertical offset. Measure left-image X minus right-image X and right-image Y minus left-image Y on the full-resolution photos. The near shift must exceed the far shift. Omit the option for automatic matching. For depth images, `--back-map` shares the front image coordinates, `--side-map` and `--opposite-map` share `--side`, and `--top-map` and `--bottom-map` share `--top`. Use `--invert-maps` for black-near images.

### Import and export models

Choose **Library → Import → Import a 3D model…** or drop a model onto the editor. Open a self-contained GLB, glTF, OBJ, DAE or 3DS file. To include separate diffuse images or Wavefront material libraries, ZIP a single model with its dependencies and keep the relative paths intact. A KMZ can contain several placed models. The editor never looks up neighbouring files or downloads missing textures.

1. Choose the file and enter the creator and licence. The original file is embedded, including the full contents of a ZIP or KMZ. Use a dedicated archive.
2. In **Review model**, drag the preview to see the back and underside. The reader accounts for COLLADA units and up direction. Keep **Y** for a correctly oriented piece. Try **Z** or **X** if the piece is lying on its side.
3. Check width, depth and height. Leave **m** for glTF, COLLADA and these exports. For a unitless OBJ or 3DS, choose the source unit. For example, an OBJ measuring 120 by 33 by 84 in centimetres becomes 1,200 × 330 × 840 mm. **Enter dimensions instead** fits a known size independently along each axis.
4. Choose **Add to library and place**. Click the plan or 3D view to place a copy. Cancel during review to leave the library unchanged.

Open **Export → 3D model**. Choose a **Format** and check the level preview. Select **Include all levels** to export the entire building. For OBJ, COLLADA or 3DS, enable **Include textures in a ZIP file** to keep colour maps. Extract an entire ZIP before opening the model inside it.

| Format | CLI suffix | Contents |
| --- | --- | --- |
| glTF | `.glb` or `.gltf` | Embedded textures, surface detail, lights and materials |
| Wavefront | `.zip` | `scene.obj`, `scene.mtl` and colour maps |
| COLLADA | `.dae.zip` | `scene.dae`, material groups, smooth normals and colour maps |
| 3D Studio | `.3ds.zip` | `SCENE.3DS` with smoothing groups and short texture filenames |
| Standalone | `.obj`, `.dae` or `.3ds` | Geometry and colours without companion images |
| KMZ | `.kmz` | `doc.kml`, local COLLADA models and textures. Open the whole file in a map viewer. |

By default KMZ places the home at 0°, 0°. To share a real location, verify latitude, longitude and north in **Project → Daylight & shadows**. In the KMZ options, select **Include project coordinates and north direction** and check the displayed position. The option resets when you reopen Export. On the command line, pass `--location`. This places the drawing origin at the supplied position. Review **Project → Embedded files & credits** before sharing. Only use assets that you have the right to redistribute.

These commands create a measured library piece from a Z-up OBJ authored in centimetres and export the result with its colour maps.

```sh
open-home3d model stool.obj stool.oh3d --unit cm --up z
open-home3d export stool.oh3d stool.dae.zip
```

Use `--size 1200,330,840` in place of `--unit` to fit exact millimetres. A model import creates one catalogue piece. Keep the `.oh3d` design for individual edits to rooms, walls and furniture.

### Working with storeys

Choose **Project → Levels → Add** to create a blank floor, copy the active floor or import the first floor of a saved home. These appear 2.8 m above the highest floor. **Basement** adds a level 2.8 m below the lowest one. Use the pencil beside a level to set its elevation in the project units. To remove an entire floor and its contents, choose **Remove floor** below the plan preview and confirm the level name. You can undo removal.

A flight of stairs on the lower floor connects to the closest higher floor when both rooms contain its footprint and its top is within 100 mm of the landing. Use a width of at least 400 mm, depth of at least 500 mm and base elevation of at most 35 mm. Keep the landings clear. Overlapping flights on the same storey do not connect. Walk and Follow use the openings in the floors and ceilings.

A connected flight has an arrow pointing up on the lower plan and down on the upper plan. The printed sheets use **UP** and **DN**. Move or turn the stairs on the lower level to reposition the opening and landing guard. The editor warns about furniture placed across the flight or its landing. Automatic layouts reserve the stair opening and 720 mm of approach space at each end. These are editing aids. Room labels give the area inside the walls after manual cutouts and shafts. Flooring estimates also deduct the upper stair opening.

You can fit a low cupboard beneath open stairs. Rotate or resize it and check **Inspect** for any conflicts with the treads or their supports. Walk across the high end from below where the steps leave at least 1.85 m of headroom and 16 cm of space on either side of the visitor’s centre. Low beams, posts and closed risers block the path. Measurements for imported structures use a conservative grid. Leave room for errors and check the actual dimensions before building.

In **Orbit**, drag to orbit and scroll to zoom. **Cutaway** removes the ceiling and the exterior walls facing you. In **Walk** or **Follow**, drag to look around. Use WASD or ZQSD to move, Up and Down to move forward or back, Left and Right to turn, and Shift for a faster pace. Follow draws a walking figure and brings the camera forward near walls. The camera can switch to a close view in tight spaces. Use the sun control for daylight, location, date, time and compass orientation. Lamp intensity and colour are set per item.

### Position the visitor

In **Walk** or **Follow**, choose **Select** and drag the blue dot on the plan to move. You can cross a wall to reach another room. A red marker indicates a blocked destination, and the visitor stays at the last clear spot. Drag the white ring to turn, hold **Shift** to snap to 45° increments or press **Esc** to cancel a drag. These controls leave the project and its undo history unchanged.

Choose **Visitor** above the 3D view, or open **Edit → Preferences** and set **Visitor height**. You can enter a length such as `1.65 m` or `5' 6"`. The range is 0.50–2.50 m. The readout shows the corresponding eye height. The figure in Follow and the clearance checks for doors, overhead objects and stairs adjust with the height. **Reset** returns to a 1.74 m visitor with eyes at 1.60 m. Your preference applies across projects. Stored viewpoints retain their recorded heights.

### Fit a storage unit

1. Place a wardrobe, bookcase, dresser or cabinet. Set its outer width, depth and height in the inspector. Choose **Configure compartments…** to adjust the interior.
2. Set **Compartments** and open **Boards and handles** to set the board thickness, plinth and handle type. Clear **Show doors** to see inside.
3. Expand each bay to set its shelves, drawers, clothes rail and door style. **Width share** divides the space left after the boards. For example, shares of 2, 1 and 1 give half the space to the first bay. Each heading shows its clear width.
4. Use **Copy to all bays** for a repeated layout, then customise or reorder individual bays. Restore **Show doors** to check the closed unit. The same geometry appears in renders and exported models.

### Fit trim and wall panelling

Select a wall, scroll below **Wall finish** and expand **Baseboards**. Looking from the start to the end of the wall, enable either side and enter the height and thickness. Choose **Match wall**, or open **Trim finish** to give the profile its own material. **Copy left to right** applies the same profile to both sides. A full-height profile forms a panel around windows and doorways. **Restore standard trim** puts back the 84 × 13 mm pair.

### Choose a material

Select a room, wall or item. Under **Finish** in **Inspect**, choose **Floor** or **Ceiling** for a room. Under **Wall finish**, choose the side or adjoining room. Use the material menu to browse tinted samples. Colour and finish are independent. Changing a built-in finish replaces the old texture on that surface. **Pattern size** sets the width and height of a complete repeat. A subway tile repeat has four columns and eight courses. A standard square tile repeat is two tiles wide and two high. Set both repeat dimensions to 600 mm for 300 mm square tiles. **Saved finishes** and **Texture…** apply to the selected surface.

On the lounge sofa, **Material** changes the upholstery. Its walnut feet and two throw pillows keep their own finishes. Similar details include the metal fittings on cabinets, worktops, taps, books and ceramic pots. Each piece moves, appears in the estimate and takes part in Undo as one object. Seat pads and loose pillows have different profiles, with curved faces and sewn edges visible at close range.

Grazing light brings out the grain of oak, the weave of linen and the joints between tiles. These details travel with the material in a GLB or HTML walkthrough. They affect how light falls across the surface and leave the measured geometry unchanged. In a rendered still or movie, the plated face of a mirror reflects the room. Its frame and back keep their own finish.

In **Inspect → Surface settings**, increase **Roughness** to broaden reflections or decrease it to sharpen highlights. Increase **Metallic** for a metal surface. A setting on an entire imported piece overrides the responses of its individual parts. **Reset surface settings** restores the original response and pattern alignment.

To use your own material, open **Surface settings → Material maps**. Load one or more PNG, JPEG or WebP images. Pick the face or room first when painting a shared wall. For a ceiling, select **Ceiling** under **Finish**. For a baseboard, open **Trim finish**. All images use the same coordinates, so align the details in the source files. The pixel dimensions can differ.

| Map | What the image controls |
|---|---|
| Base colour | Paint or pattern in sRGB. Loading it resets the tint to white. You can tint it again. |
| Normal | Small ridges and dents in OpenGL tangent space (+Y). A flat area is RGB 128, 128, 255. |
| ORM | Red controls ambient occlusion, green roughness and blue metallic fraction. White in the red channel leaves ambient light unchanged. Roughness and Metallic multiply the green and blue channels. |
| Emissive | A luminous pattern in sRGB. Black pixels stay dark. Add a lamp to shine light on nearby furniture. |

**Remove** beside a map leaves the other layers in place. **Saved finishes** keeps all four images together for reuse. Choosing a built-in material clears custom maps. GLB, glTF and the offline HTML tour carry the layers. The OBJ bundle supplies diffuse textures.

For patterned surfaces set **Pattern angle** and **Offset X** or **Offset Y**. An offset of 50% shifts the image by half of one repeat. A 90° turn swaps which direction a rectangular tile runs. For a texture authored directly on a model, the mesh retains its own coordinates.

## Configure stairs, roofs and balconies

Choose **Structure** in the catalogue or open **File → Open templates → Three-storey house** for Rowan townhouse. Select an object in either view. Its settings are in **Inspect**. Ctrl+F also finds objects across floors.

- For stairs, choose a straight, left or right quarter turn, or U-turn. Set the number of risers or leave **Auto** on. **Fit height to next floor** aligns the base and total rise. A turn can widen a narrow straight stair, so check the footprint after changing the layout. Keep at least 400 mm of flight width and 250 mm of horizontal run on each leg for a walking link. Change the flight width on an L shape. A U shape splits the width equally. Choose open or closed risers and a railing. The upper opening and printed arrow follow the new route.
- **Spiral right** and **Spiral left** wind through 270°. Choose a matching width and depth for a circular stair. Increase one dimension for an oval. The width of the flight is measured on the shorter radius and leaves a central well. The open quadrant is the approach to both landings. Enter at the tail of the arrow, then turn as you walk. In Rowan, use Ctrl+F to find **Hall stairs** and switch **Stair layout** to try it. The straight parts of the arrow and its curve show the direction on each storey.
- For a roof, choose a gable, hip, shed, gambrel, mansard or flat roof with a parapet. Width and depth include the eaves. Enter height directly or use **Pitch** on simple pitched forms. **Ridge** shifts the high point along the depth. **Break** changes the transition between slopes on a gambrel or mansard. Set elevation to the wall top. Select the outer line of a roof on the plan or use Ctrl+F. The roof appears in 3D while selected, even in cutaway.
- For a balcony, set slab thickness, railing design, spacing and the individual edges. Leave the wall-facing edge open. Walk through a door onto the balcony and check the route to the rails. These features model the space for design and visualisation. They do not check structural loading or local building requirements.

## Walk between floors and share a tour

Open **File → Open templates → Two-storey house** for Willow house. Choose **Walk** and hold W to walk up the central flight. The plan follows you to the top floor. Release W and hold S to go back down. On this route the walls stay in place and the floor and ceiling have a matching stairwell. In **Orbit**, select one floor to work on its furniture and room layout.

Choose **Export → Walkthrough → Save walkthrough**. The default HTML file includes the active floor, visible surfaces, room names, saved viewpoints, lighting and credits. Select **Include all levels** in the walkthrough section to include every floor with visible geometry. This option is separate from the model export. The file contains a copy of the scene and can be inspected or forwarded by a recipient. Check the names, viewpoints, materials and credits before sharing it.

In Rowan, hold W from the front door until you reach the first flat landing. Release W and hold D to go up the right-hand flight. Return using A, then S. The second staircase on the opposite side of the studio leads up to the top floor. The same routes work in an all-levels HTML tour.

Open the HTML file directly in a browser. It follows the [browser’s preferred languages](https://developer.mozilla.org/en-US/docs/Web/API/Navigator/languages) for English, French, German and Spanish. Open **ⓘ** to change the language for this visit. The home’s name, floor names, selected viewpoint and credits remain intact. Press **Esc** to close the panel.

Use the floor selector to move between storeys, even without stairs. **Saved views** offers the current floor’s recorded viewpoints in order. Drag to look around a viewpoint, then choose **Walk** to start there if clear. In Walk, use WASD, ZQSD, the arrow keys or the on-screen controls to move. Click the small plan to jump to a clear spot. Drag to turn, or press **J** and **L** to turn left and right. **I** and **K** look up and down. **Esc** returns to Orbit. The plan marks stair flights in blue. Its label follows you into the next room. With the keyboard, focus a direction button and press Enter to move 25 cm. The room name is a [screen reader status](https://developer.mozilla.org/en-US/docs/Web/Accessibility/ARIA/Reference/Roles/status_role). The tour works without a server or internet connection. Without WebGL 2 the browser uses a WebAssembly renderer with Canvas. It still shows textures, lighting, glass and shadows. During movement it adjusts the pixel count to keep controls responsive. Pause to see the detailed view.

On slower devices the browser can draw fewer pixels while you turn or walk. It restores the full display when movement stops. The plan, camera position and exported model stay at their original scale.

### Optional headset viewing

**Enter VR** appears when the browser reports an available immersive headset and supports WebGL 2. Choose a starting location and direction in **Walk**, then select **Enter VR** and accept the browser’s session request. The left stick moves, the right stick turns in 30° increments and a trigger press advances 35 cm. Movement uses the same walls, stairways and scale as the desktop tour. Use the headset’s exit control or Esc to return to Walk. The viewer processes the pose locally without recording a tracking history.

The [WebXR API](https://developer.mozilla.org/en-US/docs/Web/API/XRSystem/requestSession) requires a secure context and a compatible browser and runtime. If the headset browser does not allow an immersive session for a local file, the regular tour is still available. Keep your headset’s physical boundary system active. The architectural model checks virtual movement only.

## Estimate materials and furniture

Open **Project → Costs & shopping list**. The overview covers every floor, including hidden and locked items. Catalogue prices are starting estimates. Select any amount in the breakdown to see the relevant items or rates. On narrow screens use the section selector above the content.

Set **Budget target** to see how much room you have left or how far you’re over. **Clear** turns the limit off. The total includes tax. **Spent** is the part already paid, including its share of tax. **Still to pay** is the difference between the estimate and spending. Use **Review prices** to find items still to buy with a zero unit price.

**Apply changes** records everything in the dialog as one undoable edit. Save the home to keep it on disk. **Cancel** or closing the dialog discards this session’s changes. Within an item, the back arrow or **Esc** returns to the list with your edits intact.

### Shopping list and extra expenses

Search by item, room, floor or supplier. Filter by category, purchase status, unpaid amounts or missing prices. Select a row to edit it. On a wide screen you can change the purchase status beside each furnishing or expense. The filtered sum is before tax. The footer always shows the whole project.

| Status | Effect on the budget |
| --- | --- |
| **To buy** | Includes the expected price in the total and the outstanding amount. |
| **Purchased** | Includes the actual price in the total and the amount spent. Enter what you paid. |
| **Already owned** | Keeps the item on the list and excludes its price from the budget. |

Furniture, doors and windows appear even when their price is zero. A plain passage appears if it has a price or a purchase record. Editing a piece’s price here also updates **Inspect**. Only the active furnishings in each room count.

For plumbing, installation, delivery or other work, choose **Expenses**. Type a name and choose **Add**. Set the quantity, unit price, purchase status and whether to apply project tax. For a service priced as a single job, leave the quantity at one. Use separate expenses for a deposit and a balance if you want to track them independently.

### Rates and measurements

**Rates** holds the default floor, wall and ceiling prices per square metre, labour per installed square metre, waste and optional tax. **Include outside faces** counts both sides of each wall. Clear it to limit wall work to faces alongside detected rooms. Select a finish by use, colour and net quantity to set a custom rate. It applies to all matching surfaces until you choose **Use defaults**.

In **Measurements**, expand a finish to see the net area or length by room and wall face. Floor and ceiling quantities deduct the corresponding stair openings. The textured side of a curved wall uses its own arc length. Openings reduce both faces. An enabled sloped ceiling uses its slanted area.

For tile, choose a price per square metre, tile or pack. Check the dimensions and pieces per pack. **Count cut tiles** counts every tile covering part of a surface. The grid starts at each surface’s minimum coordinates unless the pattern specifies an angle or offset. The calculation includes cuts around holes. Clear the option to pool offcuts by area. Waste is added before rounding to whole pieces and packs across matching surfaces. A very large grid falls back to the area estimate and displays a warning.

Baseboards are sold by the linear metre. Each height, thickness and finish has a separate rate, initially zero. Waste applies to purchased length and labour to fitted length. A doorway removes its width from a low baseboard. Full-height panels that continue above or below a window use the full run length. Wall paint still covers the wall behind the trim.

For paint, set square metres per litre, coat count and optionally tin volume. The estimate applies waste to the paint required and charges labour on the original area once.

In **Purchase tracking**, enter the quantities already owned and purchased in the selected unit. Set **Paid per unit** for purchases and tick **Labour paid** separately. If a room grows, the list recalculates how much more to buy. A surplus already purchased still counts as spent. Each combination of finish, order unit and pack or tin size has its own stock record. Switching back restores its quantities.

For example, 40 tiles at seven per pack require six packs. With one pack in stock and two purchased at €35 each, three packs remain. At €41.50 per pack the material cost is €194.50, with €70 spent and €124.50 still to pay before labour and tax.

### Currency and suppliers

Use **Overview → Currency** to choose a three-letter currency code. Specify how many units equal one euro. **Use currency** updates the display and CSV. **Save rate only** lets you convert a supplier’s offer without switching the project currency. Rates are entered manually. The project keeps prices in euros so switching currencies repeatedly preserves the original amounts.

Open a shopping list row to enter its supplier and product link. Use **Open link** to visit the product in your browser or **Copy link** to share its address. You can also give a separate **Price feed** address. **Check price** reads that address, or the product link if the feed is empty. **Supplier prices** lists the links for items still to buy. Choose **Check prices** to check them together. To repeat the check every five minutes, select the refresh option before starting. **Stop** ends the check. Closing the dialog stops refresh, and reopening a project never starts a check.

You can check public HTTPS product pages with a single structured price and currency, or use a JSON feed such as `{"price":41.50,"currency":"EUR"}`. The reader also recognises JSON-LD offers and product price metadata. It skips redirects, login pages, scripts and ambiguous offers such as several differently priced variants. Use the final product address or enter the price yourself. Check the product variant, pack size, delivery and tax before choosing **Use price**. A check alone never changes the estimate or places an order.

Each check sends a request to the specified address. Product and feed addresses are stored in the home and its saved scenarios. Use public links without credentials or secret tokens. The CSV includes supplier names, product links and the time of the accepted offer, and omits the separate feed address.

### Find local prices with AI

Use **Shopping list → Find with AI** or **Supplier prices → Find with AI** to search without entering store links. Manual prices and direct supplier checks work independently. Opening the form leaves the search idle.

1. Check **Country**. The first suggestion uses the system region or time zone. Type a name or two-letter code to choose another country. Add a city if you want to narrow the search.
2. Choose a [provider and model](automation.md#credentials-and-upgrades) with web search and citations. **Connect a model** and **Settings** use the same profiles as Assistant. The profile needs **Enable editor tools** to share product descriptions. You can limit the search to **Only items without a price**.
3. Choose a **Price range** for this search. **Entry-level** looks for lower-priced products that meet the specifications. **Mid-range**, the initial default, balances price and durability. **Premium** looks for higher-end construction, materials or finishes. The model judges these ranges relative to similar products in the chosen market.
4. Click **Search prices** to look up comparable furniture, doors, windows and materials. The editor prioritizes items without a price and skips expenses, linked products and fully covered items. Identical products share a single lookup. Each search covers up to 24 different products, in groups of four. Results appear as each group finishes.
5. Review the selling unit, size, colour, availability, delivery and tax on the product page using **Open link**. **Price confirmed** means the page’s structured price and currency matched the search result. **Web only** means a cited result could not be confirmed from structured data. Neither label guarantees the same product or a local store’s stock. The search skips uncited links, conflicting prices, ambiguous variants, and pages that explicitly report a price range or unavailable stock.
6. Tick individual offers or use **Select all**, then **Use selected prices**. This changes the draft and adds each accepted product’s supplier and link. If an exchange rate is missing, choose **Set exchange rate** and enter the rate once. **Save rate only** returns to the offers without changing your display currency.
7. **Apply changes** commits the budget. **Cancel** discards the draft, and **Ctrl+Z** undoes an applied budget. Manual edits remain available in the shopping list and rates. To check a saved product later, use **Supplier prices → Check prices**.

**Compare all** asks for up to three distinct listings per product in one search. It can cost more in provider fees. The finder uses cited prices and leaves missing ranges unavailable. It never multiplies a price to estimate another range. If a retailer link is reused for different ranges of one product, or the prices conflict in the same currency, the finder skips the conflicting offers.

Each row initially highlights **Mid-range** if available, otherwise the lowest available range. No rows start checked. Choose a price to see its product, store and verification status. For example, choose an entry-level lamp and a premium sofa, then check those two rows. Changing a checked row’s range clears its check. Even identical items can use different offers. After applying, each item keeps its own price and supplier link.

You can keep working in the budget during the search. **AI offers** returns to the results. Edits never add products to a running search. **Stop search** cancels the current request and keeps completed offers and selections. **Resume search** continues with the remaining products from that run. **Find more** searches up to 24 additional products. Once all eligible products have been searched, **Refresh prices** repeats the lookup for products still without a link.

**New search** clears the results and returns to the form so you can change location, price range, model or filter. Prices already added to the draft stay in place. Closing the budget stops all requests. A failed request never changes a price or triggers an automatic paid retry.

Starting a search saves the country, city and price range in local preferences. A search sends the selected market, requested ranges and product descriptions to your provider and checks cited retailer pages. Search and model fees may apply. [Review what is shared](automation.md#shopping-search-and-privacy).

### Compare budgets and export

Use **Scenarios → Save current budget** to name a starting point, then change prices or add expenses. Select a scenario to compare categories, totals, spending and any budget limits side by side. All scenarios use the current floor plan and display currency. The list supports up to 24 scenarios.

**Use scenario** restores its rates, target, recorded prices, supplier details, purchases and expenses. New objects keep their current prices and purchase status. **Update from current** replaces that saved scenario with today’s budget. Review the confirmation before restoring, replacing or deleting a scenario. These remain draft changes until you apply the dialog.

**Apply and export CSV** opens the file chooser after applying the draft. You can also export the saved project state from **Export → Project details → Shopping list**. The CSV includes every item regardless of filters. **Furniture**, **Opening**, **Purchase**, **Expense** and **Tax** rows add up to **Total**. **Measurement** rows explain material quantities. Each material’s amount includes labour. **Spent** plus **Outstanding** equals the total. The amount headings use the selected currency.

## Print plans, elevations and sections

Press **Ctrl+P** and choose a drawing. **Include all levels** prints the plans in order of elevation, starting with the lowest floor. In an elevation or section it stacks the storeys at their real heights. The four elevation directions use the project’s north arrow.

Choose **Drawing set** for floor plans followed by the four compass elevations and two perpendicular sections. Each plan marks both cuts and the direction you are looking. Change **Cut angle** to rotate A–A clockwise from a horizontal line on the plan. At 0° it looks up the plan, toward decreasing Y. B–B turns a further 90°. Each position slider runs from the far edge of the plan to the near edge in that view. A value of 0.500 crosses the centre. Sections show the clipped scene, hatch wall cuts and retain the actual doorway and window openings.

Choose paper size and orientation, then **Fit sheets** for a common scale. Check the dimensions with **Previous page** and **Next page**. Save the PDF and print at 100% or actual size. Check the graduated scale bar at the bottom left against a ruler. At 1:50 on landscape A4, the 2 m bar should measure 40 mm. If the printer resizes a page, the bar and the drawing still scale together. A single sheet can also be exported as SVG or PNG.

```sh
open-home3d example Rowan.oh3d --townhouse
open-home3d export Rowan.oh3d drawings.pdf --all --view set --paper a3 --fit --angle 24 --section 0.53 --section-b 0.44
open-home3d export Rowan.oh3d east.svg --all --view east --paper a3 --scale 50
open-home3d export Rowan.oh3d crossing.png --view section --angle 45 --section 0.4 --width 2400
```

## Export while you edit

Choose a destination in **Export**. Floor previews follow the same elevation order as **Project**. Check the filename, or the render dimensions for images and video. Cancelling the file chooser returns to the same settings. In **Drawings → Scale drawing**, press **Esc** in the print preview to go back to Drawings.

| To save | Choose |
| --- | --- |
| A self-contained HTML tour | **Walkthrough** |
| A still, panorama or MP4 | **Images and video** |
| A scaled PDF, SVG or PNG, or an exact picture of the plan | **Drawings** |
| A model for another application | **3D model** |
| A project-wide shopping list (CSV) or design data without embedded files (JSON) | **Project details** |

Drawings, tours, models, project JSON, shopping lists and renders use a snapshot of the home when you confirm the file name. You can continue editing while the file is prepared. Those later changes appear in the next export. One export runs at a time.

Choose **Cancel export** or **Cancel render** in the progress window to stop. Building a large scene can take a moment to finish the current step. Closing the editor during export lets you keep editing or stop the export and quit. The editor still checks for unsaved changes.

Choose **Export → Images and video**. Choose **Still image** to render the current angle or **360° panorama** from Walk. Follow captures a first-person view at eye level. From Orbit, a panorama starts at a clear position in a room. For interiors, choose four samples or more to include light from the sky and up to two bounces from nearby surfaces. The renderer samples exterior windows separately so a narrow opening can still light the opposite wall. Use 16 or 32 samples for cleaner shadows from lamps and sunlit edges. One sample is quicker for checking a camera path. Cutaways use studio lighting.

Choose **Preview** to check the selected camera, floor scope, sky and reflections without creating a file. The preview uses the same ray tracer and caps the width at 704 pixels and the sample count at eight. For video, drag **Frame**, type a frame number, or jump to **First frame** or **Last frame**. Previewing a frame works without FFmpeg. Use **Back to settings** or **Esc** to adjust the export. **Render PNG** or **Render MP4** uses your full width and sample count.

**Render device** selects CPU, GPU · Vulkan or Automatic. Automatic prefers hardware Vulkan compute and falls back to CPU when no compatible device is available, a scene exceeds adapter limits or a GPU pass fails. The progress panel names the active device. GPU mode requires Vulkan and reports failures. For testing it also accepts a software Vulkan implementation, labelled `Cpu` in the device name. A software Vulkan device uses the processor. Use [**Edit → Preferences → Graphics**](linux.md#graphics) to pick a specific adapter for previews and exports. A change to this preference takes effect in the 3D view after restarting. Changing **Render device** here only affects the render job. When the chosen card is disconnected, Automatic can use another available GPU. GPU mode reports the missing card. If the selected device is software, Automatic uses the CPU.

Use `open-home3d render-devices` for available Vulkan names, drivers and adapter types. Set `OH3D_GPU` to part of a name to select an adapter. `render --device cpu`, `--device gpu` and `--device auto` choose a mode for stills, panoramas and videos. The command reports the active renderer on standard error. The headless build can include Vulkan with `cargo build --release --no-default-features --features gpu --locked -p open-home3d`. A CPU-only build remains available without `--features gpu`.

By default, the output contains only the active floor. Select **Include all levels** to show the rest of the house and any connecting stairwells. In Orbit this frames the building. In Walk, the camera follows the height of the step where you are standing.

### Edit a camera path

Use **Save current view** in the render window to record a camera on the active floor. **Visit** recalls its position, eye height, tilt and lens. A narrow panel crops the sides of the view. Use **Preview** to check the full recording area. **Fit** returns to the default camera.

Choose **Adjust…** beside a viewpoint to change its plan coordinates, height above this floor, heading, tilt or vertical field of view. A heading of 0° points up the plan, 90° points right. Negative tilt looks down. The preview updates as you edit. **Use current view** copies the desktop camera into the draft. **Reset** returns to the original values and **Save changes** updates the project. You can undo that edit.

Use the up and down arrows to change the order for video, saved views in the HTML tour and the one-based `--shot` index on the command line. Save two or more viewpoints to define a **Video tour** on the active floor. Add intermediate viewpoints to guide the camera around walls. A video uses the selected floor’s viewpoints even when other floors are visible. With fewer than two viewpoints the camera orbits the whole model in the chosen scope. MP4 export uses FFmpeg. The editor prefers H.264 (libx264) and uses AV1 (libaom-av1) when that is the available encoder. Check AV1 support on the intended player when sharing a film from Flatpak.

For a long video, check **Recovery**. Its size shows the extra space required beside the video. The editor saves complete frames as private, uncompressed image data in `NAME.mp4.oh3d-frames`. If you stop the job or the computer restarts, repeat the export with Recovery enabled, the same filename, the same project and floor, the same render settings and the same rendering device. Each verified frame is reused. The file is removed after the finished MP4 is saved.

On the command line add `--resume` to the first render and each retry. A different project, version, device or setup cannot reuse the same file. Choose a different filename to start another job. If you abandon an interrupted video, you can delete its recovery file once the export has stopped. Keep it private, as it contains images from inside the home.

For example, these commands use an existing Willow project to render the first saved view upstairs as a panorama, then record a five-second video along the downstairs path. Both include the stair opening.

```sh
open-home3d render Willow.oh3d landing.png --panorama --all --level 2 --shot 1 --width 2560 --samples 16
open-home3d render Willow.oh3d lounge.mp4 --all --seconds 5 --fps 24 --width 960 --samples 4 --resume
```

## Keyboard and view controls

| Action | Shortcut |
| --- | --- |
| New, open, save, save as | Ctrl+N, Ctrl+O, Ctrl+S, Ctrl+Shift+S |
| Undo and redo | Ctrl+Z, Ctrl+Y or Ctrl+Shift+Z |
| Browse project history | Ctrl+H |
| Compare room layouts or style a room | Ctrl+L or Ctrl+Shift+L |
| Insert an object by measurement | Ctrl+K, Alt+1 through Alt+9 to switch tools |
| Find an object by name, type, measurement or #ID | Ctrl+F, then Up or Down and Enter |
| Select the next or previous visible object on this floor | F6 or Shift+F6 |
| Focus the first Inspect field, then move between fields | F7, then Tab or Shift+Tab |
| Select, wall, measure, text | V, W, M, T in Orbit |
| Extend or toggle a selection | Shift+click |
| Select with a rectangle starting anywhere on the plan | Ctrl+drag, configurable in Preferences |
| Move the selection in Orbit | Arrow keys for 10 mm, Shift+arrows for 100 mm |
| Rotate furniture by 15° in either direction | R or Shift+R |
| Cut, copy, paste, duplicate | Ctrl+X, Ctrl+C, Ctrl+V, Ctrl+D |
| Select all visible objects on this floor | Ctrl+A |
| Hide selection, show all objects on this floor | H, Shift+H |
| Group and ungroup furniture | Ctrl+G, Ctrl+Shift+G |
| Delete selection | Delete or Backspace |
| Fit both views | F |
| Pan the plan | Space+drag, right drag or middle drag |
| Cancel a tool or clear selection | Esc |
| Print preview and help | Ctrl+P, F1 |

Open **Edit → Insert by measurement** or press Ctrl+K. A blank floor starts with a room. A selected wall starts with a door. Otherwise, type a furniture name and choose a match with Up and Down. Switch tools with Alt and a number from 1 to 9. Tab moves through the fields. Both views show the proposed change. Enter accepts one edit and Esc cancels it.

Distances default to millimetres or inches to match the project. You can also type units into distance fields in **Inspect**. For example, `4.5 m`, `450 cm` and `4500` in a metric plan give the same width. `3' 6 1/4"` and `3′ 6¼″` are equivalent. X increases to the right, Y increases down the plan. A room uses a centreline starting point and clear inside dimensions. For a door or window, enter its wall ID and the distance from the start of the wall to the centre of the opening. The initial offset uses the largest available gap.

The furniture clipboard persists across project switches within one running editor. It carries the required model and texture data. Under **Edit → Preferences**, choose English, French, German or Spanish, adjust the scale and increase contrast. You can search furniture in English or the current language, with or without accents. Changing language keeps the original project names and saved dimensions. In [Assistant](automation.md), connect a tool-capable model and send requests in a language it understands. Refine the preview in chat and approve or discard the batch. Technical details from importers, drivers and external tools can appear in English.

On Linux the plan exposes visible objects as individual controls through [AT-SPI](https://gnome.pages.gitlab.gnome.org/at-spi2-core/libatspi/iface.Action.html). Each control includes the permanent ID and measured details. Activating one selects it in both views. The status line announces the current selection and edit warnings. Use F6 to move through a floor, F7 to begin editing or Ctrl+F to search across floors.
