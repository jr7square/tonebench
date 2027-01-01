//! Turns what a window hears about into input for egui.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use baseview::{DropData, MouseEvent, ScrollDelta};
use egui::{Event, Key, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, TouchPhase, vec2};
use keyboard_types::{Code, KeyState, KeyboardEvent, NamedKey};

/// A file that was dropped on the window.
#[derive(Debug)]
struct OnDisk(PathBuf);

impl egui::DroppedFile for OnDisk {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        std::fs::read(&self.0).map_err(|error| error.to_string())
    }
}

/// Input that waits for the next frame.
#[derive(Default)]
pub struct Input {
    pub raw: egui::RawInput,
    pub modifiers: egui::Modifiers,
    pointer: Option<Pos2>,
    /// Keys that egui was told are down.
    held: Vec<Key>,
}

fn modifiers(from: keyboard_types::Modifiers) -> egui::Modifiers {
    let is_mac = cfg!(target_os = "macos");
    egui::Modifiers {
        alt: from.alt(),
        ctrl: from.ctrl(),
        shift: from.shift(),
        mac_cmd: is_mac && from.meta(),
        command: if is_mac { from.meta() } else { from.ctrl() },
    }
}

/// The key as egui calls it.
fn key(key: &keyboard_types::Key) -> Option<Key> {
    match key {
        keyboard_types::Key::Character(text) if text == " " => Some(Key::Space),
        keyboard_types::Key::Character(text) => {
            Key::from_name(text).or_else(|| Key::from_name(&text.to_uppercase()))
        }
        keyboard_types::Key::Named(NamedKey::Unidentified) => None,
        keyboard_types::Key::Named(name) => Key::from_name(&name.to_string()),
    }
}

impl Input {
    fn set_modifiers(&mut self, now: keyboard_types::Modifiers) {
        let now = modifiers(now);
        if self.modifiers != now {
            self.modifiers = now;
            self.raw.events.push(Event::ModifiersChanged(now));
        }
    }

    /// Takes in what the pointer does. `scale` is the number of pixels per point.
    /// Returns whether there is anything to show.
    pub fn mouse(&mut self, event: &MouseEvent, scale: f32) -> bool {
        let button = |button: &baseview::MouseButton| match button {
            baseview::MouseButton::Left => Some(PointerButton::Primary),
            baseview::MouseButton::Right => Some(PointerButton::Secondary),
            baseview::MouseButton::Middle => Some(PointerButton::Middle),
            _ => None,
        };
        let to_points = |position: &baseview::dpi::PhysicalPosition<f64>| {
            Pos2::new(position.x as f32, position.y as f32) / scale
        };
        match event {
            MouseEvent::CursorMoved {
                position,
                modifiers,
            } => {
                self.set_modifiers(*modifiers);
                let position = to_points(position);
                self.pointer = Some(position);
                self.raw.events.push(Event::PointerMoved(position));
            }
            MouseEvent::ButtonPressed {
                button: which,
                modifiers,
            }
            | MouseEvent::ButtonReleased {
                button: which,
                modifiers,
            } => {
                self.set_modifiers(*modifiers);
                if let (Some(pos), Some(button)) = (self.pointer, button(which)) {
                    self.raw.events.push(Event::PointerButton {
                        pos,
                        button,
                        pressed: matches!(event, MouseEvent::ButtonPressed { .. }),
                        modifiers: self.modifiers,
                    });
                }
            }
            MouseEvent::WheelScrolled { delta, modifiers } => {
                self.set_modifiers(*modifiers);
                let (unit, delta) = match *delta {
                    ScrollDelta::Lines { x, y } => (MouseWheelUnit::Line, vec2(x, y)),
                    ScrollDelta::Pixels { x, y } => (MouseWheelUnit::Point, vec2(x, y)),
                };
                self.raw.events.push(Event::MouseWheel {
                    unit,
                    delta,
                    phase: TouchPhase::Move,
                    modifiers: self.modifiers,
                    source: MouseWheelSource::Unknown,
                });
            }
            MouseEvent::CursorLeft => {
                self.pointer = None;
                self.raw.events.push(Event::PointerGone);
            }
            MouseEvent::DragEntered { position, data, .. }
            | MouseEvent::DragMoved { position, data, .. } => {
                self.raw
                    .events
                    .push(Event::PointerMoved(to_points(position)));
                self.raw.hovered_files = files(data)
                    .map(|path| egui::HoveredFile {
                        path: Some(path),
                        ..Default::default()
                    })
                    .collect();
            }
            MouseEvent::DragLeft => self.raw.hovered_files.clear(),
            MouseEvent::DragDropped { position, data, .. } => {
                self.raw
                    .events
                    .push(Event::PointerMoved(to_points(position)));
                self.raw.hovered_files.clear();
                self.raw.dropped_files = files(data)
                    .map(|path| Arc::new(OnDisk(path)) as Arc<dyn egui::DroppedFile + Send + Sync>)
                    .collect();
            }
            _ => return false,
        }
        true
    }

    /// Takes in a key. `paste` reads the clipboard. Returns the key as egui knows it.
    pub fn keyboard(
        &mut self,
        event: &KeyboardEvent,
        paste: impl FnOnce() -> Option<String>,
    ) -> Option<Key> {
        self.set_modifiers(event.modifiers);
        let modifiers = self.modifiers;
        let pressed = event.state == KeyState::Down;
        let key = key(&event.key);
        if let Some(key) = key {
            self.held.retain(|held| *held != key);
            if pressed {
                self.held.push(key);
            }
            self.raw.events.push(Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: event.repeat,
                modifiers,
            });
        }
        if !pressed {
            return key;
        }
        match event.code {
            Code::KeyX if modifiers.command => self.raw.events.push(Event::Cut),
            Code::KeyC if modifiers.command => self.raw.events.push(Event::Copy),
            Code::KeyV if modifiers.command => {
                self.raw.events.extend(paste().map(Event::Paste));
            }
            _ => {
                if let keyboard_types::Key::Character(text) = &event.key
                    && !modifiers.ctrl
                    && !modifiers.command
                    && !text.chars().any(char::is_control)
                {
                    self.raw.events.push(Event::Text(text.clone()));
                }
            }
        }
        key
    }

    /// Takes in whether the window has the keyboard. Without it, nobody says that a
    /// key was let go.
    pub fn focus(&mut self, focused: bool) {
        self.raw.focused = focused;
        self.raw.events.push(Event::WindowFocused(focused));
        if !focused {
            let modifiers = egui::Modifiers::NONE;
            for key in self.held.drain(..) {
                self.raw.events.push(Event::Key {
                    key,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                    modifiers,
                });
            }
            self.modifiers = modifiers;
        }
    }
}

fn files(data: &DropData) -> impl Iterator<Item = PathBuf> + use<> {
    let files = match data {
        DropData::Files(files) => files.clone(),
        _ => Vec::new(),
    };
    files.into_iter()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: keyboard_types::Key) -> KeyboardEvent {
        KeyboardEvent {
            state: KeyState::Down,
            key,
            ..Default::default()
        }
    }

    #[test]
    fn every_key_that_does_something_is_understood() {
        use keyboard_types::Key as From;
        let named = [
            (NamedKey::ArrowLeft, Key::ArrowLeft),
            (NamedKey::ArrowUp, Key::ArrowUp),
            (NamedKey::Escape, Key::Escape),
            (NamedKey::Enter, Key::Enter),
            (NamedKey::Tab, Key::Tab),
            (NamedKey::Backspace, Key::Backspace),
            (NamedKey::Delete, Key::Delete),
            (NamedKey::Home, Key::Home),
            (NamedKey::End, Key::End),
            (NamedKey::PageUp, Key::PageUp),
            (NamedKey::PageDown, Key::PageDown),
            (NamedKey::F1, Key::F1),
        ];
        for (from, to) in named {
            assert_eq!(key(&From::Named(from)), Some(to));
        }
        let typed = [
            ("a", Key::A),
            ("Z", Key::Z),
            ("0", Key::Num0),
            (" ", Key::Space),
            ("?", Key::Questionmark),
            ("+", Key::Plus),
            ("-", Key::Minus),
            ("=", Key::Equals),
        ];
        for (from, to) in typed {
            assert_eq!(key(&From::Character(from.to_owned())), Some(to), "{from}");
        }
    }

    #[test]
    fn no_key_stays_down_without_the_keyboard() {
        let mut input = Input::default();
        let up = keyboard_types::Key::Named(NamedKey::ArrowUp);
        input.keyboard(&press(up), || None);
        input.focus(false);
        let released = input.raw.events.iter().any(|event| {
            matches!(
                event,
                Event::Key {
                    key: Key::ArrowUp,
                    pressed: false,
                    ..
                }
            )
        });
        assert!(released);
    }
}
