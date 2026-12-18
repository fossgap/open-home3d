# Implementation and test plan

1. Keep IDs, coordinates, surface finishes, levels and asset references in a window-independent Rust model. Exercise joining, snapping, intersections, splits, holes and clear areas. Test invalid changes against history before building the interface.
2. Build procedural furniture and shared meshes for Bevy, model exports, snapshots and the offline viewer. Verify the same door and material appear across outputs. Use the furnished example as a visual fixture.
3. Add interactive plan tools, dimension editing, catalogue, selection, inspector, levels and navigation. Check pointer, keyboard, small windows, high DPI and recovery. Prioritize a complete offline loop from new home to printable plan.
4. Save versioned projects using verified temporary archives. Import real guide data and generated adversarial fixtures. Check fitted and measured paper output, browser isolation and asset portability.
5. Keep suggestion generation separate from acceptance. Check natural language editing, explicit proposals, path confinement, stale revisions, undo and rejection. External agent tests use a disposable project.
6. Profile repeatable houses with 200 and 1,000 objects. Record environment details, startup, latency and frame distribution. Distinguish software Vulkan from physical GPU trials. Package only after running the same checks against a staged executable.

The acceptance matrix in the README and test notes records the delivered scope and remaining differences. The original design brief stays in document.md.
