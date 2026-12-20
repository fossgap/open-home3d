# NVIDIA OpenGL on Linux

These are the sources used to build the editor and its private Wayland EGL provider. Cargo and the Linux packager build them offline. The provider has its own SONAME, `liboh3d-egl-wayland.so.1`. No NVIDIA binary driver or system EGL registration is included.

## wgpu-hal 26.0.6

The root Cargo patch selects the sources, build script, examples, normalised manifest and notices from the [wgpu-hal crate](https://crates.io/crates/wgpu-hal/26.0.6). The original archive SHA-256 is `a8d0e67224cc7305b3b4eb2cc57ca4c4c3afc665c1d1bee162ea806e19c47bdd`. The MIT and Apache 2.0 licences are included.

The [egl.rs](wgpu-hal/src/gles/egl.rs) changes align display selection with winit. An X11 client without a Wayland display or socket must avoid implicitly connecting to `wayland-0`. On Linux the NVIDIA EGL implementation needs the following additional handling.

* An EGL configuration with the window bit can present even when it lacks native renderability. A pbuffer alone never qualifies. For opaque X11 windows, select a configuration matching the display's default visual before creating the context.
* Try desktop OpenGL 4.6 and 4.3 before the old 3.3 and GLES fallbacks.
* Request a back buffer. Desktop GL explicitly selects it before copying the rendered image because the initial draw buffer can be `GL_NONE`.

Two return types in `egl.rs` and `vulkan/device.rs` spell out previously elided lifetimes to keep path-dependency builds warning-free.

## Wayland external platform

The source in [egl-wayland2](egl-wayland2) is the Wayland and base subset of [NVIDIA egl-wayland2 1.0.4](https://github.com/NVIDIA/egl-wayland2/tree/cbb8d7048a9500c1be57151d53cd390c560aeac5) under Apache 2.0. The archive SHA-256 is `2acc1da7e57fe1c7605b77daffc22e8a35efce124462af103e0566144d6d4ebc`. In [OpenDrmDevice](egl-wayland2/src/wayland/wayland-display.c), the bound DRM driver identifies which device NVIDIA EGL can open. Two PCI devices with the same NVIDIA vendor ID can run different drivers.

The [offload check](../src/world/gl/wayland/offload.rs) only considers this library when the caller requests OpenGL with NVIDIA PRIME offload on Wayland. It tries the system EGL path first. A separate process presents a small buffer on a surface with no window role, then checks that the compositor accepts it. This keeps a failed import from disconnecting the editor. The private library must pass the same trial before use. Driver support for the external platform interface is tested by this operation. There is no model, device-node or driver-version list.

The [build helper](../scripts/nvidia_wayland.py) substitutes for the upstream Meson install. It generates protocol bindings in a temporary directory, builds the shared object and leaves system settings alone. The following build inputs are included with their original notices.

* [eglexternalplatform 1.2](https://github.com/NVIDIA/eglexternalplatform/tree/cf9f10589775c1b4d90f1df6f417f8cf1bed7ec6) interface headers and MIT notice, archive SHA-256 `5a8a958b1bf1e7f620ce319967f1bc4ffaddab88c7c41b8cfca6af8f8c2359a6`.
* `wayland-egl-backend.h` from `libwayland-egl-backend-dev` 1.26.0-1, amd64 package SHA-256 `682ffeaf3b23b390ffb9a904dcc1c34cca694bcd32299d4a2610bd23563c4dbe`.
* The five [Wayland protocol definitions](https://gitlab.freedesktop.org/wayland/wayland-protocols/-/tree/1.49) used by this provider. The additional `wayland-drm.xml` comes from egl-wayland2. See each XML file for its notice.
* The upstream `dma-buf.h` Linux interface header carries the Linux syscall exception. A copy of GPL version 2 accompanies it. The list helper and Wayland EGL header retain their permission notices.

## Updating

Compare these directories to fresh copies of the pinned archives before updating. Keep the Cargo and provider changes separate. Remove each when an unmodified replacement passes the relevant [graphics checks](../docs/testing.md) on both a single-driver display and a mixed nouveau/NVIDIA Wayland display. Retest the Mesa path and the four packaged payloads. Update the inventory, source list, tests and checksums together.
