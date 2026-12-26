//! Turns window events into board input.

use eframe::egui::{Event, Key, MouseWheelUnit, PointerButton, Pos2};
use glam::Vec2;

use crate::motion::Input;

/// Longest time between the presses of a double-click.
const DOUBLE_CLICK_SECONDS: f64 = 0.4;
/// Furthest the pointer may wander between them, in points.
const DOUBLE_CLICK_DISTANCE: f32 = 6.0;
/// Zoom per wheel notch.
const ZOOM_NOTCH: f32 = 1.15;
/// Touchpad travel that counts as one wheel notch, in points.
const POINTS_PER_NOTCH: f32 = 50.0;

/// Something that happened to the board.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BoardEvent {
    /// Input for the gear.
    Input(Input),
    /// The wheel turned over the board. Whether that turns a knob or scrolls
    /// depends on what is under the pointer.
    Wheel {
        /// Wheel notches, positive away from the player.
        notches: f32,
        /// The same, split into sideways and up.
        scroll: Vec2,
        /// Whether the movement is already smooth, as from a touchpad.
        smooth: bool,
    },
    /// The wheel turned with the shortcut modifier held, or two fingers pinched.
    Zoom {
        /// How much larger things should get.
        factor: f32,
        /// Where the pointer is in the window, in points.
        at: Pos2,
        /// Whether the movement is already smooth.
        smooth: bool,
    },
}

/// Pointer state that outlives a frame.
#[derive(Debug, Default)]
pub struct Pointer {
    position: Option<Pos2>,
    /// Whether the board owns the pointer because the button went down on it.
    held: bool,
    over: bool,
    /// Whether the board was last told a position.
    told: bool,
    fine: bool,
    last_press: Option<(f64, Pos2)>,
}

impl Pointer {
    /// Where the pointer was last seen, in points.
    #[must_use]
    pub fn position(&self) -> Option<Pos2> {
        self.position
    }

    /// Whether the board is receiving the pointer.
    #[must_use]
    pub fn on_board(&self) -> bool {
        self.held || self.over
    }

    /// Whether the button is held on the board.
    #[must_use]
    pub fn held(&self) -> bool {
        self.held
    }

    /// Translates one frame's events in order. `is_board` tells whether a point
    /// belongs to the board rather than to something in front of it, and
    /// `to_board` converts points to millimetres.
    pub fn translate(
        &mut self,
        events: &[Event],
        time: f64,
        fine: bool,
        is_board: impl Fn(Pos2) -> bool,
        to_board: impl Fn(Pos2) -> Vec2,
        out: &mut Vec<BoardEvent>,
    ) {
        if fine != self.fine {
            self.fine = fine;
            out.push(BoardEvent::Input(Input::Fine(fine)));
        }
        // Something may have opened or closed under a pointer at rest.
        if !self.held && self.over != self.position.is_some_and(&is_board) {
            self.hover(&is_board, &to_board, out);
        }
        for event in events {
            match event {
                Event::PointerMoved(position) => {
                    self.position = Some(*position);
                    self.hover(&is_board, &to_board, out);
                }
                Event::PointerGone if !self.held => {
                    self.position = None;
                    self.hover(&is_board, &to_board, out);
                }
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    ..
                } => {
                    self.position = Some(*pos);
                    if is_board(*pos) {
                        self.over = true;
                        self.told = true;
                        self.held = true;
                        let double = self.last_press.is_some_and(|(at, place)| {
                            time - at <= DOUBLE_CLICK_SECONDS
                                && place.distance(*pos) <= DOUBLE_CLICK_DISTANCE
                        });
                        if double {
                            self.last_press = None;
                            out.push(BoardEvent::Input(Input::DoubleClicked(to_board(*pos))));
                        } else {
                            self.last_press = Some((time, *pos));
                            out.push(BoardEvent::Input(Input::Pressed(to_board(*pos))));
                        }
                    } else {
                        self.last_press = None;
                    }
                }
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: false,
                    ..
                } if self.held => {
                    self.position = Some(*pos);
                    self.held = false;
                    out.push(BoardEvent::Input(Input::Released));
                    self.hover(&is_board, &to_board, out);
                }
                Event::Key {
                    key: Key::Escape,
                    pressed: true,
                    ..
                }
                | Event::WindowFocused(false)
                    if self.held =>
                {
                    self.held = false;
                    self.last_press = None;
                    out.push(BoardEvent::Input(Input::Cancel));
                }
                Event::Zoom(factor) if self.over => {
                    if let Some(at) = self.position {
                        out.push(BoardEvent::Zoom {
                            factor: *factor,
                            at,
                            smooth: true,
                        });
                    }
                }
                Event::MouseWheel {
                    unit,
                    delta,
                    modifiers,
                    ..
                } if self.over => {
                    // Shift, used for fine adjustment, makes some systems
                    // report sideways movement.
                    let amount = if delta.y == 0.0 { delta.x } else { delta.y };
                    let unit_size = match unit {
                        MouseWheelUnit::Point => POINTS_PER_NOTCH,
                        MouseWheelUnit::Line | MouseWheelUnit::Page => 1.0,
                    };
                    let smooth = *unit == MouseWheelUnit::Point;
                    if modifiers.command {
                        if let Some(at) = self.position.filter(|_| amount != 0.0) {
                            out.push(BoardEvent::Zoom {
                                factor: ZOOM_NOTCH.powf(amount / unit_size),
                                at,
                                smooth,
                            });
                        }
                        continue;
                    }
                    let sideways = modifiers.shift && delta.x == 0.0;
                    let scroll = if sideways {
                        Vec2::new(delta.y, 0.0)
                    } else {
                        Vec2::new(delta.x, delta.y)
                    };
                    if amount != 0.0 {
                        out.push(BoardEvent::Wheel {
                            notches: amount / unit_size,
                            scroll: scroll / unit_size,
                            smooth,
                        });
                    }
                }
                _ => {}
            }
        }
    }

    fn hover(
        &mut self,
        is_board: &impl Fn(Pos2) -> bool,
        to_board: &impl Fn(Pos2) -> Vec2,
        out: &mut Vec<BoardEvent>,
    ) {
        self.over = self.position.is_some_and(is_board);
        match self.position {
            Some(position) if self.held || self.over => {
                self.told = true;
                out.push(BoardEvent::Input(Input::Moved(Some(to_board(position)))));
            }
            _ if self.told => {
                self.told = false;
                out.push(BoardEvent::Input(Input::Moved(None)));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Modifiers, MouseWheelSource, TouchPhase, pos2, vec2};

    use super::*;

    /// A board right of x = 100, at two points per millimetre.
    fn run(pointer: &mut Pointer, time: f64, events: &[Event]) -> Vec<BoardEvent> {
        let mut out = Vec::new();
        let to_board = |p: Pos2| Vec2::new(p.x - 100.0, p.y) / 2.0;
        pointer.translate(events, time, false, |p| p.x >= 100.0, to_board, &mut out);
        out
    }

    fn button(x: f32, pressed: bool) -> Event {
        Event::PointerButton {
            pos: pos2(x, 10.0),
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        }
    }

    fn moved(x: f32) -> Event {
        Event::PointerMoved(pos2(x, 10.0))
    }

    fn input(input: Input) -> BoardEvent {
        BoardEvent::Input(input)
    }

    #[test]
    fn a_drag_keeps_the_pointer_until_release_even_outside_the_board() {
        let mut pointer = Pointer::default();
        let events = [moved(120.0), button(120.0, true), moved(40.0)];
        assert_eq!(
            run(&mut pointer, 0.0, &events),
            [
                input(Input::Moved(Some(Vec2::new(10.0, 5.0)))),
                input(Input::Pressed(Vec2::new(10.0, 5.0))),
                input(Input::Moved(Some(Vec2::new(-30.0, 5.0)))),
            ]
        );
        assert_eq!(run(&mut pointer, 0.1, &[Event::PointerGone]), []);
        assert_eq!(
            run(&mut pointer, 0.2, &[button(40.0, false), moved(30.0)]),
            [input(Input::Released), input(Input::Moved(None))]
        );
    }

    #[test]
    fn presses_on_the_chrome_never_reach_the_board() {
        let mut pointer = Pointer::default();
        let events = [moved(50.0), button(50.0, true), button(50.0, false)];
        assert_eq!(run(&mut pointer, 0.0, &events), []);
        // Nor does a drag that starts there and ends on the board.
        let events = [button(50.0, true), moved(150.0), button(150.0, false)];
        assert_eq!(
            run(&mut pointer, 1.0, &events),
            [input(Input::Moved(Some(Vec2::new(25.0, 5.0))))]
        );
    }

    #[test]
    fn a_press_and_release_in_one_frame_both_arrive() {
        let mut pointer = Pointer::default();
        let events = [button(120.0, true), button(120.0, false)];
        let out = run(&mut pointer, 0.0, &events);
        assert_eq!(out[0], input(Input::Pressed(Vec2::new(10.0, 5.0))));
        assert_eq!(out[1], input(Input::Released));
    }

    #[test]
    fn double_clicks_need_two_quick_presses_in_one_place() {
        let is_double = |second: f32, delay: f64| {
            let mut pointer = Pointer::default();
            run(
                &mut pointer,
                5.0,
                &[button(120.0, true), button(120.0, false)],
            );
            let out = run(&mut pointer, 5.0 + delay, &[button(second, true)]);
            matches!(out[0], BoardEvent::Input(Input::DoubleClicked(_)))
        };
        assert!(is_double(122.0, 0.2));
        assert!(!is_double(122.0, 0.6));
        assert!(!is_double(140.0, 0.2));
    }

    #[test]
    fn escape_and_losing_the_window_cancel_a_drag_once() {
        let escape = Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        for event in [escape, Event::WindowFocused(false)] {
            let mut pointer = Pointer::default();
            assert_eq!(run(&mut pointer, 0.0, std::slice::from_ref(&event)), []);
            run(&mut pointer, 0.0, &[button(120.0, true)]);
            let out = run(&mut pointer, 0.0, &[event, button(120.0, false)]);
            assert_eq!(out, [input(Input::Cancel)]);
        }
    }

    #[test]
    fn wheels_and_touchpads_use_the_same_unit() {
        let wheel = |unit, y| Event::MouseWheel {
            unit,
            delta: vec2(0.0, y),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        };
        let mut pointer = Pointer::default();
        assert_eq!(
            run(&mut pointer, 0.0, &[wheel(MouseWheelUnit::Line, 1.0)]),
            []
        );
        let events = [
            moved(120.0),
            wheel(MouseWheelUnit::Line, 1.0),
            wheel(MouseWheelUnit::Point, -50.0),
        ];
        let out = run(&mut pointer, 0.0, &events);
        let expect = |notches, smooth| BoardEvent::Wheel {
            notches,
            scroll: Vec2::new(0.0, notches),
            smooth,
        };
        assert_eq!(out[1..], [expect(1.0, false), expect(-1.0, true)]);
    }

    #[test]
    fn the_wheel_zooms_with_the_shortcut_modifier_and_so_does_a_pinch() {
        let wheel = |unit, delta| Event::MouseWheel {
            unit,
            delta: vec2(0.0, delta),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Wheel,
            modifiers: Modifiers::COMMAND,
        };
        let mut pointer = Pointer::default();
        assert_eq!(run(&mut pointer, 0.0, &[Event::Zoom(1.2)]), []);
        let events = [
            moved(120.0),
            wheel(MouseWheelUnit::Line, 1.0),
            wheel(MouseWheelUnit::Point, -50.0),
            Event::Zoom(1.2),
        ];
        let out = run(&mut pointer, 0.0, &events);
        let zoom = |factor, smooth| BoardEvent::Zoom {
            factor,
            at: pos2(120.0, 10.0),
            smooth,
        };
        let expected = [
            zoom(ZOOM_NOTCH, false),
            zoom(1.0 / ZOOM_NOTCH, true),
            zoom(1.2, true),
        ];
        assert_eq!(out[1..], expected);
    }

    #[test]
    fn fine_is_sent_only_when_it_changes() {
        let mut pointer = Pointer::default();
        let mut out = Vec::new();
        for fine in [false, true, true, false] {
            pointer.translate(&[], 0.0, fine, |_| true, |_| Vec2::ZERO, &mut out);
        }
        assert_eq!(out, [input(Input::Fine(true)), input(Input::Fine(false))]);
    }
}
