# open-home3d

Open Home 3D is a planned Linux desktop alternative to Sweet Home 3D for drawing floor plans, furnishing rooms and exploring them in 3D.

The proposed [native Rust tech stack](document.md#native-rust-tech-stack) uses Bevy, wgpu and egui for the editor and a read-only WebAssembly viewer for sharing. See [What's missing?](document.md#whats-missing) for additional requirements and [prototype checks](document.md#prototype-checks) for how to test the design.

## Features

- Home design 2d 3d
- floor design
- interior design
- Fast rendering
- Virtual Html render
- First person
- Third person
- Furnitures management 
    - quick impor/modelling from images
- Colors
- AI assistant
- MCP for Agent design
- quick design
- GPU acceleration

## Hard Requirements

- Plan the complete implementation and testing (end product should be fully operationnal)
- Feature parity with similar interior design apps
- Compatibility: Linux
- Performance,speed
- GPU acceleration
- Pristine UI and UX

## Brainstorming

- Most of 3D Home builders are paid (SketchUp,Planner 5d) or too complex (blender) to use for regular users. Goal here is to build a new flexible, easy to use 3D home builder for regular users.
- open-home3d is similar in concept to the now old generation sweethome3d but without the later pain points:
    - old architecture and tech
    - slow
    - bad 3d
- Use rea to reverse engeneer sweethome3d and build open-home3d with a modern tech stack solving all the issues of sweethome3d 

## Ressources

- https://www.sweethome3d.com/fr/
- https://github.com/morluto/rea
