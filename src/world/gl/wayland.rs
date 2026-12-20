//! Supply a compatible surface before wgpu chooses its adapter. On Wayland,
//! opening EGL on the default display and later switching to winit's display
//! invalidates the first context in wgpu-hal 26. Winit replaces the uncommitted
//! probe surface with the editor window on resume.
#[cfg(target_os = "linux")]
pub(crate) mod offload;
use bevy::{
    prelude::{App, With},
    render::settings::{Backends, WgpuSettings},
    window::{PrimaryWindow, RawHandleWrapper, RawHandleWrapperHolder, WindowWrapper},
    winit::DisplayHandleWrapper,
};
use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, RawDisplayHandle,
    RawWindowHandle, WaylandWindowHandle, WindowHandle,
};
use std::ptr::NonNull;
use wayland_backend::client::Backend;
use wayland_client::{
    Connection, Dispatch, Proxy, QueueHandle,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{wl_compositor::WlCompositor, wl_registry, wl_surface::WlSurface},
};

struct State;

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
wayland_client::delegate_noop!(State: ignore WlCompositor);
wayland_client::delegate_noop!(State: ignore WlSurface);

struct Probe<D> {
    surface: WlSurface,
    _connection: Connection,
    // Drop the display last, after all proxies using it.
    owner: D,
}

impl<D: HasDisplayHandle> HasDisplayHandle for Probe<D> {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        self.owner.display_handle()
    }
}
impl<D> HasWindowHandle for Probe<D> {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        let ptr =
            NonNull::new(self.surface.id().as_ptr().cast()).ok_or(HandleError::Unavailable)?;
        let raw = RawWindowHandle::Wayland(WaylandWindowHandle::new(ptr));
        // SAFETY: this borrow keeps the wl_surface and its display alive.
        Ok(unsafe { WindowHandle::borrow_raw(raw) })
    }
}
impl<D> Drop for Probe<D> {
    fn drop(&mut self) {
        self.surface.destroy();
    }
}

fn probe<D>(connection: Connection, owner: D) -> Result<Probe<D>, String> {
    let (globals, queue) = registry_queue_init::<State>(&connection).map_err(|e| e.to_string())?;
    let compositor: WlCompositor = globals
        .bind(&queue.handle(), 1..=4, ())
        .map_err(|e| e.to_string())?;
    let surface = compositor.create_surface(&queue.handle(), ());
    Ok(Probe {
        surface,
        _connection: connection,
        owner,
    })
}

pub(super) fn prepare(app: &mut App) -> Result<(), String> {
    if !WgpuSettings::default()
        .backends
        .is_some_and(|b| b.contains(Backends::GL))
    {
        return Ok(());
    }
    let world = app.world_mut();
    let owner = world.resource::<DisplayHandleWrapper>().0.clone();
    let RawDisplayHandle::Wayland(handle) =
        owner.display_handle().map_err(|e| e.to_string())?.as_raw()
    else {
        return Ok(());
    };
    let holder = world
        .query_filtered::<&RawHandleWrapperHolder, With<PrimaryWindow>>()
        .single(world)
        .map_err(|e| e.to_string())?
        .clone();
    let mut slot = holder.0.lock().map_err(|e| e.to_string())?;
    if slot.is_some() {
        return Ok(());
    }
    // SAFETY: this is winit's live wl_display. Its owned display handle is
    // retained until the borrowed connection is dropped, also on early errors.
    let backend = unsafe { Backend::from_foreign_display(handle.display.as_ptr().cast()) };
    let connection = Connection::from_backend(backend);
    let probe = WindowWrapper::new(probe(connection, owner)?);
    *slot = Some(RawHandleWrapper::new(&probe).map_err(|e| e.to_string())?);
    Ok(())
}
