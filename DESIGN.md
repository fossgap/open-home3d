---
name: Open Home 3D
description: A measured drawing desk with a live view of the rooms being edited.
colors:
  primary: "#1e5dc4"
  selection: "#e7f1ff"
  navy: "#182b45"
  ink: "#1c2c3f"
  muted: "#536579"
  divider: "#d2dbe5"
  paper: "#f7f9fc"
  white: "#ffffff"
  error: "#ab3520"
  tour-header: "#172b44"
typography:
  heading:
    fontFamily: Lato
    fontSize: 19px
    fontWeight: 700
  title:
    fontFamily: Lato
    fontSize: 17px
    fontWeight: 700
  body:
    fontFamily: Lato
    fontSize: 14.5px
    fontWeight: 400
  button:
    fontFamily: Lato
    fontSize: 14px
    fontWeight: 700
  detail:
    fontFamily: Lato
    fontSize: 13px
    fontWeight: 400
rounded:
  control: 5px
  overlay: 7px
  dialog: 9px
spacing:
  gap: 7px
  sidebar-inset: 12px
  tour-inset: 16px
components:
  button-primary:
    backgroundColor: "{colors.primary}"
    textColor: "{colors.white}"
    typography: "{typography.button}"
    rounded: "{rounded.control}"
    padding: 6px 9px
    height: 32px
  button-secondary:
    backgroundColor: "{colors.paper}"
    textColor: "{colors.ink}"
    typography: "{typography.button}"
    rounded: "{rounded.control}"
    padding: 6px 9px
  project-header:
    backgroundColor: "{colors.navy}"
    textColor: "{colors.white}"
    height: 53px
  tour-header:
    backgroundColor: "{colors.tour-header}"
    textColor: "{colors.white}"
    padding: 11px 20px
---

# Open Home 3D

## Overview

Keep the measured plan beside the rooms it describes. At first launch a person can compare a sofa in the library, its footprint against the wall, and the upholstered piece in daylight. Dragging it changes both views. The surrounding controls should leave enough space to judge the result.

The [desktop reference](docs/images/alder.png) is a capture of the editable sample. The [desktop style](src/editor/style.rs), [panel layout](src/editor/panels.rs) and [tour](viewer/index.html) define the values in use. Desktop measurements below are logical pixels at the default interface scale.

## Colors

The navy strip holds project actions. White work surfaces and quiet grey rules separate the two canvases. Use solid blue for active tools and the main action in a dialog. Use pale blue for secondary emphasis and hover. Keep brick red for errors and risky actions. Give warnings text and a position in the plan wherever possible.

The warm timber, green upholstery and highlights in the sample belong to the home. They change with the user's choices. Show the real materials in previews.

## Typography

The editor bundles regular and bold Lato. Use 19 for the window heading, 17 for section titles, 14.5 for instructions, 14 bold for controls and 13 for dimensions and hints. Keep the unit beside its measurement. Use sentence case. The tour keeps the same hierarchy with local browser fonts so it can travel offline.

## Layout

- A 53 px project bar and 49 px drawing toolbar lead into the workspace. The 34 px bottom strip reports the active tool, snap, units and renderer.
- The left column is 258 px above 1200 px, 236 px at smaller widths and 310 px when reviewing a proposal. Library, Inspect and Project share it.
- Split starts evenly. The divider can move between 31% and 69% of the available canvas area. Each camera keeps its own controls within reach. Preserve the active tools and drop redundant headings first in compact layouts.
- The shared tour gives the camera the full area below a single header. At 850 px the controls tighten and secondary details disappear. At 710 px the floor and saved-view selectors occupy their own row.

## Elevation & Depth

Use narrow rules, plain surfaces and persistent alignment for the workspace. A dimmed background marks a blocking dialog. A soft shadow lifts the tour's map, help and touch controls over any material. In the 3D scene, daylight, contact shadows and the cutaway reveal scale and depth.

## Shapes

Use square canvas corners, 5 px control corners and 9 px dialog corners. Keep outline icons legible alongside the tool name. The house mark recurs in the project bar and the exported tour.

## Components

- **Furniture tile.** Use a rendered three-quarter view, the item name and its actual width and depth. The plan uses the same item from above. Keep the entire tile draggable.
- **Plan.** Wall strokes, openings and door arcs carry the drawing. Keep grid lines light. Place room name and area together in clear space. Keep a north arrow and scale visible when zooming.
- **Project.** List floors by elevation and mark the active one with a check. Keep visibility and locking in aligned columns. Level and blueprint settings open in the sidebar with a fixed back control.
- **Inspector.** Keep the selection identity, visibility and actions above the scrolling fields. Group related measurements with aligned value fields. Put the surface choice directly above the material, colour and texture controls. Show only shared controls for multiple objects.
- **Export.** Choose the output on the left and configure it on the right. When space is tight, replace the list with a single selector. Keep the primary action and filename or render dimensions visible below the scrolling options. Use the current plan geometry for level previews.
- **Costs & shopping list.** Start with the budget, paid amount and balance. Align amounts on the right and use a named warning for overspending. Keep the estimate and actions visible below the scrolling section. Expand a finish to see the contributing surfaces. Edit a purchase in place or open the row for supplier details. Keep proposed prices separate until accepted.
- **Dialogs.** Keep the title and close control visible. Scroll tall content at small heights. Use a single main action with a verb that describes what will happen.
- **Tour.** Mark the active camera with a white button in the dark header. In Walk, keep the map near the upper left and movement controls near the lower right.

## Do's and Don'ts

- Test real furniture, long names, alternate units and French labels at compact sizes. Verify keyboard focus and the high-contrast setting.
- Keep specific actions such as **Save walkthrough** and **Apply** distinct from closing a preview.
- Keep tool and camera state legible without relying on colour alone. Avoid decorations over dimensions, unlabelled destructive actions and remote fonts or images.
