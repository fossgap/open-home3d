# Open Home 3D

## People and tasks

People planning their own home need to measure rooms, test furniture arrangements, and walk through a design before committing to changes. The first screen opens an editable furnished example with the floor plan and 3D view side by side. Changes should be clear in both views and reversible. A blank home and imported plans support real projects.

## Platform

Linux desktop with keyboard, mouse and trackpad. Shared interactive homes should work offline in a browser. Keep local plans and pictures private. Users review suggested changes before they take effect.

## Stack

The project brief proposes Rust, Bevy, wgpu and egui. A window-independent model owns dimensions, IDs, history and file validation. The app and agent tools must obey those same rules.

## Verification

Use the adjoining rooms, 900 mm door, scaled print, performance and offline walk checks in document.md. Record limits alongside measured results. Device coverage, distribution licensing and the optional model provider remain open decisions.
