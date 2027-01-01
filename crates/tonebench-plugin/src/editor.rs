//! What the host needs to show the board in a window of its own.

use std::{
    error::Error,
    sync::{Arc, Mutex, PoisonError},
};

use baseview::{
    HandlerError, Window, WindowSettings, WindowSize,
    host::{Host, HostCallbacks, HostMainThreadCaller},
};
use nice_plug::{
    context::gui::GuiContext,
    editor::{
        self, Editor, EditorHandle, HostMethods, ParentWindowHandle, ResizeHint, SpawnedEditor,
        dpi::{LogicalSize, NativeSize},
    },
};

use crate::{Project, window::BoardWindow};

/// Size in points of the first window, and of the smallest.
const SIZE: LogicalSize<f32> = LogicalSize::new(1180.0, 740.0);
const LEAST: LogicalSize<f32> = LogicalSize::new(760.0, 480.0);

/// How large the window is, which outlives it.
pub struct Extent {
    pub size: WindowSize,
}

/// Opens windows with the board.
pub struct Board {
    project: Arc<Project>,
    extent: Arc<Mutex<Extent>>,
}

impl Board {
    pub(crate) fn new(project: Arc<Project>) -> Self {
        let size = LogicalSize::new(f64::from(SIZE.width), f64::from(SIZE.height));
        let size = WindowSize::from_logical(size, 1.0);
        Self {
            project,
            extent: Arc::new(Mutex::new(Extent { size })),
        }
    }

    fn last_size(&self) -> WindowSize {
        let extent = self.extent.lock().unwrap_or_else(PoisonError::into_inner);
        extent.size
    }
}

const fn resize_hint() -> ResizeHint {
    ResizeHint::resizable().with_min_logical_size(LEAST)
}

struct Callbacks(Box<dyn editor::HostCallbacks>);

impl HostCallbacks for Callbacks {
    fn request_resize(&mut self, size: WindowSize) -> Result<(), HandlerError> {
        let asked = self
            .0
            .request_resize(size.physical.into(), size.scale_factor);
        asked.map_err(HandlerError::from_boxed)
    }

    fn destroyed(&mut self) {
        self.0.destroyed();
    }
}

struct MainThread(Box<dyn editor::HostMainThreadCaller>);

impl HostMainThreadCaller for MainThread {
    fn call_main_thread(&mut self) {
        self.0.call_main_thread();
    }
}

impl Editor for Board {
    type Handle = Handle;

    fn spawn(
        &self,
        parent: Option<ParentWindowHandle>,
        wait_for_parent: bool,
        fallback_scale_factor: Option<f64>,
        context: GuiContext,
        host: Option<HostMethods>,
    ) -> Result<SpawnedEditor<Handle>, Box<dyn Error>> {
        // Not locked any longer than this: the window notes its size while it opens.
        let size = self.last_size().logical;
        let settings = WindowSettings::new()
            .with_title("Tonebench")
            .with_size(size)
            .with_min_size::<baseview::dpi::Size>(Some(LEAST.into()))
            .with_resizable(true)
            .with_parent(parent.as_ref())
            .with_wait_for_parent(wait_for_parent)
            .with_fallback_scale_factor(fallback_scale_factor);
        let host = host.map(|host| {
            Host::new()
                .with_callbacks(Callbacks(host.callbacks))
                .with_main_thread(MainThread(host.main_thread_caller))
        });
        let (project, extent) = (self.project.clone(), self.extent.clone());
        let window = Window::create_with_host(
            settings,
            move |window| BoardWindow::new(window, project, extent, context),
            host,
        )?;
        Ok(SpawnedEditor {
            handle: Handle(()),
            window,
        })
    }

    fn size(&self) -> NativeSize<u32> {
        let size = self.last_size();
        NativeSize::from_logical_or_physical(size.logical, size.physical)
    }

    fn resize_hint(&self) -> ResizeHint {
        resize_hint()
    }
}

/// An open window.
pub struct Handle(());

impl EditorHandle for Handle {
    type Window = Window;
    type Error = baseview::Error;

    fn run_until_closed(window: Window) -> Result<(), baseview::Error> {
        window.run_until_closed()
    }

    fn set_parent(
        &self,
        parent: ParentWindowHandle,
        window: &Window,
    ) -> Result<(), baseview::Error> {
        window.set_parent(&parent)
    }

    fn show(&self, window: &Window) -> Result<(), baseview::Error> {
        let shown = window.show();
        window.waker().request_redraw();
        shown
    }

    fn hide(&self, window: &Window) -> Result<(), baseview::Error> {
        window.hide()
    }

    fn set_size(&self, size: NativeSize<u32>, window: &Window) -> Result<(), baseview::Error> {
        window.resize(size)
    }

    fn host_main_thread_callback(&self, window: &Window) {
        window.host_main_thread_callback();
    }

    fn adjust_size(&self, size: NativeSize<u32>, window: &Window) -> Option<NativeSize<u32>> {
        let now = window.size();
        let physical_or_logical = NativeSize::from_logical_or_physical(now.logical, now.physical);
        Some(resize_hint().adjust_size(size, physical_or_logical, now.scale_factor))
    }

    fn set_fallback_scale_factor(
        &self,
        scale: f64,
        window: &Window,
    ) -> Result<(), baseview::Error> {
        window.suggest_fallback_scale_factor(scale)
    }

    fn param_value_changed(&self, _id: &str, _value: f32) {}

    fn param_modulation_changed(&self, _id: &str, _offset: f32) {}
}
