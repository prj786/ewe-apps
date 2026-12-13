//! The surface the video is drawn into: a `wl_subsurface` of the window, placed BELOW
//! the window's own surface, mapped with one black pixel stretched (wp_viewporter) to
//! the stage's box — the letterbox. waylandsink builds its own area + video
//! sub-surfaces inside it and attaches each decoded frame (a VA dmabuf: no copy, no CPU
//! conversion). The window is transparent where the stage is, and libewe draws the
//! controls and subtitles over it. The spike: docs/SPIKE-PLAYER.md (branch
//! `spike/player-video`); libewe ask 3 (`ewe::video`) is this, done app-side.
//!
//! Every object here is on the app's one Wayland connection (a sub-surface must be: its
//! parent is iced's surface), on an event queue of our own (libewe's transfer worker
//! does the same). A protocol error would end the app's connection, so this stays small.

use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_region, wl_registry, wl_shm, wl_shm_pool, wl_subcompositor,
    wl_subsurface, wl_surface,
};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, delegate_noop};
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};

pub struct Wl;

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Wl {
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
delegate_noop!(Wl: wl_compositor::WlCompositor);
delegate_noop!(Wl: wl_subcompositor::WlSubcompositor);
delegate_noop!(Wl: wl_subsurface::WlSubsurface);
delegate_noop!(Wl: wl_region::WlRegion);
delegate_noop!(Wl: wl_shm_pool::WlShmPool);
delegate_noop!(Wl: wp_viewporter::WpViewporter);
delegate_noop!(Wl: wp_viewport::WpViewport);
delegate_noop!(Wl: ignore wl_surface::WlSurface);
delegate_noop!(Wl: ignore wl_buffer::WlBuffer);
delegate_noop!(Wl: ignore wl_shm::WlShm);

/// The stage's box in the window, logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

pub struct Host {
    conn: Connection,
    _queue: EventQueue<Wl>,
    parent: wl_surface::WlSurface,
    surface: wl_surface::WlSurface,
    sub: wl_subsurface::WlSubsurface,
    viewport: Option<wp_viewport::WpViewport>,
    buffer: wl_buffer::WlBuffer,
    shown: bool,
    at: Rect,
}

impl std::fmt::Debug for Host {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Host")
            .field("at", &self.at)
            .field("shown", &self.shown)
            .finish()
    }
}

impl Host {
    /// A host under the window whose raw `wl_display` / `wl_surface` these are.
    ///
    /// # Safety
    /// Both pointers are winit's live handles of the app's window, and outlive the host
    /// (the session that owns it ends before the window does).
    pub unsafe fn new(display: usize, parent: usize, at: Rect) -> Result<Host, String> {
        use wayland_backend::client::{Backend, ObjectId};
        // SAFETY: see the function's contract
        let backend = unsafe { Backend::from_foreign_display(display as *mut _) };
        let conn = Connection::from_backend(backend);
        let (globals, queue) = registry_queue_init::<Wl>(&conn).map_err(|e| e.to_string())?;
        let qh = queue.handle();
        // SAFETY: see the function's contract
        let parent_id =
            unsafe { ObjectId::from_ptr(wl_surface::WlSurface::interface(), parent as *mut _) }
                .map_err(|e| e.to_string())?;
        let parent = wl_surface::WlSurface::from_id(&conn, parent_id).map_err(|e| e.to_string())?;
        let compositor: wl_compositor::WlCompositor =
            globals.bind(&qh, 1..=4, ()).map_err(|e| e.to_string())?;
        let subcompositor: wl_subcompositor::WlSubcompositor =
            globals.bind(&qh, 1..=1, ()).map_err(|e| e.to_string())?;
        let shm: wl_shm::WlShm = globals.bind(&qh, 1..=1, ()).map_err(|e| e.to_string())?;
        let viewporter: Option<wp_viewporter::WpViewporter> = globals.bind(&qh, 1..=1, ()).ok();

        let surface = compositor.create_surface(&qh, ());
        let sub = subcompositor.get_subsurface(&surface, &parent, &qh, ());
        // the video's commits land at once (the window's own frames are not waited for)
        sub.set_desync();
        // below the window: libewe draws the controls over it
        sub.place_below(&parent);
        // no input: the window above gets every click
        let region = compositor.create_region(&qh, ());
        surface.set_input_region(Some(&region));
        region.destroy();

        // one black pixel
        let fd = rustix::fs::memfd_create("ewe-player-host", rustix::fs::MemfdFlags::CLOEXEC)
            .map_err(|e| e.to_string())?;
        rustix::fs::ftruncate(&fd, 4).map_err(|e| e.to_string())?;
        rustix::io::write(&fd, &[0, 0, 0, 255]).map_err(|e| e.to_string())?;
        let pool = shm.create_pool(std::os::fd::AsFd::as_fd(&fd), 4, &qh, ());
        let buffer = pool.create_buffer(0, 1, 1, 4, wl_shm::Format::Xrgb8888, &qh, ());
        pool.destroy();
        let viewport = viewporter
            .as_ref()
            .map(|v| v.get_viewport(&surface, &qh, ()));
        let mut host = Host {
            conn,
            _queue: queue,
            parent,
            surface,
            sub,
            viewport,
            buffer,
            shown: false,
            at,
        };
        host.place(at);
        host.show(true);
        Ok(host)
    }

    /// Move and size the host to the stage's box (`expose` the sink after this).
    pub fn place(&mut self, at: Rect) {
        self.at = at;
        self.sub.set_position(at.x, at.y);
        if let Some(v) = &self.viewport {
            v.set_destination(at.width.max(1), at.height.max(1));
        }
        self.surface.commit();
        // the sub-surface's place applies with the parent's next commit (iced's)
        let _ = self.conn.flush();
    }

    /// Map (the black pixel) or unmap the host — and with it the video inside it.
    pub fn show(&mut self, shown: bool) {
        if self.shown == shown {
            return;
        }
        self.shown = shown;
        if shown {
            self.surface.attach(Some(&self.buffer), 0, 0);
            self.surface.damage(0, 0, i32::MAX, i32::MAX);
        } else {
            self.surface.attach(None, 0, 0);
        }
        self.surface.commit();
        // the parent commits on its next frame; ask for one so the change shows now
        self.parent.commit();
        let _ = self.conn.flush();
    }

    pub fn at(&self) -> Rect {
        self.at
    }

    /// Commit the host with nothing new: what waylandsink placed INSIDE it (its area
    /// sub-surface's position, set by a render rectangle) is the host's pending state
    /// and applies only with the host's commit. Without it a picture letterboxed in a
    /// stage below the header sat at the stage's old place (y 0: 40 px too high).
    pub fn commit(&mut self) {
        self.surface.commit();
        let _ = self.conn.flush();
    }

    /// The raw `wl_surface` waylandsink draws into.
    pub fn surface_ptr(&self) -> usize {
        self.surface.id().as_ptr() as usize
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.sub.destroy();
        self.surface.destroy();
        self.buffer.destroy();
        if let Some(v) = &self.viewport {
            v.destroy();
        }
        let _ = self.conn.flush();
    }
}
