//! The window: it gives the board its input and puts it on the screen.

use std::{
    cell::{Cell, RefCell},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

use baseview::{
    Event, EventStatus, HandlerError, MouseCursor, MouseEvent, WindowContext, WindowEvent,
    WindowHandler, WindowSize,
};
use egui::{CursorIcon, OutputCommand, Rect, ViewportId, pos2, vec2};
use egui_wgpu::{RenderState, RendererOptions, ScreenDescriptor, wgpu};
use nice_plug::context::gui::GuiContext;
use tonebench_app::app::{
    hosted::{self, Interface},
    keys, style,
};

use crate::{CHANGES, Project, editor::Extent, input::Input};

/// The screen's side of the graphics hardware.
struct Canvas {
    instance: wgpu::Instance,
    surface: wgpu::Surface<'static>,
    state: RenderState,
    size: [u32; 2],
}

impl Canvas {
    fn new(window: &WindowContext) -> Result<Self, HandlerError> {
        let display = Box::new(window.platform_handle());
        let descriptor = wgpu::InstanceDescriptor::new_with_display_handle(display);
        let instance = wgpu::Instance::new(descriptor);
        let surface = instance.create_surface(window.platform_handle())?;
        let state = pollster::block_on(RenderState::create(
            &hosted::graphics(),
            &instance,
            Some(&surface),
            RendererOptions::default(),
        ))?;
        Ok(Self {
            instance,
            surface,
            state,
            size: [0; 2],
        })
    }

    fn configure(&self) {
        let [width, height] = self.size;
        let usual = (self.surface).get_default_config(&self.state.adapter, width, height);
        if let Some(usual) = usual {
            let choices = hosted::graphics().surface;
            let config = wgpu::SurfaceConfiguration {
                format: self.state.target_format,
                present_mode: choices.present_mode,
                desired_maximum_frame_latency: (choices.desired_maximum_frame_latency)
                    .unwrap_or(usual.desired_maximum_frame_latency),
                view_formats: vec![self.state.target_format],
                ..usual
            };
            self.surface.configure(&self.state.device, &config);
        }
    }

    /// Draws a frame. Returns whether it has to be drawn once more.
    fn show(
        &mut self,
        window: &WindowContext,
        size: [u32; 2],
        scale: f32,
        shapes: &[egui::ClippedPrimitive],
        textures: &egui::TexturesDelta,
    ) -> Result<bool, HandlerError> {
        let RenderState {
            device,
            queue,
            renderer,
            ..
        } = &self.state;
        let mut encoder = device.create_command_encoder(&Default::default());
        let screen = ScreenDescriptor {
            size_in_pixels: size,
            pixels_per_point: scale,
        };
        let mut commands = {
            let mut renderer = renderer.write();
            for (id, deltas) in &textures.set {
                for delta in deltas {
                    renderer.update_texture(device, queue, *id, delta);
                }
            }
            renderer.update_buffers(device, queue, &mut encoder, shapes, &screen)
        };
        if self.size != size {
            self.size = size;
            self.configure();
        }
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame)
            | wgpu::CurrentSurfaceTexture::Suboptimal(frame) => Some(frame),
            wgpu::CurrentSurfaceTexture::Lost => {
                self.surface = (self.instance).create_surface(window.platform_handle())?;
                self.configure();
                None
            }
            wgpu::CurrentSurfaceTexture::Occluded => None,
            _ => {
                self.configure();
                None
            }
        };
        if let Some(frame) = &frame {
            let view = frame.texture.create_view(&Default::default());
            let [r, g, b, a] = style::BACKDROP.to_normalized_gamma_f32().map(f64::from);
            let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color { r, g, b, a }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            (renderer.read()).render(&mut pass.forget_lifetime(), shapes, &screen);
        }
        for id in &textures.free {
            renderer.write().free_texture(id);
        }
        commands.push(encoder.finish());
        queue.submit(commands);
        let again = frame.is_none();
        if let Some(frame) = frame {
            queue.present(frame);
        }
        Ok(again)
    }
}

struct Contents {
    // Goes first, while there still are graphics for what it has painting.
    interface: Interface,
    canvas: Canvas,
    clipboard: Option<arboard::Clipboard>,
}

/// Everything in an open window.
pub struct BoardWindow {
    contents: RefCell<Contents>,
    input: RefCell<Input>,
    egui: egui::Context,
    window: WindowContext,
    project: Arc<Project>,
    extent: Arc<Mutex<Extent>>,
    host: GuiContext,
    cursor: Cell<CursorIcon>,
    start: Instant,
    /// Set by the first frame, which comes by itself when the window appears. Under X11,
    /// nothing may ask for one before: `baseview` only listens for the answer once the window
    /// is there, and having missed it, it would wait for it forever.
    has_drawn: Arc<AtomicBool>,
}

impl BoardWindow {
    pub(crate) fn new(
        window: WindowContext,
        project: Arc<Project>,
        extent: Arc<Mutex<Extent>>,
        host: GuiContext,
    ) -> Result<Self, HandlerError> {
        let canvas = Canvas::new(&window)?;
        let egui = egui::Context::default();
        let waker = window.waker();
        let has_drawn = Arc::new(AtomicBool::new(!cfg!(target_os = "linux")));
        let may_ask = has_drawn.clone();
        egui.set_request_repaint_callback(move |info| {
            if may_ask.load(Ordering::Relaxed) {
                waker.request_redraw_after(info.delay);
            }
        });
        let interface = Interface::new(&egui, &canvas.state, project.rig.clone());
        let mut input = Input::default();
        let limits = canvas.state.device.limits();
        input.raw.max_texture_side = Some(limits.max_texture_dimension_2d as usize);
        let this = Self {
            contents: RefCell::new(Contents {
                interface,
                canvas,
                clipboard: arboard::Clipboard::new().ok(),
            }),
            input: RefCell::new(input),
            egui,
            project,
            extent,
            host,
            cursor: Cell::new(CursorIcon::Default),
            start: Instant::now(),
            has_drawn,
            window,
        };
        this.note_size(this.window.size());
        Ok(this)
    }

    fn note_size(&self, size: WindowSize) {
        let mut extent = self.extent.lock().unwrap_or_else(PoisonError::into_inner);
        extent.size = size;
    }

    fn request_redraw(&self) {
        if self.has_drawn.load(Ordering::Relaxed) {
            self.window.request_redraw();
        }
    }

    fn scale(&self) -> f32 {
        self.window.scale_factor() as f32 * self.egui.zoom_factor()
    }

    /// Tells the host that its project has changed.
    fn report_change(&self) {
        let count = &self.project.changes;
        let setter = self.host.param_setter();
        setter.begin_set_parameter(count);
        setter.set_parameter(count, (count.value() + 1) % CHANGES);
        setter.end_set_parameter(count);
    }

    fn obey(&self, contents: &mut Contents, commands: Vec<OutputCommand>) {
        for command in commands {
            match command {
                OutputCommand::CopyText(text) => {
                    if let Some(clipboard) = &mut contents.clipboard {
                        // There is nobody to tell.
                        let _ = clipboard.set_text(text);
                    }
                }
                OutputCommand::OpenUrl(link) => {
                    let _ = webbrowser::open(&link.url);
                }
                _ => {}
            }
        }
    }
}

impl WindowHandler for BoardWindow {
    fn draw(&self) -> Result<(), HandlerError> {
        self.has_drawn.store(true, Ordering::Relaxed);
        let size = self.window.size();
        let pixels = [size.physical.width, size.physical.height];
        if pixels.contains(&0) {
            return Ok(());
        }
        let scale = self.scale();
        let raw = {
            let mut input = self.input.borrow_mut();
            let [width, height] = pixels.map(|side| side as f32 / scale);
            let area = Rect::from_min_size(pos2(0.0, 0.0), vec2(width, height));
            input.raw.screen_rect = Some(area);
            input.raw.time = Some(self.start.elapsed().as_secs_f64());
            let viewport = input.raw.viewports.entry(ViewportId::ROOT).or_default();
            viewport.native_pixels_per_point = Some(size.scale_factor as f32);
            viewport.inner_rect = Some(area);
            input.raw.take()
        };
        let mut contents = self.contents.borrow_mut();
        let mut changed = false;
        let output = self
            .egui
            .run_ui(raw, |ui| changed |= contents.interface.ui(ui));
        let shapes = self.egui.tessellate(output.shapes, output.pixels_per_point);
        let textures = &output.textures_delta;
        let again = (contents.canvas).show(&self.window, pixels, scale, &shapes, textures)?;
        if again {
            self.window.request_redraw();
        }
        self.obey(&mut contents, output.platform_output.commands);
        if let Some(dialog) = contents.interface.take_dialog() {
            (contents.interface).show_dialog(&self.egui, dialog, &self.window);
        }
        drop(contents);
        let cursor = output.platform_output.cursor_icon;
        if self.cursor.replace(cursor) != cursor {
            self.window.set_mouse_cursor(pointer(cursor))?;
        }
        if changed {
            // Only now that nothing is borrowed: the host may ask for the chain at once.
            self.report_change();
        }
        Ok(())
    }

    fn resized(&self, size: WindowSize) -> Result<(), HandlerError> {
        self.note_size(size);
        self.request_redraw();
        Ok(())
    }

    fn on_event(&self, event: Event) -> EventStatus {
        let mut input = self.input.borrow_mut();
        let status = match &event {
            Event::Mouse(mouse) => {
                if matches!(mouse, MouseEvent::ButtonPressed { .. }) && !self.window.has_focus() {
                    // Without the keyboard, the rest still works.
                    let _ = self.window.focus();
                }
                if !input.mouse(mouse, self.scale()) {
                    return EventStatus::Ignored;
                }
                match mouse {
                    MouseEvent::DragEntered { .. }
                    | MouseEvent::DragMoved { .. }
                    | MouseEvent::DragDropped { .. } => {
                        EventStatus::AcceptDrop(baseview::DropEffect::Copy)
                    }
                    _ => EventStatus::Captured,
                }
            }
            Event::Keyboard(keyboard) => {
                let paste = || {
                    let mut contents = self.contents.borrow_mut();
                    contents.clipboard.as_mut()?.get_text().ok()
                };
                let typing = self.egui.text_edit_focused();
                let is_space = keyboard.key == keyboard_types::Key::Character(" ".to_owned());
                if is_space && !typing {
                    // It starts and stops the host.
                    return EventStatus::Ignored;
                }
                let key = input.keyboard(keyboard, paste);
                let modifiers = input.modifiers;
                let is_ours = key.is_some_and(|key| {
                    key == egui::Key::Tab || keys::command(key, modifiers).is_some()
                });
                if typing || is_ours {
                    EventStatus::Captured
                } else {
                    EventStatus::Ignored
                }
            }
            Event::Window(WindowEvent::Focused) => {
                input.focus(true);
                EventStatus::Captured
            }
            Event::Window(WindowEvent::Unfocused) => {
                input.focus(false);
                EventStatus::Captured
            }
            _ => return EventStatus::Ignored,
        };
        self.request_redraw();
        status
    }
}

fn pointer(icon: CursorIcon) -> MouseCursor {
    match icon {
        CursorIcon::None => MouseCursor::Hidden,
        CursorIcon::PointingHand | CursorIcon::Grab => MouseCursor::Hand,
        CursorIcon::Grabbing => MouseCursor::HandGrabbing,
        CursorIcon::Text => MouseCursor::Text,
        CursorIcon::Move => MouseCursor::Move,
        CursorIcon::AllScroll => MouseCursor::AllScroll,
        CursorIcon::NoDrop | CursorIcon::NotAllowed => MouseCursor::NotAllowed,
        CursorIcon::ResizeHorizontal | CursorIcon::ResizeColumn => MouseCursor::EwResize,
        CursorIcon::ResizeVertical | CursorIcon::ResizeRow => MouseCursor::NsResize,
        _ => MouseCursor::Default,
    }
}
