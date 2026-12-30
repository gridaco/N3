//! What hands do over the picture: with a mouse, or with fingers on a trackpad.

use egui::{
    Event, Key, MouseWheelSource, MouseWheelUnit, PointerButton, Pos2, RawInput, Response, Vec2,
};

/// One movement. Places and lengths are in points, as on the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Motion {
    /// Turns the scene, like something on a table that is dragged by this much.
    Turn(Vec2),
    /// A trackpad twist around the viewing direction.
    Roll(f32),
    /// Moves the scene sideways, from one place to another.
    Slide { from: Pos2, to: Pos2 },
    /// Makes the scene this many times as large around a place.
    Closer { times: f32, at: Pos2 },
}

/// Follows hands from one frame to the next.
///
/// | | Turn | Slide | Closer |
/// | --- | --- | --- | --- |
/// | Mouse | left or right button | middle button, or Space and left button | wheel |
/// | Trackpad | two fingers | Shift and two fingers | pinch, or Command and two fingers |
///
/// When the fingers leave the trackpad, the picture stands still at once. The system would
/// let it roll on, but a picture that stands still gets sharp.
#[derive(Debug, Default)]
pub struct Hands {
    drag: Option<Drag>,
    pub box_tool: bool,
    pub marquee: Option<Marquee>,
    add: bool,
    pub scroll_zooms: bool,
    /// When fingers or a wheel did the last thing, in seconds.
    last: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Drag {
    Turn,
    Slide,
    Space,
    Option,
    Select,
    Consumed,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Marquee {
    pub rect: egui::Rect,
    pub add: bool,
}

/// What happened since the last frame.
#[derive(Debug, Default, PartialEq)]
pub struct Moved {
    pub motions: Vec<Motion>,
    pub consumed: bool,
    pub add: bool,
    pub selected: Option<Marquee>,
    /// Where a new movement began that depends on what is under the pointer.
    pub begins_at: Option<Pos2>,
}

/// After this many seconds without a movement, the next one is a new one.
const PAUSE: f64 = 0.25;

/// How many times as large one step of a wheel makes the scene.
const WHEEL_STEP: f32 = 1.15;

/// How far fingers move to make the scene as large as `exp(1)` times, with Command.
const FINGERS_FOR_CLOSER: f32 = 200.0;

/// egui hit-tests at the final pointer position in each pass. A busy
/// picture can receive a whole drag at once. Give the press its own hit
/// test and let widgets see the last motion before they see the release.
/// Ordinary movement needs just one pass, however many samples arrive.
pub(crate) fn before_button_change(input: &mut RawInput) -> Option<RawInput> {
    let mut moved = false;
    for (index, event) in input.events.iter().enumerate() {
        let end = match event {
            Event::PointerMoved(_) => {
                moved = true;
                continue;
            }
            Event::PointerButton { pressed: false, .. } if moved => index,
            Event::PointerButton { .. } => index + 1,
            _ => continue,
        };
        if end < input.events.len() {
            let mut first = input.take();
            input.events = first.events.split_off(end);
            return Some(first);
        }
    }
    None
}

impl Hands {
    pub fn reset(&mut self) {
        self.drag = None;
        self.last = None;
        self.marquee = None;
    }

    pub fn boxing(&self) -> bool {
        self.drag == Some(Drag::Select)
    }

    /// Enter and Escape own the release too, even outside the picture.
    pub fn end_box(&mut self) -> Option<Marquee> {
        self.drag = Some(Drag::Consumed);
        self.marquee.take()
    }

    pub fn engaged(&self) -> bool {
        self.drag.is_some()
    }

    pub fn moved(&mut self, picture: &Response, planar: bool) -> Moved {
        let mut moved = Moved::default();
        if !picture.ctx.input(|input| input.focused) {
            self.reset();
            return moved;
        }
        self.drag(picture, &mut moved);
        if self.drag.is_none()
            && picture.hovered()
            && let Some(at) = picture.hover_pos()
        {
            self.scroll(picture, at, planar, &mut moved);
        }
        moved
    }

    fn drag(&mut self, picture: &Response, moved: &mut Moved) {
        use PointerButton::{Middle, Primary, Secondary};
        let (space, option, pressed, origin, down) = picture.ctx.input(|i| {
            (
                i.key_down(Key::Space),
                i.modifiers.alt,
                [Primary, Secondary, Middle]
                    .into_iter()
                    .find(|&b| i.pointer.button_pressed(b)),
                i.pointer.press_origin(),
                i.pointer.any_down(),
            )
        });
        // Sample the tool at press, before egui has decided between a click and a drag.
        if self.drag.is_none()
            && let Some(button) = pressed
            && (picture.is_pointer_button_down_on()
                || picture.clicked()
                || picture.secondary_clicked())
        {
            self.add = picture.ctx.input(|i| i.modifiers.shift);
            self.drag = Some(match button {
                Middle => Drag::Slide,
                Primary if space => Drag::Space,
                Primary if option => Drag::Option,
                Primary if self.box_tool => Drag::Select,
                _ => Drag::Turn,
            });
        }
        if (self.drag == Some(Drag::Space) && !space)
            || (self.drag == Some(Drag::Option) && !option)
        {
            self.drag = Some(Drag::Consumed);
        }
        moved.add = self.add;
        moved.consumed = matches!(self.drag, Some(Drag::Space | Drag::Option | Drag::Consumed));
        if picture.hovered() && (space || option) {
            picture.ctx.set_cursor_icon(egui::CursorIcon::Grab);
        }
        if picture.hovered() && self.box_tool && !space && !option {
            picture.ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        if self.drag == Some(Drag::Select) {
            if (picture.dragged() || picture.drag_stopped())
                && let Some(to) = picture.interact_pointer_pos()
                && let Some(from) = origin
            {
                self.marquee = Some(Marquee {
                    rect: egui::Rect::from_two_pos(from, to).intersect(picture.rect),
                    add: self.add,
                });
            }
            if !down || picture.drag_stopped() {
                moved.selected = self.marquee.take();
                self.drag = None;
            }
            return;
        }
        if picture.dragged()
            && self.drag != Some(Drag::Consumed)
            && let Some(to) = picture.interact_pointer_pos()
        {
            picture.ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
            let from = if picture.drag_started() {
                origin.unwrap_or(to)
            } else {
                to - picture.drag_delta()
            };
            if from != to {
                match self.drag {
                    Some(Drag::Turn | Drag::Option) => moved.motions.push(Motion::Turn(to - from)),
                    Some(Drag::Slide | Drag::Space) => {
                        if picture.drag_started() {
                            moved.begins_at = Some(from);
                        }
                        moved.motions.push(Motion::Slide { from, to });
                    }
                    _ => {}
                }
            }
        }
        if !down || picture.drag_stopped() {
            self.drag = None;
        }
    }

    fn scroll(&mut self, picture: &Response, at: Pos2, planar: bool, moved: &mut Moved) {
        let (events, now) = picture
            .ctx
            .input(|input| (input.events.clone(), input.time));
        for event in events {
            let motion = match event {
                Event::Rotate(angle) if !planar => Motion::Roll(angle),
                Event::Zoom(times) if times.is_finite() && times > 0. => {
                    Motion::Closer { times, at }
                }
                Event::MouseWheel {
                    source: MouseWheelSource::Momentum,
                    ..
                } => continue,
                Event::MouseWheel { delta, .. } if delta == Vec2::ZERO => continue,
                Event::MouseWheel {
                    unit,
                    delta,
                    modifiers,
                    ..
                } if modifiers.shift => {
                    // Match the host's normal scroll distance even when the
                    // mouse reports discrete steps instead of points.
                    let points = match unit {
                        MouseWheelUnit::Point => 1.,
                        MouseWheelUnit::Line => {
                            picture.ctx.options(|o| o.input_options.line_scroll_speed)
                        }
                        MouseWheelUnit::Page => picture.rect.height(),
                    };
                    Motion::Slide {
                        from: at,
                        to: at + delta * points,
                    }
                }
                Event::MouseWheel {
                    unit: MouseWheelUnit::Point,
                    delta,
                    modifiers,
                    source,
                    ..
                } => {
                    if modifiers.command
                        || source == MouseWheelSource::Wheel
                        || (self.scroll_zooms && !planar)
                    {
                        let times = (delta.y / FINGERS_FOR_CLOSER).exp();
                        Motion::Closer { times, at }
                    } else if planar {
                        let (from, to) = (at, at + delta);
                        Motion::Slide { from, to }
                    } else {
                        Motion::Turn(delta)
                    }
                }
                Event::MouseWheel { delta, .. } => Motion::Closer {
                    times: WHEEL_STEP.powf(delta.x + delta.y),
                    at,
                },
                _ => continue,
            };
            let is_new = self.last.is_none_or(|last| now - last > PAUSE);
            if is_new && !matches!(motion, Motion::Turn(_) | Motion::Roll(_)) {
                moved.begins_at = Some(at);
            }
            self.last = Some(now);
            moved.motions.push(motion);
        }
    }
}

#[cfg(test)]
mod tests {
    use egui::{Modifiers, RawInput, Rect, Sense, TouchPhase, pos2, vec2};

    use super::*;

    /// A window that only has a picture.
    struct Window {
        context: egui::Context,
        hands: Hands,
        time: f64,
    }

    impl Window {
        fn new() -> Self {
            let mut window = Self {
                context: egui::Context::default(),
                hands: Hands::default(),
                time: 0.0,
            };
            // Interface libraries need to see something once before they know where it is.
            window.frame(Modifiers::NONE, [Event::PointerMoved(pos2(50.0, 50.0))]);
            window
        }

        fn frame<const N: usize>(&mut self, modifiers: Modifiers, events: [Event; N]) -> Moved {
            self.time += 1.0 / 60.0;
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(200.0, 100.0))),
                time: Some(self.time),
                events: [&[Event::ModifiersChanged(modifiers)], &events[..]].concat(),
                ..Default::default()
            };
            let mut moved = Moved::default();
            let output = self.context.run_ui(input, |ui| {
                let picture = ui.allocate_rect(ui.max_rect(), Sense::click_and_drag());
                moved = self.hands.moved(&picture, false);
            });
            output.drop_without_applying_deltas();
            moved
        }

        fn fingers(&mut self, modifiers: Modifiers, source: MouseWheelSource) -> Moved {
            let event = Event::MouseWheel {
                unit: MouseWheelUnit::Point,
                delta: vec2(3.0, -5.0),
                phase: TouchPhase::Move,
                source,
                modifiers,
            };
            self.frame(modifiers, [event])
        }
    }

    /// Presses a button, moves by (30, 20) in two steps and lets go.
    fn drag(button: PointerButton, key: Option<Key>) -> (Vec<Motion>, Option<Pos2>) {
        let mut window = Window::new();
        let press = |pos, pressed| Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let key = key.map(|key| Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        if let Some(key) = key {
            window.frame(Modifiers::NONE, [key]);
        }
        let frames = [
            press(pos2(50.0, 50.0), true),
            Event::PointerMoved(pos2(60.0, 50.0)),
            Event::PointerMoved(pos2(80.0, 70.0)),
            press(pos2(80.0, 70.0), false),
        ];
        let frames = frames.map(|event| window.frame(Modifiers::NONE, [event]));
        let begins: Vec<_> = frames.iter().filter_map(|moved| moved.begins_at).collect();
        assert!(begins.len() < 2, "{begins:?}");
        let motions = frames.into_iter().flat_map(|moved| moved.motions).collect();
        (motions, begins.first().copied())
    }

    #[test]
    fn a_button_keeps_its_own_position_even_when_the_pointer_moves_again() {
        let start = pos2(50., 50.);
        let to = pos2(80., 71.);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let mut input = RawInput {
            events: vec![
                button(start, true),
                Event::PointerMoved(to),
                button(to, false),
                Event::PointerMoved(start),
            ],
            ..Default::default()
        };
        let mut window = Window::new();
        window.hands.box_tool = true;
        let mut selected = None;
        while let Some(part) = before_button_change(&mut input) {
            let [event] = part.events.try_into().unwrap();
            let moved = window.frame(Modifiers::NONE, [event]);
            if let Some(area) = moved.selected {
                assert!(selected.replace(area).is_none());
            }
        }
        assert_eq!(selected.unwrap().rect, Rect::from_two_pos(start, to));
        assert_eq!(input.events, [Event::PointerMoved(start)]);
        assert!(!window.hands.engaged());
    }

    #[test]
    fn a_mouse_turns_and_slides() {
        let turns = vec![
            Motion::Turn(vec2(10.0, 0.0)),
            Motion::Turn(vec2(20.0, 20.0)),
        ];
        for button in [PointerButton::Primary, PointerButton::Secondary] {
            assert_eq!(drag(button, None), (turns.clone(), None));
        }
        let [first, second, third] = [pos2(50.0, 50.0), pos2(60.0, 50.0), pos2(80.0, 70.0)];
        let slides = vec![
            Motion::Slide {
                from: first,
                to: second,
            },
            Motion::Slide {
                from: second,
                to: third,
            },
        ];
        for (button, key) in [
            (PointerButton::Middle, None),
            (PointerButton::Primary, Some(Key::Space)),
        ] {
            assert_eq!(drag(button, key), (slides.clone(), Some(first)));
        }
    }

    #[test]
    fn fingers_turn_slide_and_come_closer() {
        let mut window = Window::new();
        let at = pos2(50.0, 50.0);
        let trackpad = MouseWheelSource::Trackpad;
        let moved = window.fingers(Modifiers::NONE, trackpad);
        assert_eq!(moved.motions, [Motion::Turn(vec2(3.0, -5.0))]);
        assert_eq!(moved.begins_at, None);

        window.time += 1.0;
        let moved = window.fingers(Modifiers::SHIFT, trackpad);
        let to = pos2(53.0, 45.0);
        assert_eq!(moved.motions, [Motion::Slide { from: at, to }]);
        assert_eq!(moved.begins_at, Some(at));
        // The next movement goes on with the same one.
        assert_eq!(window.fingers(Modifiers::SHIFT, trackpad).begins_at, None);

        let moved = window.fingers(Modifiers::COMMAND, trackpad);
        let times = (-5.0f32 / 200.0).exp();
        assert_eq!(moved.motions, [Motion::Closer { times, at }]);

        let moved = window.frame(Modifiers::NONE, [Event::Zoom(1.1)]);
        assert_eq!(moved.motions, [Motion::Closer { times: 1.1, at }]);
    }

    #[test]
    fn nothing_rolls_on_after_the_fingers_left() {
        let mut window = Window::new();
        let moved = window.fingers(Modifiers::NONE, MouseWheelSource::Momentum);
        assert_eq!(moved, Moved::default());
    }

    #[test]
    fn a_wheel_comes_closer() {
        let mut window = Window::new();
        let step = Event::MouseWheel {
            unit: MouseWheelUnit::Line,
            delta: vec2(0.0, 1.0),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Unknown,
            modifiers: Modifiers::NONE,
        };
        let moved = window.frame(Modifiers::NONE, [step.clone(), step]);
        let at = pos2(50.0, 50.0);
        let closer = Motion::Closer {
            times: WHEEL_STEP,
            at,
        };
        assert_eq!(moved.motions, [closer; 2]);
        assert_eq!(moved.begins_at, Some(at));

        let shifted = Event::MouseWheel {
            unit: MouseWheelUnit::Line,
            delta: vec2(1., 0.),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Wheel,
            modifiers: Modifiers::SHIFT,
        };
        let moved = window.frame(Modifiers::SHIFT, [shifted]);
        let line = window
            .context
            .options(|o| o.input_options.line_scroll_speed);
        assert_eq!(
            moved.motions,
            [Motion::Slide {
                from: at,
                to: at + vec2(line, 0.)
            }]
        );
        let moved = window.fingers(Modifiers::NONE, MouseWheelSource::Wheel);
        assert!(matches!(moved.motions[..], [Motion::Closer { .. }]));
    }
}
