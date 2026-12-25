//! Touch controls, as in the Half-Life, DOOM 3 and Jedi Knight iOS ports (the layout and its
//! numbers are in `p2touch`). Touches become the same events the keyboard and mouse produce, so the
//! player's own bindings decide what each control does:
//! - The move stick appears where the left thumb lands. It walks (holding the game's walk key), and
//!   runs once pushed onto the marker above it, or always with RUN on.
//! - A drag anywhere else looks, also one that starts on FIRE or the buttons round it.
//! - The game's own icons are buttons: weapon (tap: next, slide or hold: the
//!   weapon wheel, the world holding still), item (tap: use, hold: next
//!   one) and heart (tap: heal). What the game draws of them moves to the top row. They act on lifting; a drag from one looks instead.
//! - SAVE and LOAD: a tap opens the game's own page, a hold (a ring filling round them) quick saves
//!   or loads; sliding off cancels.
//! - MENU: a tap opens the game's menu, a hold its tray (CHEAT shown or not, EDIT, FADE, FPS, LOOK
//!   speed, RUN), which the same finger can slide onto.
//! - CHEAT: a hold switches the main cheat, a tap opens its menu (see `cheats`), the world holding
//!   still. A touch off the menu closes it and does nothing else.
//! - CAMERA: a tap takes a photo, a hold a selfie, a slide a burst or Action Freeze (see `camera`).
//! - During a scene only MENU is shown, and a tap skips it if the game allows that.
//! - While a menu is up a tap is a click at its position, and a drag the mouse with its button down.
//! On desktop there are no touches, so nothing here runs.

use std::collections::HashMap;

use bevy::input::touch::Touches;
use bevy::prelude::*;
use p2input::bevy_map::InputEvent;
use p2input::{Action as KeyAction, Key};
use p2touch::{Action, Aim, Button, ButtonsPanel, CheatMenu, EditBar, Gyro, Layout, Screen, Slider, Wheel};

use crate::camera::Slid;
use crate::cheats::{Gift, Switch};
use crate::wheel::Weapon;

/// The walk key's names in the game's bindings (`Shift=Walking`).
pub(crate) const WALK: [&str; 2] = ["Walking", "Button bRun"];
/// The stick's ways: the usual names of the game's bindings, then the axis they move, so a way is
/// found whatever its name is (see `Frontend::command_key`).
const FORWARD: [&str; 2] = ["MoveForward", "Axis aBaseY +"];
const BACK: [&str; 3] = ["MoveBackward", "MoveBack", "Axis aBaseY -"];
const LEFT: [&str; 2] = ["StrafeLeft", "Axis aStrafe -"];
const RIGHT: [&str; 2] = ["StrafeRight", "Axis aStrafe +"];
/// Looking up and down against across, as in the other ports (0.40 to 0.49).
const LOOK_Y: f32 = 0.82;
/// A menu press that stays this close (points) is a tap, further it drags.
const TAP_SLOP: f32 = 24.0;
/// The same for skipping a scene, and how short (s) it must be.
const SKIP_SLOP: f32 = 30.0;
const SKIP_TAP_SECS: f32 = 0.8;
/// How long a tap holds the skip key: a few frames, so the scene sees it.
const SKIP_SECS: f32 = 0.12;
/// A finger that moves this far (points) from one of the game's icons is looking, not tapping it.
const ICON_SLOP: f32 = 14.0;
/// Seconds a menu that MENU, SAVE or LOAD opened takes no touches, so a second tap on them picks
/// nothing there.
const GRACE_SECS: f32 = 0.4;
/// Seconds a message is up, its fading included.
const TOAST_SECS: f32 = 1.8;

#[derive(Clone, Copy, PartialEq)]
enum PanelPart {
    Opacity,
    MoveSize,
    /// Between them: nothing.
    Glass,
}

#[derive(Clone, Copy, PartialEq)]
enum Zone {
    MenuBack,
    Menu,
    Button(Action),
    Tray(Action),
    /// BUTTONS' panel.
    Panel(PanelPart),
    Stick,
    Look,
    /// Anywhere, during a scene that can be skipped.
    Skip,
    /// CONTINUE, over the main menu (see `resume`).
    Continue,
    /// Does nothing until it lifts.
    Dead,
}

/// The weapon wheel while it is open.
pub(crate) struct OpenWheel {
    pub serial: u32,
    pub weapons: Vec<Weapon>,
    pub geo: Wheel,
    /// The slice of the weapon in hand.
    pub current: Option<usize>,
    /// A tap picks (else the opening finger's slide does).
    pub tap_mode: bool,
    /// The finger that opened it by sliding.
    slide: Option<Slide>,
    /// The latest other finger, or the controller's stick (`PAD`).
    finger: Option<(u64, Aim)>,
    /// The controller's button opened it.
    pub pad: bool,
}

struct Slide {
    id: u64,
    start: Vec2,
    /// What its direction is measured from.
    origin: Vec2,
    /// It has pointed at something.
    armed: bool,
    aim: Aim,
}

impl OpenWheel {
    /// What is pointed at now.
    pub(crate) fn hot(&self) -> Aim {
        let aim = match (&self.slide, self.finger) {
            (Some(s), _) if s.armed => s.aim,
            (_, Some((_, aim))) => aim,
            _ => return Aim::None,
        };
        // Lifting off every slice cancels.
        if aim == Aim::None { Aim::Cancel } else { aim }
    }

    /// The opening finger's slide picks by its direction from where it went down, until it is on the
    /// wheel itself: then the slice under it. Back where it went down, nothing.
    fn slid(&mut self, p: Vec2) {
        let Some(s) = self.slide.as_mut() else { return };
        if !s.armed && p.distance(s.start) < p2touch::WHEEL_DEAD {
            return;
        }
        s.origin = p + (s.origin - p).clamp_length_max(p2touch::WHEEL_LEASH);
        if self.geo.covers(p.x, p.y) {
            s.armed = true;
            self.tap_mode = false;
            s.aim = self.geo.at(p.x, p.y, s.aim);
        } else if s.armed && p.distance(s.start) < p2touch::WHEEL_DEAD {
            s.origin = s.start;
            s.aim = Aim::None;
        } else if p.distance(s.origin) < p2touch::WHEEL_DEAD {
            s.aim = Aim::None;
        } else {
            s.armed = true;
            self.tap_mode = false;
            let d = p - s.origin;
            s.aim = self.geo.aim(d.x.atan2(-d.y).to_degrees(), s.aim);
        }
    }

    fn moved(&mut self, id: u64, p: Vec2) {
        if self.slide.as_ref().is_some_and(|s| s.id == id) {
            self.slid(p);
        } else if let Some((f, aim)) = self.finger.as_mut().filter(|f| f.0 == id) {
            let _ = f;
            *aim = self.geo.at(p.x, p.y, *aim);
        }
    }

    /// A finger lifted: what that picks, if it closes the wheel.
    fn lifted(&mut self, id: u64, p: Vec2) -> Option<Aim> {
        self.moved(id, p);
        if let Some(s) = self.slide.take_if(|s| s.id == id) {
            self.tap_mode = !s.armed;
            return s.armed.then_some(s.aim);
        }
        let (_, aim) = self.finger.take_if(|f| f.0 == id)?;
        // (a weapon without ammo: it stays open)
        (!matches!(aim, Aim::Slice(i) if !self.weapons[i].usable)).then_some(aim)
    }
}

struct Finger {
    zone: Zone,
    start: Vec2,
    last: Vec2,
    age: f32,
    /// A hold already acted (SAVE, LOAD, MENU's tray), or was cancelled by sliding off.
    done: bool,
    /// Keys it holds down.
    keys: Vec<Key>,
}

/// The stick while a thumb is on it.
#[derive(Clone, Copy)]
struct Stick {
    centre: Vec2,
    /// The thumb, from the centre (at most the stick's radius away).
    thumb: Vec2,
    /// How far above the centre the run marker is, if there is one.
    marker: Option<f32>,
    running: bool,
}

/// The editor's round buttons.
const ED_R: f32 = 22.0;
const RESET_SECS: f32 = 0.5;
const ED_BAR: [&str; EditBar::BUTTONS] = ["ALL", "HIDE", "RESET", "DONE"];

fn bar_pos(i: usize, s: &Screen) -> Vec2 {
    EditBar::new(s).button(i).into()
}

struct PendingTap {
    pos: (f32, f32),
    frame: u8,
}

/// A menu finger dragging: the button goes down where it started, a frame after the mouse is there,
/// and up when it lifts.
struct MenuDrag {
    id: u64,
    /// Where the finger is, or was when it lifted.
    last: Vec2,
    frame: u8,
    lifted: bool,
}

/// CHEAT's menu while it is open.
pub(crate) struct OpenCheats {
    pub geo: CheatMenu,
    /// The finger on a row, which acts when it lifts there.
    pub finger: Option<(u64, usize)>,
    /// How the last thing taken went, in place of the title.
    pub said: Option<String>,
}

/// What CHEAT asks of the game.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum CheatAsk {
    /// Held: the main cheat on or off.
    Main,
    /// The button was switched on in the tray: the main cheat on with it.
    On,
    Switch(Switch),
    /// The button was hidden: everything off.
    Off,
    Gift(Gift),
}

#[derive(Resource)]
pub(crate) struct TouchCtl {
    layout: Layout,
    /// The layout was changed (or read from the file): keep it, whatever the screen.
    custom: bool,
    pub(crate) screen: Screen,
    fingers: HashMap<u64, Finger>,
    /// Queued menu tap: moves mouse first, then presses on frame 1 and releases on frame 3
    /// (UWindow ignores Press+Release on the same frame).
    pending_tap: Option<PendingTap>,
    /// Layout editor on: touches move/resize controls instead of playing.
    edit: bool,
    selected: Option<Action>,
    /// The finger moving a button in the editor, and where it was last.
    drag: Option<(u64, Action, Vec2)>,
    /// The finger on the editor's SIZE.
    sizing: Option<u64>,
    /// RESET held: the finger, and for how long.
    reset: Option<(u64, f32)>,
    /// The button tapped last in the editor, and how long ago: again, and it goes back.
    tapped: Option<(Action, f32)>,
    /// MENU's tray is open.
    tray: bool,
    /// BUTTONS' panel is open under it.
    panel: bool,
    /// Keys tapped this frame: down for it, up at the next.
    taps: Vec<Key>,
    /// Keys the game was told are down. Every frame ends by making them the ones held by fingers
    /// (and tapped) at that moment, so none can stay down on its own.
    down: Vec<Key>,
    /// SAVE or LOAD was tapped: the menu is opening, to go to that page (and for how many frames).
    pub(crate) page: Option<(Action, u32)>,
    pub(crate) wheel: Option<OpenWheel>,
    /// The weapon icon was slid from or held (true): the finger and where it went down.
    want_wheel: Option<(u64, Vec2, bool)>,
    wheels: u32,
    /// The weapon picked on the wheel, to switch to.
    pub(crate) picked: Option<usize>,
    /// A scene is running that the game lets the player skip.
    pub(crate) can_skip: bool,
    /// Any scene has the camera: only MENU is shown.
    pub(crate) in_scene: bool,
    was_scene: bool,
    /// A level is loading: nothing is shown.
    pub(crate) hidden: bool,
    /// The app is going away: open the pause menu.
    pub(crate) leaving: bool,
    /// The game drew its icons lately (seconds since), so the buttons on them need no round.
    icons_ago: f32,
    /// The game controller.
    pub(crate) pad: crate::pad::Pad,
    pub(crate) cheat_menu: Option<OpenCheats>,
    /// CHEAT's list of days and levels.
    pub(crate) levels: crate::levels::Levels,
    pub(crate) resume: crate::resume::Offer,
    pub(crate) cheat_ask: Option<CheatAsk>,
    /// CONSOLE in CHEAT's menu was tapped (see `keyboard`).
    pub(crate) want_keys: bool,
    pub(crate) camera: crate::camera::Camera,
    pub(crate) keys: crate::keyboard::Keyboard,
    /// The cheats as they are, for drawing.
    pub(crate) cheat_on: bool,
    pub(crate) switches: Vec<Switch>,
    /// Seconds left of the burst as the main cheat goes on.
    pub(crate) burst: f32,
    menu_drag: Option<MenuDrag>,
    grace: f32,
    toast: Option<(String, f32)>,
    /// Seconds the skip key stays down.
    skipping: f32,
    stick: Option<Stick>,
    /// True while a menu owns the input: the overlay is hidden then.
    pub(crate) menu: bool,
    /// Show Back only in a submenu, never over the main menu.
    pub(crate) menu_back: bool,
    /// Seconds to the next look at the layout file, and its last modification time seen.
    reload_in: f32,
    mtime: Option<std::time::SystemTime>,
}

/// On mobile the layout lives in the app's files/Documents dir.
fn layout_path() -> Option<std::path::PathBuf> {
    #[cfg(target_os = "android")]
    {
        Some(std::path::PathBuf::from("/data/data/com.postal2.app/files/touch_layout.txt"))
    }
    #[cfg(target_os = "ios")]
    {
        std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join("Documents/touch_layout.txt"))
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        None
    }
}

#[cfg(target_os = "ios")]
unsafe extern "C" {
    /// left, right, top, bottom in points; as last read on the main thread.
    fn p2_ios_safe_area(out: *mut f32);
    fn p2_ios_buzz(kind: i32);
    fn p2_ios_build_stamp() -> *const std::ffi::c_char;
}

/// The window's safe area insets: left, right, top, bottom (points).
fn safe_area() -> [f32; 4] {
    #[allow(unused_mut)]
    let mut v = [0.0f32; 4];
    #[cfg(target_os = "ios")]
    unsafe {
        p2_ios_safe_area(v.as_mut_ptr());
    }
    v
}

/// A light tick (0) or a thump (1) under the finger.
pub(crate) fn buzz(_kind: i32) {
    #[cfg(target_os = "ios")]
    unsafe {
        p2_ios_buzz(_kind);
    }
}

impl TouchCtl {
    pub(crate) fn load() -> Self {
        TouchCtl {
            layout: Layout::default(),
            custom: false,
            screen: Screen::default(),
            fingers: HashMap::new(),
            pending_tap: None,
            edit: false,
            selected: None,
            drag: None,
            reset: None,
            sizing: None,
            tapped: None,
            tray: false,
            panel: false,
            taps: Vec::new(),
            down: Vec::new(),
            page: None,
            wheel: None,
            want_wheel: None,
            wheels: 0,
            picked: None,
            can_skip: false,
            in_scene: false,
            was_scene: false,
            hidden: false,
            leaving: false,
            icons_ago: 0.0,
            pad: Default::default(),
            cheat_menu: None,
            levels: Default::default(),
            resume: Default::default(),
            cheat_ask: None,
            want_keys: false,
            camera: Default::default(),
            keys: Default::default(),
            cheat_on: false,
            switches: Vec::new(),
            burst: 0.0,
            menu_drag: None,
            grace: 0.0,
            toast: None,
            skipping: 0.0,
            stick: None,
            menu: false,
            menu_back: false,
            reload_in: 0.0,
            mtime: None,
        }
    }

    /// Drops every finger; what they held is let go at the next frame (travel, reload, menus).
    pub(crate) fn release_all(&mut self) {
        self.fingers.clear();
        self.stick = None;
        self.drag = None;
        self.tray = false;
        self.wheel = None;
        self.want_wheel = None;
        self.cheat_menu = None;
        self.levels.close();
        self.camera.stop();
        self.keys.close();
    }

    /// The level goes away: also what was still to come of earlier taps.
    pub(crate) fn travel(&mut self) {
        self.pad.rest();
        self.stop_edit();
        self.release_all();
        self.keys.travel();
        self.hidden = true;
        // A menu tap or drag on its way: the mouse button goes up at the next frame.
        let tap = self.pending_tap.take().is_some_and(|t| t.frame >= 1);
        let drag = self.menu_drag.take().is_some_and(|d| d.frame >= 1);
        if (tap || drag) && !self.down.contains(&Key::LEFT_MOUSE) {
            self.down.push(Key::LEFT_MOUSE);
        }
        self.page = None;
        self.picked = None;
        self.skipping = 0.0;
    }

    /// The world holds still for the wheel, CHEAT's menu, the editor, Action Freeze and the command
    /// line.
    pub(crate) fn holds_game(&self) -> bool {
        self.wheel.is_some() || self.cheat_menu.is_some() || self.levels.is_open() || self.edit || self.camera.frozen() || self.keys.busy()
    }

    /// A short message under the top row.
    pub(crate) fn say(&mut self, text: impl Into<String>) {
        self.toast = Some((text.into(), TOAST_SECS));
    }

    pub(crate) fn wants_wheel(&self) -> bool {
        self.want_wheel.is_some()
    }

    /// Opens the wheel asked for. Every finger lets go of what it held and counts for nothing until
    /// it lifts, but for the one that slid. Nothing opens without weapons.
    pub(crate) fn open_wheel(&mut self, weapons: Vec<Weapon>, current: Option<usize>) {
        let Some((id, start, held)) = self.want_wheel.take() else { return };
        if weapons.is_empty() {
            return;
        }
        self.fingers.clear();
        self.stick = None;
        self.tray = false;
        self.wheels += 1;
        buzz(0);
        self.wheel = Some(OpenWheel {
            serial: self.wheels,
            geo: Wheel::new(weapons.len(), &self.screen),
            current: weapons.iter().position(|w| Some(w.id) == current),
            weapons,
            tap_mode: held && id != PAD,
            slide: (id != PAD).then_some(Slide { id, start, origin: start, armed: false, aim: Aim::None }),
            finger: None,
            pad: id == PAD,
        });
    }

    /// The fingers on the open wheel.
    fn wheel_frame(&mut self, touches: &Touches) {
        let Some(w) = self.wheel.as_mut() else { return };
        let before = w.hot();
        let mut close = None;
        for t in touches.iter_just_released() {
            close = close.or(w.lifted(t.id(), t.position()));
        }
        for t in touches.iter_just_pressed() {
            w.finger = Some((t.id(), w.geo.at(t.position().x, t.position().y, Aim::None)));
        }
        for t in touches.iter() {
            w.moved(t.id(), t.position());
        }
        // Gone without a lift seen above: a tap within this frame, or canceled by the system.
        if let Some((id, aim)) = w.finger.filter(|f| f.0 != PAD && touches.get_pressed(f.0).is_none()) {
            w.finger = None;
            if touches.just_released(id) && !matches!(aim, Aim::Slice(i) if !w.weapons[i].usable) {
                close = close.or(Some(aim));
            }
        }
        if w.slide.as_ref().is_some_and(|s| touches.get_pressed(s.id).is_none()) {
            close = close.or(Some(Aim::Cancel));
        }
        let Some(aim) = close else {
            if w.hot() != before && w.hot() != Aim::None {
                buzz(0);
            }
            return;
        };
        if let Aim::Slice(i) = aim {
            if w.weapons[i].usable {
                buzz(1);
                self.picked = Some(w.weapons[i].id).filter(|_| w.current != Some(i));
            }
        }
        self.wheel = None;
    }

    /// What to set the game's skip key to, while a tap is holding it: the last time, up.
    pub(crate) fn skip_key(&mut self, dt: f32) -> Option<bool> {
        if self.skipping <= 0.0 {
            return None;
        }
        self.skipping -= dt.min(0.05);
        Some(self.skipping > 0.0)
    }

    pub(crate) fn skipping(&self) -> bool {
        self.skipping > 0.0 && self.skipping < SKIP_SECS
    }

    /// The scene took the skip: the rest of the tap is not for the next one.
    pub(crate) fn skipped(&mut self) {
        self.skipping = 0.0;
    }

    /// The fingers on CHEAT's menu. A touch off it closes it, and counts for nothing.
    fn cheat_frame(&mut self, touches: &Touches) {
        let Some(m) = self.cheat_menu.as_mut() else { return };
        for t in touches.iter_just_pressed() {
            let p = t.position();
            if !m.geo.covers(p.x, p.y) {
                self.cheat_menu = None;
                return;
            }
            m.finger = m.geo.row_at(p.x, p.y).map(|i| (t.id(), i));
        }
        let Some((id, row)) = m.finger else { return };
        if let Some(t) = touches.get_released(id).filter(|_| touches.just_released(id)) {
            m.finger = None;
            if m.geo.row_at(t.position().x, t.position().y) == Some(row) {
                let under = row.checked_sub(Switch::ALL.len());
                if let Some(s) = Switch::ALL.get(row) {
                    self.cheat_ask = Some(CheatAsk::Switch(*s));
                } else if let Some(g) = under.and_then(|i| Gift::ALL.get(i)) {
                    self.cheat_ask = Some(CheatAsk::Gift(*g));
                } else {
                    self.cheat_menu = None;
                    if under == Some(Gift::ALL.len()) {
                        self.levels.ask();
                    } else {
                        self.want_keys = true;
                    }
                }
                buzz(0);
            }
        } else if touches.get_pressed(id).is_none() {
            m.finger = None;
        }
    }

    /// A button of MENU's tray, held.
    fn hold_tray(&mut self, a: Action) {
        match a {
            Action::Look => {
                self.layout.look_sensitivity = 1.0;
                self.say("Normal look speed");
            }
            Action::Gyro => {
                self.layout.next_gyro_speed();
                self.say(format!("Gyro speed {}x", self.layout.gyro_speed));
            }
            Action::Fps => {
                self.layout.max_fps = if self.layout.max_fps > 60 { 60 } else { 120 };
                self.say(if self.layout.max_fps > 60 { "120 FPS: smoother, uses more battery" } else { "60 FPS: cooler, uses less battery" });
            }
            Action::Buttons => {
                self.panel = false;
                self.layout.fade = 1.0;
                self.buttons_back();
                self.say("Full opacity, every button back");
            }
            _ => return,
        }
        self.save_layout();
        buzz(1);
    }

    /// Every button in its normal place and size. The settings stay.
    fn buttons_back(&mut self) {
        self.layout.buttons = self.layout.normal(&self.screen).buttons;
        self.layout.tidy();
        self.custom = false;
    }

    fn panel(&self) -> Option<ButtonsPanel> {
        (self.tray && self.panel).then(|| ButtonsPanel::new(&self.screen))
    }

    fn panel_part(&self, p: Vec2) -> Option<PanelPart> {
        let g = self.panel()?;
        let (x, y, w, h) = g.move_size();
        if g.opacity().covers(p.x, p.y) {
            Some(PanelPart::Opacity)
        } else if (x..=x + w).contains(&p.x) && (y - 2.0..=y + h + 4.0).contains(&p.y) {
            Some(PanelPart::MoveSize)
        } else {
            g.covers(p.x, p.y).then_some(PanelPart::Glass)
        }
    }

    /// A finger on OPACITY.
    fn set_fade(&mut self, x: f32) {
        let v = ButtonsPanel::new(&self.screen).opacity().value(x);
        if v != self.layout.fade {
            self.layout.fade = v;
            buzz(0);
        }
    }

    /// A button of MENU's tray.
    fn use_tray(&mut self, a: Action) {
        buzz(0);
        match a {
            Action::Buttons => {
                self.panel = !self.panel;
                return;
            }
            Action::Cheats => {
                self.layout.cheat = !self.layout.cheat;
                self.layout.tidy();
                if self.layout.cheat && self.custom {
                    // Another button may have moved to its place.
                    self.settle(Some(Action::Cheat));
                }
                self.cheat_ask = Some(if self.layout.cheat { CheatAsk::On } else { CheatAsk::Off });
                if !self.layout.cheat {
                    self.say("CHEAT button hidden, cheats off");
                }
            }
            Action::Run => {
                self.layout.always_run = !self.layout.always_run;
                self.say(if self.layout.always_run { "Always run" } else { "Walk, or run on the arrows" });
            }
            Action::Fps => self.layout.fps = !self.layout.fps,
            Action::Look => self.layout.next_look(),
            Action::Gyro => {
                self.layout.next_gyro();
                self.say(match self.layout.gyro {
                    Gyro::Off => "Gyro aiming off",
                    Gyro::Touch => "Turning the phone aims while you touch",
                    Gyro::Always => "Turning the phone always aims",
                });
            }
            Action::Swap => {
                self.layout.next_swap();
                if self.custom {
                    // Something may have been put on the other side.
                    self.settle(None);
                }
                self.say(if self.layout.swap { "Stick right, FIRE left" } else { "Stick left, FIRE right" });
            }
            _ => return,
        }
        self.save_layout();
    }

    /// Tells the game about the keys that changed: see `down`.
    fn sync(&mut self, out: &mut TouchFrame) {
        let mut want: Vec<Key> = std::mem::take(&mut self.taps);
        want.extend(self.fingers.values().flat_map(|f| f.keys.iter().copied()));
        want.extend(self.pad.keys.iter().copied());
        want.sort();
        want.dedup();
        out.events.extend(self.down.iter().filter(|k| !want.contains(k)).map(|k| ev(*k, KeyAction::Release, 0.0)));
        out.events.extend(want.iter().filter(|k| !self.down.contains(k)).map(|k| ev(*k, KeyAction::Press, 0.0)));
        self.down = want;
    }

    /// Presses a button's key (for this frame at least), or runs its command if it has none.
    fn press(&mut self, a: Action, resolve: &mut dyn FnMut(&str) -> Option<Key>, out: &mut TouchFrame) -> Option<Key> {
        let key = a.commands().iter().find_map(|c| resolve(c));
        if let Some(k) = key {
            // Down already (another tap within the frame): up first, so it counts as a new press.
            if self.down.contains(&k) {
                self.down.retain(|d| *d != k);
                out.events.push(ev(k, KeyAction::Release, 0.0));
            }
            self.taps.push(k);
        } else if !a.is_hold() {
            out.execs.extend(a.commands().first());
        }
        key
    }

    /// A finger lifted: a tap acts.
    fn lift(&mut self, f: Finger, scale: f32, resolve: &mut dyn FnMut(&str) -> Option<Key>, out: &mut TouchFrame) {
        let moved = (f.last - f.start).length();
        match f.zone {
            Zone::Stick => self.stick = None,
            Zone::Button(Action::Camera) if !f.done => self.camera.tapped(),
            // The X there while the world is frozen.
            Zone::Button(Action::Pause) if self.camera.frozen() => {
                if !f.done {
                    self.camera.stop();
                    self.let_go();
                    buzz(0);
                }
            }
            Zone::Button(Action::Pause) if !f.done => {
                self.let_go();
                self.taps.push(Key::ESCAPE);
                self.grace = GRACE_SECS;
            }
            // Held, then slid onto the tray.
            Zone::Button(Action::Pause) if self.tray => {
                if let Some(a) = self.screen.tray_hit(f.last.x, f.last.y) {
                    self.use_tray(a);
                }
            }
            Zone::Tray(a) if !f.done && self.screen.tray_hit(f.last.x, f.last.y) == Some(a) => self.use_tray(a),
            Zone::Panel(PanelPart::Opacity) => {
                self.set_fade(f.last.x);
                self.save_layout();
            }
            Zone::Panel(PanelPart::MoveSize) if self.panel_part(f.last) == Some(PanelPart::MoveSize) => {
                buzz(0);
                self.release_all();
                self.edit = true;
                self.selected = None;
            }
            Zone::Button(a @ (Action::QuickSave | Action::QuickLoad)) if !f.done => {
                self.let_go();
                self.taps.push(Key::ESCAPE);
                self.page = Some((a, 0));
                self.grace = GRACE_SECS;
            }
            Zone::Button(Action::Cheat) if !f.done => {
                self.release_all();
                self.cheat_menu = Some(OpenCheats { geo: CheatMenu::new(Switch::ALL.len(), self.layout.button(Action::Cheat), &self.screen), finger: None, said: None });
                buzz(0);
            }
            Zone::Button(a) if a.acts_on_lift() && !f.done => {
                self.press(a, resolve, out);
            }
            Zone::Skip if moved <= SKIP_SLOP && f.age <= SKIP_TAP_SECS => {
                self.skipping = SKIP_SECS;
                buzz(1);
            }
            Zone::Continue if self.resume.covers(f.last) => {
                self.resume.tap();
                buzz(1);
            }
            Zone::MenuBack if moved <= TAP_SLOP => self.taps.push(Key::ESCAPE),
            Zone::Menu if moved <= TAP_SLOP && self.menu_drag.is_none() => {
                let pos = (f.last.x * scale, f.last.y * scale);
                out.mouse = Some(pos);
                // Flush any previous tap that already pressed before starting a new one.
                if self.pending_tap.take().is_some_and(|t| t.frame >= 1) {
                    out.events.push(ev(Key::LEFT_MOUSE, KeyAction::Release, 0.0));
                    out.tapped = true;
                }
                // Queue Press on frame +1 and Release on frame +3 so UWindow updates MouseWindow first.
                self.pending_tap = Some(PendingTap { pos, frame: 0 });
            }
            _ => {}
        }
    }

    /// Every finger lets go of its keys at the end of this frame: before the menu that is opening
    /// can keep the game from hearing of it.
    fn let_go(&mut self) {
        for f in self.fingers.values_mut() {
            f.keys.clear();
            f.zone = Zone::Dead;
        }
        self.stick = None;
    }

    /// Moves what the game drew at the top out of the way of the controls: its icons to their
    /// buttons, and its text (hints) under the top row. Boxes are x, y, width, height, in physical
    /// pixels; the result is each one's scale and shift.
    pub(crate) fn arrange(&mut self, boxes: &[(f32, f32, f32, f32)], scale: f32, dt: f32) -> Vec<(f32, f32, f32)> {
        let mut moves = vec![(1.0, 0.0, 0.0); boxes.len()];
        self.icons_ago += dt;
        if self.can_skip || self.in_scene || self.hidden {
            return moves;
        }
        let points: Vec<_> = boxes.iter().map(|b| (b.0 / scale, b.1 / scale, b.2 / scale, b.3 / scale)).collect();
        // (hidden ones go away: where the game draws them is under other buttons)
        let to = Action::ICONS.map(|a| self.layout.button(a).and_then(|b| if b.visible { b.icon_move(&self.screen) } else { Some((0.0, 0.0, 0.0)) }));
        let icon = self.screen.icons_of(&points);
        for (m, i) in moves.iter_mut().zip(&icon) {
            if let Some((k, x, y)) = i.and_then(|i| to[i]) {
                *m = (k, x * scale, y * scale);
                self.icons_ago = 0.0;
            }
        }
        let text: Vec<usize> = (0..boxes.len()).filter(|&i| icon[i].is_none()).collect();
        let texts: Vec<_> = text.iter().map(|&i| points[i]).collect();
        let (moved, dy) = p2touch::text_under_row(&texts, self.screen.row_bottom(), self.screen.w);
        for (i, _) in text.iter().zip(moved).filter(|(_, m)| *m) {
            moves[*i].2 = dy * scale;
        }
        moves
    }

    pub(crate) fn shows_fps(&self) -> bool {
        self.layout.fps && !self.menu && !self.hidden
    }

    /// Whether GYRO's sensor is to run (in play), whether it aims now, and how far the view turns for
    /// a turn of the phone.
    pub(crate) fn gyro(&self) -> (bool, bool, f32) {
        let mode = self.layout.gyro;
        let runs = mode != Gyro::Off && !self.menu && !self.hidden && !self.can_skip && !self.in_scene;
        let touching = || self.fingers.values().any(|f| match f.zone {
            Zone::Stick | Zone::Look => true,
            Zone::Button(a) => a.looks(),
            _ => false,
        });
        let aims = runs && !self.tray && !self.holds_game() && (mode == Gyro::Always || touching());
        (runs, aims, self.layout.gyro_speed)
    }

    pub(crate) fn max_fps(&self) -> u32 {
        self.layout.max_fps
    }

    /// The screen changed (or its safe area became known): lay the controls out for it.
    fn set_screen(&mut self, (w, h): (f32, f32)) {
        let [left, right, top, bottom] = safe_area();
        let screen = Screen { w, h, left, right, top, bottom };
        if screen != self.screen {
            self.screen = screen;
            if !self.custom {
                self.layout.buttons = self.layout.normal(&screen).buttons;
                self.layout.tidy();
            } else {
                // Buttons the file doesn't name go by the new screen.
                self.mtime = None;
            }
        }
    }

    /// Writes it beside the old file first: the app can be killed at any moment.
    fn save_layout(&mut self) {
        let Some(path) = layout_path() else { return };
        let new = path.with_extension("new");
        if let Err(e) = std::fs::write(&new, self.layout.to_text(self.custom)).and_then(|_| std::fs::rename(&new, &path)) {
            crate::perflog::report(&format!("touch_layout.txt: {e}"));
        }
        self.mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
    }

    /// The editor closes: a button still under a finger settles where it is.
    fn stop_edit(&mut self) {
        if !std::mem::take(&mut self.edit) {
            return;
        }
        if let Some((_, a, _)) = self.drag.take() {
            self.settle(Some(a));
            self.save_layout();
        }
        self.stop_sizing();
        self.reset = None;
        self.selected = None;
    }

    /// SIZE let go: what grew finds room.
    fn stop_sizing(&mut self) {
        if self.sizing.take().is_some() {
            self.settle(self.selected);
            self.save_layout();
        }
    }

    /// Moves a button (None: each one) clear of the others and the editor's bar.
    fn settle(&mut self, a: Option<Action>) {
        let s = self.screen;
        let bar = EditBar::new(&s).circles();
        for b in Action::ALL.into_iter().filter(|b| a.is_none_or(|a| a == *b)) {
            if a.is_some() || self.layout.button(b).is_some_and(|b| b.visible) {
                self.layout.settle(b, &s, &bar);
            }
        }
    }

    /// Reads the layout file when it changes (looked at twice a second), so edits in Files show at
    /// once. Files of an older version are ignored: their layout was a different one.
    fn reload_if_changed(&mut self, dt: f32) {
        self.reload_in -= dt;
        if self.reload_in > 0.0 {
            return;
        }
        self.reload_in = 0.5;
        let Some(path) = layout_path() else { return };
        let Ok(modified) = std::fs::metadata(&path).and_then(|m| m.modified()) else { return };
        if self.mtime == Some(modified) {
            return;
        }
        self.mtime = Some(modified);
        let Ok(text) = std::fs::read_to_string(&path) else { return };
        let Some(text) = Layout::current_text(&text) else { return };
        let (layout, bad) = Layout::from_text(&text, Layout::standard(&self.screen));
        self.layout = layout;
        self.custom = text.lines().any(|l| l.trim_start().starts_with("button"));
        if self.custom {
            // It may be from another phone's screen. A button newer than the file gives way first.
            let named = |a: &Action| text.lines().any(|l| l.split_whitespace().take(2).eq(["button", a.name()]));
            let mut shown: Vec<Action> = Action::ALL.into_iter().filter(|a| self.layout.button(*a).is_some_and(|b| b.visible)).collect();
            shown.sort_by_key(named);
            for a in shown {
                self.layout.settle(a, &self.screen, &[]);
            }
        }
        if !bad.is_empty() {
            crate::perflog::report(&format!("touch_layout.txt: left out {}", bad.join("; ")));
        }
    }

    fn pressed(&self, a: Action) -> bool {
        self.fingers.values().any(|f| f.zone == Zone::Button(a) || f.zone == Zone::Tray(a))
    }

    /// How full a button's hold ring is (0..1).
    fn hold_fill(&self, a: Action) -> f32 {
        // (MENU is the X while the world is frozen, which has no hold)
        let Some(secs) = a.hold_secs().filter(|_| !(self.camera.frozen() && a == Action::Pause)) else { return 0.0 };
        let held = self.fingers.values().filter(|f| (f.zone == Zone::Button(a) || f.zone == Zone::Tray(a)) && !f.done).map(|f| f.age / secs);
        held.fold(0.0, f32::max).min(1.0)
    }
}

pub(crate) struct TouchFrame {
    pub(crate) events: Vec<InputEvent>,
    /// Cursor position to use this frame (menus follow the finger).
    pub(crate) mouse: Option<(f32, f32)>,
    /// Commands to run directly (tap buttons without a bound key).
    pub(crate) execs: Vec<&'static str>,
    /// A menu tap let go of the mouse button (FIRE's key too, which is no tap).
    pub(crate) tapped: bool,
}

fn ev(key: Key, action: KeyAction, delta: f32) -> InputEvent {
    InputEvent { key, action, delta }
}

/// While playing, the game's hints name our buttons instead of keys (`BINDING2KEYSTR "Command" n`).
static PLAYING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn hint_name(query: &str) -> Option<String> {
    if !cfg!(any(target_os = "android", target_os = "ios")) || !PLAYING.load(std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    let (verb, rest) = query.trim().split_once(char::is_whitespace)?;
    if !verb.eq_ignore_ascii_case("BINDING2KEYSTR") {
        return None;
    }
    let (command, n) = match rest.trim().strip_prefix('"').and_then(|r| r.split_once('"')) {
        Some(x) => x,
        None => rest.trim().split_once(char::is_whitespace).unwrap_or((rest.trim(), "")),
    };
    let label = crate::pad::label_for(command).or_else(|| Action::label_for(command))?;
    Some(if matches!(n.trim(), "" | "0") { label } else { String::new() })
}

/// Turns this frame's touches into input events. `size` is the window size in the same units as
/// the touch positions; `menu` is whether the UI currently owns the input.
pub(crate) fn frame(
    ctl: &mut TouchCtl,
    touches: &Touches,
    size: (f32, f32),
    menu: bool,
    dt: f32,
    scale: f32,
    resolve: &mut dyn FnMut(&str) -> Option<Key>,
) -> TouchFrame {
    let (w, h) = size;
    let was_menu = ctl.menu;
    ctl.menu = menu;
    ctl.hidden = false;
    ctl.set_screen(size);
    ctl.reload_if_changed(dt);
    let screen = ctl.screen;
    let mut out = TouchFrame { events: Vec::new(), mouse: None, execs: Vec::new(), tapped: false };
    PLAYING.store(!menu, std::sync::atomic::Ordering::Relaxed);
    ctl.burst = (ctl.burst - dt).max(0.0);
    ctl.grace = (ctl.grace - dt).max(0.0);
    if let Some(t) = ctl.toast.as_mut() {
        t.1 -= dt;
        if t.1 <= 0.0 {
            ctl.toast = None;
        }
    }
    crate::pad::frame(ctl, touches.iter_just_pressed().next().is_some(), menu, dt, scale, resolve, &mut out);
    let scene = (ctl.can_skip || ctl.in_scene) && !menu;
    let was_scene = std::mem::replace(&mut ctl.was_scene, scene);
    if menu || scene {
        ctl.stop_edit();
    }
    // A menu opening (or closing) mid-touch must not leave keys held: the matching release would
    // arrive while the game no longer listens (the character kept walking by itself).
    if menu != was_menu || scene != was_scene {
        // (the start-up scenes and the menu they end in come and go under a finger on CONTINUE)
        let resume: Vec<(u64, Finger)> = ctl.fingers.extract_if(|_, f| f.zone == Zone::Continue).collect();
        let waiting: Vec<u64> = ctl.fingers.iter().filter(|(_, f)| f.zone == Zone::Skip).map(|(id, _)| *id).collect();
        ctl.release_all();
        ctl.fingers.extend(resume);
        // Play goes on under a finger that is down already.
        if was_scene && !menu {
            for t in waiting.iter().filter_map(|id| touches.get_pressed(*id)) {
                let p = t.position();
                let zone = ctl.free_zone(p);
                ctl.fingers.insert(t.id(), Finger { zone, start: p, last: p, age: 0.0, done: false, keys: Vec::new() });
            }
        }
    }
    if std::mem::take(&mut ctl.leaving) {
        ctl.stop_edit();
        ctl.release_all();
        if !menu && !scene {
            ctl.taps.push(Key::ESCAPE);
        }
        ctl.sync(&mut out);
        return out;
    }
    if ctl.wheel.is_some() || ctl.cheat_menu.is_some() || ctl.levels.is_open() || ctl.edit || ctl.keys.busy() {
        ctl.fingers.clear();
        ctl.stick = None;
        if ctl.wheel.is_some() {
            ctl.wheel_frame(touches);
        } else if ctl.cheat_menu.is_some() {
            ctl.cheat_frame(touches);
        } else if ctl.levels.is_open() {
            ctl.levels.touch(touches, dt);
        } else if ctl.edit {
            edit_frame(ctl, touches, dt);
        }
        ctl.sync(&mut out);
        return out;
    }

    // The stick, JUMP and CROUCH fly the camera while the world is frozen: the game hears nothing.
    let still = ctl.camera.frozen();
    let resolve: &mut dyn FnMut(&str) -> Option<Key> = &mut |c: &str| if still { None } else { resolve(c) };

    // A menu finger that went too far for a tap is the mouse with its button down.
    let mut drag_at = None;
    if let Some(d) = ctl.menu_drag.as_mut() {
        d.frame = d.frame.saturating_add(1);
        if d.frame == 1 && menu {
            out.events.push(ev(Key::LEFT_MOUSE, KeyAction::Press, 0.0));
        }
        // The mouse follows from the frame after the press, and is at the end a frame before the release:
        // letting go where the finger started would be a click there.
        if d.frame >= 2 {
            drag_at = Some((d.last.x * scale, d.last.y * scale));
        }
        if !menu || d.lifted && d.frame >= 4 {
            if d.frame > 1 {
                out.events.push(ev(Key::LEFT_MOUSE, KeyAction::Release, 0.0));
            }
            ctl.menu_drag = None;
        }
    }

    // Advance any in-flight multi-frame menu tap (Move -> Press -> Release across frames).
    let mut tap_at = None;
    if let Some(mut tap) = ctl.pending_tap.take() {
        if menu {
            tap_at = Some(tap.pos);
            tap.frame += 1;
            match tap.frame {
                1 => {
                    out.events.push(ev(Key::LEFT_MOUSE, KeyAction::Press, 0.0));
                    ctl.pending_tap = Some(tap);
                }
                2 => {
                    ctl.pending_tap = Some(tap);
                }
                _ => {
                    out.events.push(ev(Key::LEFT_MOUSE, KeyAction::Release, 0.0));
                    out.tapped = true;
                }
            }
        } else if tap.frame >= 1 {
            // The menu closed on the press: LEFT_MOUSE is also Fire, so it must not stay down.
            out.events.push(ev(Key::LEFT_MOUSE, KeyAction::Release, 0.0));
        }
    }

    // Lifted fingers, before the new ones: iOS gives a lifted finger's id to the next one at once, so
    // one frame can hold both.
    let lifted: Vec<(u64, Vec2)> = touches.iter_just_released().map(|t| (t.id(), t.position())).collect();
    for (id, p) in &lifted {
        if let Some(mut f) = ctl.fingers.remove(id) {
            if let Some(d) = ctl.menu_drag.as_mut().filter(|d| d.id == *id && !d.lifted) {
                d.last = *p;
                d.lifted = true;
                d.frame = d.frame.min(2);
            }
            ctl.last_move(&mut f, *p, scale, &mut out);
            ctl.lift(f, scale, resolve, &mut out);
        }
    }
    // One of them opened CHEAT's menu, the editor or the command line: a finger landing now is not
    // for the game.
    if ctl.cheat_menu.is_some() || ctl.edit || ctl.want_keys {
        ctl.sync(&mut out);
        return out;
    }

    // New fingers: which zone they start in.
    for t in touches.iter_just_pressed() {
        let p = t.position();
        // (an old finger with this id was canceled within the frame)
        if ctl.fingers.remove(&t.id()).is_some_and(|f| f.zone == Zone::Stick) {
            ctl.stick = None;
        }
        let tray = if ctl.tray && !scene { screen.tray_hit(p.x, p.y) } else { None };
        let panel = if scene { None } else { ctl.panel_part(p) };
        let zone = if ctl.resume.covers(p) {
            Zone::Continue
        } else if menu && (ctl.grace > 0.0 || ctl.page.is_some() || ctl.keys.covers(p, &screen)) {
            Zone::Dead
        } else if ctl.pad.blind && !menu && !scene {
            // The controls were hidden: this finger only brings them back.
            Zone::Dead
        } else if menu && ctl.menu_back && !ctl.pad.blind && p.x < w * 0.15 && p.y < h * 0.20 {
            Zone::MenuBack
        } else if menu {
            if ctl.menu_drag.is_none() {
                out.mouse = Some((p.x * scale, p.y * scale));
            }
            Zone::Menu
        } else if let Some(part) = panel {
            Zone::Panel(part)
        } else if let Some(a) = tray {
            Zone::Tray(a)
        } else if let Some(a) = ctl.layout.hit(p.x, p.y, w, h).filter(|a| (!scene || *a == Action::Pause && !ctl.pad.blind) && (!ctl.camera.frozen() || crate::camera::works_frozen(*a))) {
            Zone::Button(a)
        } else if scene {
            if ctl.can_skip { Zone::Skip } else { Zone::Dead }
        } else {
            ctl.free_zone(p)
        };
        let mut f = Finger { zone, start: p, last: p, age: 0.0, done: false, keys: Vec::new() };
        if !matches!(zone, Zone::Panel(_) | Zone::Tray(Action::Buttons)) {
            ctl.panel = false;
        }
        match zone {
            Zone::Panel(PanelPart::Opacity) => ctl.set_fade(p.x),
            // A touch off the open tray closes it, and still acts (MENU's only closes it).
            Zone::Button(Action::Pause) => {
                f.done = ctl.tray;
                ctl.tray = false;
            }
            Zone::Button(a) => {
                ctl.tray = false;
                if a.hold_secs().is_none() && !a.acts_on_lift() {
                    f.keys.extend(ctl.press(a, resolve, &mut out));
                }
            }
            Zone::Stick | Zone::Look => ctl.tray = false,
            _ => {}
        }
        ctl.fingers.insert(t.id(), f);
    }

    // Fingers still down: stick, look drags, holds, menu hover.
    let mut held_now: Vec<Action> = Vec::new();
    let mut want_wheel = None;
    let mut tray_held = None;
    let mut opacity = None;
    let mut froze = false;
    for t in touches.iter() {
        let p = t.position();
        let Some(f) = ctl.fingers.get_mut(&t.id()) else { continue };
        f.age += dt;
        let d = p - f.last;
        f.last = p;
        let slid = p.distance(f.start);
        if f.zone == Zone::Button(Action::NextWeapon) {
            if !f.done && slid > p2touch::WHEEL_OPEN_SLIDE {
                f.done = true;
                want_wheel = Some((t.id(), f.start, false));
            }
        } else if f.zone == Zone::Button(Action::Camera) && !f.done {
            let did = ctl.camera.slid(p - f.start);
            f.done = did != Slid::None;
            froze |= did == Slid::Freeze;
        } else if matches!(f.zone, Zone::Button(a) if a.acts_on_lift()) && slid > ICON_SLOP {
            f.zone = Zone::Look;
        }
        let mut look = f.zone == Zone::Look;
        match f.zone {
            Zone::Menu => {
                if slid > TAP_SLOP && ctl.menu_drag.is_none() && ctl.pending_tap.is_none() && !f.done {
                    ctl.menu_drag = Some(MenuDrag { id: t.id(), last: p, frame: 0, lifted: false });
                    out.mouse = Some((f.start.x * scale, f.start.y * scale));
                    f.done = true;
                } else if let Some(d) = ctl.menu_drag.as_mut() {
                    if d.id == t.id() && !d.lifted {
                        d.last = p;
                    }
                } else {
                    out.mouse = Some((p.x * scale, p.y * scale));
                }
            }
            Zone::Stick => {
                let Some(st) = ctl.stick.as_mut() else { continue };
                let off = p - st.centre;
                let always = ctl.layout.always_run;
                let ran = st.running;
                st.running = !always && st.marker.is_some() && p2touch::on_run_marker(off.x, off.y, st.running);
                if st.running && !ran {
                    buzz(0);
                }
                st.thumb = off.clamp_length_max(p2touch::STICK_RADIUS);
                let (fwd, right) = if st.running { (1, 0) } else { p2touch::stick_ways(off.x, off.y) };
                f.keys.clear();
                for (on, names) in [(fwd > 0, &FORWARD[..]), (fwd < 0, &BACK), (right < 0, &LEFT), (right > 0, &RIGHT)] {
                    if on {
                        f.keys.extend(names.iter().find_map(|c| resolve(c)));
                    }
                }
                if (fwd, right) != (0, 0) && !st.running && !always {
                    f.keys.extend(WALK.iter().find_map(|c| resolve(c)));
                }
            }
            Zone::Button(a) => {
                look = a.looks();
                if let Some(secs) = a.hold_secs().filter(|_| !f.done && !((scene || ctl.camera.frozen()) && a == Action::Pause)) {
                    if !ctl.layout.still_on(a, p.x, p.y, &screen) {
                        // (CAMERA's slide down leaves it)
                        f.done = a != Action::Camera;
                    } else if f.age >= secs {
                        f.done = true;
                        if a == Action::NextWeapon {
                            want_wheel = Some((t.id(), f.start, true));
                        } else {
                            held_now.push(a);
                        }
                    }
                }
            }
            Zone::Panel(PanelPart::Opacity) => opacity = Some(p.x),
            Zone::Tray(a) if !f.done && a.hold_secs().is_some_and(|secs| f.age >= secs) && screen.tray_hit(p.x, p.y) == Some(a) => {
                f.done = true;
                tray_held = Some(a);
            }
            _ => {}
        }
        if look && d != Vec2::ZERO {
            look_by(d, ctl.layout.look_sensitivity, scale, &mut out);
        }
    }
    if froze {
        ctl.let_go();
        // (the tap of the same frame isn't for a world that holds still)
        ctl.taps.clear();
        buzz(1);
    }
    if let Some(x) = opacity {
        ctl.set_fade(x);
    }
    if let Some(a) = tray_held {
        ctl.hold_tray(a);
    }
    ctl.want_wheel = want_wheel.or(ctl.pad.ask_wheel.then_some((PAD, Vec2::ZERO, true)));
    // Both held at once: SAVE wins, so a slip can't throw away progress.
    let saving = ctl.pressed(Action::QuickSave);
    for a in held_now {
        match a {
            Action::Pause => {
                ctl.tray = true;
                ctl.panel = false;
                buzz(0);
            }
            Action::Cheat => {
                ctl.cheat_ask = Some(CheatAsk::Main);
                buzz(1);
            }
            Action::Camera => ctl.camera.held(),
            Action::QuickLoad if saving => {}
            _ => {
                buzz(1);
                ctl.press(a.held(), resolve, &mut out);
            }
        }
    }

    // Fingers no longer down: one that came and went within this frame is a tap; any other was
    // canceled by the system (Control Center, edge swipes, alerts) or its lift was missed.
    let gone: Vec<u64> = ctl.fingers.keys().copied().filter(|id| touches.get_pressed(*id).is_none()).collect();
    for id in gone {
        let Some(mut f) = ctl.fingers.remove(&id) else { continue };
        if touches.just_released(id) {
            if let Some((_, p)) = lifted.iter().find(|l| l.0 == id) {
                ctl.last_move(&mut f, *p, scale, &mut out);
            }
            ctl.lift(f, scale, resolve, &mut out);
        } else if f.zone == Zone::Stick {
            ctl.stick = None;
        }
    }
    if let Some(d) = ctl.menu_drag.as_mut().filter(|d| !d.lifted && !ctl.fingers.contains_key(&d.id)) {
        d.lifted = true;
        // (at least one frame there before the release)
        d.frame = d.frame.min(2);
    }
    out.mouse = tap_at.or(drag_at).or(out.mouse);
    if still && !ctl.camera.frozen() {
        // The last of a drag that turned the free camera must not turn the Dude.
        out.events.retain(|e| !e.key.is_axis());
    }
    ctl.sync(&mut out);
    out
}

/// On iOS we lower UIView.contentScaleFactor (e.g. 3.0 -> 1.5) to cut GPU
/// fillrate; keep camera look delta independent of render scale.
pub(crate) fn look_scale(scale: f32) -> f32 {
    if cfg!(target_os = "ios") { 3.0 } else { scale }
}

pub(crate) fn look_by(d: Vec2, g: f32, scale: f32, out: &mut TouchFrame) {
    let look_scale = look_scale(scale);
    out.events.push(ev(Key::MOUSE_X, KeyAction::Axis, d.x * g * look_scale));
    out.events.push(ev(Key::MOUSE_Y, KeyAction::Axis, -d.y * g * look_scale * LOOK_Y));
}

/// The controller, where a finger's id goes.
const PAD: u64 = u64::MAX;

/// What the game controller does here (see `pad`).
impl TouchCtl {
    /// Presses a button's key for this frame. The result is for the controller to hold on to.
    pub(crate) fn pad_press(&mut self, a: Action, resolve: &mut dyn FnMut(&str) -> Option<Key>, out: &mut TouchFrame) -> Option<Key> {
        if a == Action::Run {
            self.use_tray(a);
            if !self.layout.always_run {
                self.say("Walk, or push further to run");
            }
            return None;
        }
        self.press(a, resolve, out)
    }

    pub(crate) fn pad_tap(&mut self, key: Key) {
        self.taps.push(key);
    }

    /// The game's menu.
    pub(crate) fn pad_menu(&mut self) {
        self.let_go();
        self.taps.push(Key::ESCAPE);
    }

    pub(crate) fn pad_skip(&mut self) {
        self.skipping = SKIP_SECS;
    }

    /// A menu tap there, unless one is still going on.
    pub(crate) fn pad_click(&mut self, p: Vec2) {
        if self.pending_tap.is_none() && self.menu_drag.is_none() {
            self.pending_tap = Some(PendingTap { pos: p.into(), frame: 0 });
        }
    }

    /// The look speed, and whether RUN is on.
    pub(crate) fn pad_settings(&self) -> (f32, bool) {
        (self.layout.look_sensitivity, self.layout.always_run)
    }

    /// The touch controls hide.
    pub(crate) fn pad_took_over(&mut self) {
        self.tray = false;
    }

    /// Closes what a finger opened.
    pub(crate) fn pad_close(&mut self) {
        self.stop_edit();
        self.wheel = None;
        self.cheat_menu = None;
        self.levels.close();
        if self.keys.busy() {
            self.keys.close();
        }
        if self.camera.frozen() {
            self.camera.stop();
            // A finger that flew the camera isn't for the Dude.
            self.let_go();
        }
    }

    /// The wheel the controller opened: whether it stays open by itself, and whether the weapon
    /// pointed at, if any, can be taken.
    pub(crate) fn pad_wheel(&self) -> Option<(bool, Option<bool>)> {
        let w = self.wheel.as_ref().filter(|w| w.pad)?;
        Some((w.tap_mode, if let Aim::Slice(i) = w.hot() { Some(w.weapons[i].usable) } else { None }))
    }

    /// The stick points there (degrees, clockwise from up), or nowhere.
    pub(crate) fn pad_wheel_aim(&mut self, deg: Option<f32>) {
        let Some(w) = self.wheel.as_mut() else { return };
        let now = w.finger.filter(|f| f.0 == PAD).map_or(Aim::None, |f| f.1);
        w.finger = deg.map(|d| (PAD, w.geo.aim(d, now)));
    }

    pub(crate) fn pad_wheel_stay(&mut self) {
        if let Some(w) = self.wheel.as_mut() {
            w.tap_mode = true;
        }
    }

    pub(crate) fn pad_wheel_close(&mut self, take: bool) {
        let Some(w) = self.wheel.take() else { return };
        if let (true, Aim::Slice(i)) = (take, w.hot()) {
            self.picked = Some(w.weapons[i].id).filter(|_| w.current != Some(i));
        }
    }
}

impl TouchCtl {
    /// For CAMERA: whether a finger is on it, the stick (right, forward; at most 1 long), and JUMP
    /// against CROUCH.
    pub(crate) fn flying(&self) -> (bool, Vec2, f32) {
        let push = self.stick.map_or(Vec2::ZERO, |s| s.thumb / p2touch::STICK_RADIUS * Vec2::new(1.0, -1.0));
        let push = push.normalize_or_zero() * ((push.length() - p2touch::STICK_DEADZONE) / (1.0 - p2touch::STICK_DEADZONE)).clamp(0.0, 1.0);
        (self.pressed(Action::Camera), push, self.pressed(Action::Jump) as i32 as f32 - self.pressed(Action::Crouch) as i32 as f32)
    }

    /// How strong a button's name is drawn, if it is.
    pub(crate) fn name_strength(&self, a: Action) -> Option<f32> {
        look_of(self, OverlayPart::Button(a)).map(|l| l.text)
    }

    /// What a finger off every button does: the stick on the left, looking elsewhere.
    fn free_zone(&mut self, p: Vec2) -> Zone {
        if self.layout.in_stick_zone(p.x, &self.screen) && self.stick.is_none() {
            self.stick = Some(Stick { centre: p, thumb: Vec2::ZERO, marker: p2touch::run_marker(p.y, &self.screen), running: false });
            Zone::Stick
        } else {
            Zone::Look
        }
    }

    /// How far a finger still went in the frame it lifted in: a quick flick is no tap.
    fn last_move(&mut self, f: &mut Finger, p: Vec2, scale: f32, out: &mut TouchFrame) {
        let d = p - std::mem::replace(&mut f.last, p);
        let slid = p.distance(f.start);
        match f.zone {
            Zone::Button(Action::NextWeapon) if slid > p2touch::WHEEL_OPEN_SLIDE => f.done = true,
            Zone::Button(Action::Camera) if !f.done => {
                let did = self.camera.slid(p - f.start);
                f.done = did != Slid::None || !self.layout.still_on(Action::Camera, p.x, p.y, &self.screen);
                if did == Slid::Freeze {
                    self.let_go();
                    buzz(1);
                }
            }
            Zone::Button(a) if a.acts_on_lift() && slid > ICON_SLOP => f.zone = Zone::Look,
            Zone::Button(a) if a.hold_secs().is_some() && !self.layout.still_on(a, p.x, p.y, &self.screen) => f.done = true,
            _ => {}
        }
        let look = match f.zone {
            Zone::Look => true,
            Zone::Button(a) => a.looks(),
            _ => false,
        };
        if look && d != Vec2::ZERO {
            look_by(d, self.layout.look_sensitivity, scale, out);
        }
    }
}

/// Layout editor: drag a button to move it, tap it to select it (twice: it goes back), then use the
/// bar to size or hide it; with none selected (a tap beside them, or ALL) SIZE is for them all. RESET
/// is held. Nothing reaches the game while it is on.
fn edit_frame(ctl: &mut TouchCtl, touches: &Touches, dt: f32) {
    let s = ctl.screen;
    if let Some(t) = ctl.tapped.as_mut() {
        t.1 += dt;
    }
    let bar = EditBar::new(&s);
    let size = |ctl: &mut TouchCtl, x: f32| {
        let v = bar.size().value(x);
        if (v - ctl.layout.size_of(ctl.selected, &s)).abs() > 0.001 {
            ctl.layout.set_size(ctl.selected, v, &s);
            ctl.custom = true;
        }
    };
    for t in touches.iter_just_pressed() {
        let p = t.position();
        if bar.size().covers(p.x, p.y) {
            if ctl.drag.is_none() && ctl.sizing.is_none() {
                ctl.sizing = Some(t.id());
                size(ctl, p.x);
                buzz(0);
            }
        } else if let Some(i) = (0..ED_BAR.len()).find(|&i| p.distance(bar_pos(i, &s)) <= ED_R + p2touch::TOUCH_SLOP) {
            buzz(0);
            match i {
                0 => {
                    ctl.stop_sizing();
                    ctl.selected = None;
                    continue;
                }
                2 => {
                    ctl.reset = Some((t.id(), 0.0));
                    ctl.say("Hold RESET to put every button back");
                    continue;
                }
                1 => {
                    ctl.stop_sizing();
                    // (never MENU: it is the way back here)
                    let Some(a) = ctl.selected.filter(|a| *a != Action::Pause) else { continue };
                    {
                        let shown = ctl.layout.button(a).is_some_and(|b| b.visible);
                        ctl.layout.set_visible(a, !shown);
                        if a == Action::Cheat {
                            ctl.layout.cheat = !shown;
                            ctl.cheat_ask = shown.then_some(CheatAsk::Off);
                        }
                        if !shown {
                            ctl.settle(Some(a));
                        }
                    }
                }
                _ => {
                    ctl.stop_edit();
                    return;
                }
            }
            ctl.custom = true;
            ctl.save_layout();
        } else if !bar.covers(p.x, p.y) && ctl.drag.is_none() && ctl.sizing.is_none() {
            ctl.selected = ctl.layout.hit_any(p.x, p.y, s.w, s.h);
            let again = ctl.tapped.take().filter(|(a, ago)| Some(*a) == ctl.selected && *ago < 0.35);
            if let Some(((a, _), n)) = again.and_then(|t| Some((t, ctl.layout.normal(&s).button(t.0)?.clone()))) {
                if let Some(b) = ctl.layout.button_mut(a) {
                    *b = Button { visible: b.visible, ..n };
                }
                ctl.settle(Some(a));
                ctl.custom = true;
                ctl.save_layout();
                buzz(1);
            } else {
                ctl.drag = ctl.selected.map(|a| (t.id(), a, p));
                ctl.tapped = ctl.selected.map(|a| (a, 0.0));
                buzz(0);
            }
        }
    }
    if let Some(id) = ctl.sizing {
        if let Some(t) = touches.get_pressed(id) {
            size(ctl, t.position().x);
        } else {
            if let Some(t) = touches.get_released(id) {
                size(ctl, t.position().x);
            }
            ctl.stop_sizing();
        }
    }
    if let Some((id, held)) = ctl.reset {
        let on = touches.get_pressed(id).is_some_and(|t| t.position().distance(bar_pos(2, &s)) <= ED_R + 2.0 * p2touch::TOUCH_SLOP);
        ctl.reset = on.then_some((id, held + dt));
        if on && held + dt >= RESET_SECS {
            ctl.buttons_back();
            (ctl.reset, ctl.selected, ctl.drag, ctl.sizing) = (None, None, None, None);
            ctl.save_layout();
            ctl.say("Every button is back");
            buzz(1);
        }
    }
    if let Some((id, a, last)) = ctl.drag {
        // By the finger's travel, so a button doesn't jump under it.
        if let Some(p) = touches.get_pressed(id).map(|t| t.position()) {
            let d = p - last;
            ctl.drag = Some((id, a, p));
            if let Some(b) = ctl.layout.button(a).cloned().filter(|_| d != Vec2::ZERO) {
                ctl.layout.set_position(a, b.x + d.x / s.w, b.y + d.y / s.h);
                ctl.custom = true;
            }
        } else {
            ctl.drag = None;
            ctl.settle(Some(a));
            ctl.save_layout();
        }
    }
}

// --- On-screen controls (mobile only) ----------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Bars {
    /// On BUTTONS' panel.
    Opacity,
    /// On the editor's bar.
    Size,
}

/// What one overlay node draws.
#[derive(Component, Clone, Copy, PartialEq)]
pub(crate) enum OverlayPart {
    Ring,
    Knob,
    RunLine,
    RunMarker,
    TrayBack,
    Button(Action),
    /// BUTTONS' panel, and MOVE & SIZE on it.
    PanelBack,
    MoveSize,
    /// The editor's bar, and a round button on it.
    EditBack,
    Bar(usize),
    /// What a slider is for, its track, the part of that up to the knob, the knob, and the value.
    SlideName(Bars),
    SlideTrack(Bars),
    SlideFill(Bars),
    SlideKnob(Bars),
    SlideValue(Bars),
    MenuBack,
    /// "TAP TO SKIP", during a scene.
    SkipHint,
    /// A short message.
    Toast,
    /// Which build this is, under the tray.
    Stamp,
}

/// CHEAT's picture, off and on.
#[derive(Component)]
pub(crate) struct CheatFace(bool);

/// Text children of the parts, which survive level teardown along with their parents.
#[derive(Component)]
pub(crate) struct OverlayChild(OverlayPart);

const BLUE: Color = Color::srgb(0.47, 0.78, 1.0);
/// How long CHEAT's picture jumps as the main cheat goes on.
pub(crate) const BURST_SECS: f32 = 0.35;
const GOLD: Color = Color::srgb(1.0, 0.8, 0.3);

fn spawn_part(commands: &mut Commands, part: OverlayPart, text: &str, faces: &[Handle<Image>; 2]) {
    let node = Node {
        position_type: PositionType::Absolute,
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        border: UiRect::all(Val::Px(1.5)),
        border_radius: match part {
            OverlayPart::PanelBack | OverlayPart::MoveSize | OverlayPart::EditBack => BorderRadius::all(Val::Px(12.0)),
            _ => BorderRadius::MAX,
        },
        ..default()
    };
    let z = GlobalZIndex(match part {
        OverlayPart::Button(a) if !Action::TRAY.contains(&a) => 1000,
        OverlayPart::TrayBack | OverlayPart::PanelBack | OverlayPart::EditBack => 1001,
        _ => 1002,
    });
    let mut e = commands.spawn((part, z, node, BackgroundColor(Color::NONE), BorderColor::all(Color::NONE), BorderGradient(Vec::new()), Visibility::Hidden));
    if part == OverlayPart::RunMarker {
        // Two chevrons pointing up, each of two strokes: 12 points wide and 5 tall, 5.5 apart.
        e.with_children(|p| {
            for (tip, side) in [(-5.5, -1.0), (-5.5, 1.0), (0.0, -1.0), (0.0, 1.0f32)] {
                let share = |pt: f32| Val::Percent(pt / (2.0 * p2touch::RUN_R - 3.0) * 100.0);
                let (len, thick) = (6.0f32.hypot(5.0) + 1.5, 2.0);
                p.spawn((
                    OverlayChild(part),
                    Node {
                        position_type: PositionType::Absolute,
                        left: share(p2touch::RUN_R - 1.5 + side * 3.0 - len * 0.5),
                        top: share(p2touch::RUN_R - 1.5 + tip + 2.5 - thick * 0.5),
                        width: share(len),
                        height: share(thick),
                        border_radius: BorderRadius::MAX,
                        ..default()
                    },
                    UiTransform::from_rotation(Rot2::radians(side * 5.0f32.atan2(6.0))),
                    BackgroundColor(Color::WHITE),
                ));
            }
        });
    } else if part == OverlayPart::Button(Action::Cheat) {
        e.with_children(|p| {
            for on in [false, true] {
                let full = Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() };
                p.spawn((CheatFace(on), full, ImageNode { image: faces[on as usize].clone(), ..default() }));
            }
        });
    } else if !text.is_empty() {
        e.with_children(|p| {
            p.spawn((
                OverlayChild(part),
                Text::new(text),
                TextFont { font_size: bevy::text::FontSize::Px(12.0), ..default() },
                TextLayout { justify: Justify::Center, ..default() },
                TextColor(Color::WHITE),
            ));
        });
    }
}

/// How one part looks this frame: its box in points, fill, edge, and text strength.
struct Look {
    centre: Vec2,
    size: Vec2,
    fill: Color,
    edge: Color,
    /// Share of the hold's ring filled in.
    hold: f32,
    text: f32,
}

fn round(centre: Vec2, r: f32, alpha: f32) -> Look {
    Look { centre, size: Vec2::splat(2.0 * r), fill: Color::BLACK.with_alpha(0.28 * alpha), edge: Color::WHITE.with_alpha(0.6 * alpha), hold: 0.0, text: 0.85 * alpha }
}

/// A plain box, black at this strength.
fn slab(centre: Vec2, size: Vec2, dark: f32) -> Look {
    Look { centre, size, fill: Color::BLACK.with_alpha(dark), edge: Color::NONE, hold: 0.0, text: 0.9 }
}

/// A slider that is on the screen, and what it is at.
fn slide_of(ctl: &TouchCtl, v: Bars) -> Option<(Slider, f32)> {
    match v {
        Bars::Opacity => ctl.panel().map(|g| (g.opacity(), ctl.layout.fade)),
        Bars::Size => ctl.edit.then(|| (EditBar::new(&ctl.screen).size(), ctl.layout.size_of(ctl.selected, &ctl.screen))),
    }
}

/// The part's look, or None when it is hidden.
fn look_of(ctl: &TouchCtl, part: OverlayPart) -> Option<Look> {
    let s = &ctl.screen;
    if part == OverlayPart::MenuBack {
        return (ctl.menu_back && !ctl.pad.hides).then(|| Look { size: Vec2::new(84.0, 44.0), ..round(Vec2::new(s.w * 0.075, s.h * 0.10), 22.0, 1.0) });
    }
    if ctl.hidden {
        return None;
    }
    if part == OverlayPart::Toast {
        let (text, left) = ctl.toast.as_ref()?;
        let size = Vec2::new(text.chars().count() as f32 * 7.6 + 26.0, 26.0);
        let y = if ctl.edit { bar_pos(0, s).y + ED_R } else if let Some(g) = ctl.panel() { g.y + ButtonsPanel::H - 8.0 } else if ctl.tray { s.tray(0).1 + p2touch::TOP_R } else { s.row_bottom() };
        let l = round(Vec2::new(s.w * 0.5, y + 34.0), 13.0, (left / 0.4).min(1.0));
        return (!ctl.menu).then(|| Look { size, fill: Color::BLACK.with_alpha(0.6 * (left / 0.4).min(1.0)), edge: Color::NONE, ..l });
    }
    if ctl.menu || ctl.pad.hides && part != OverlayPart::SkipHint {
        return None;
    }
    if part == OverlayPart::SkipHint {
        let size = Vec2::new(124.0, 30.0);
        let centre = Vec2::new(s.w - s.right - 8.0 - size.x * 0.5, s.h - s.bottom - 8.0 - size.y * 0.5);
        return ctl.can_skip.then(|| Look { size, ..round(centre, 15.0, 0.8) });
    }
    if (ctl.can_skip || ctl.in_scene) && part != OverlayPart::Button(Action::Pause) {
        return None;
    }
    let fade = if ctl.edit { 1.0 } else { ctl.layout.fade };
    let strength = |on: bool| fade * if on { 1.0 } else { p2touch::IDLE_ALPHA };
    match part {
        OverlayPart::Ring => ctl.stick.map(|st| round(st.centre, p2touch::STICK_RADIUS, 0.8 * fade)),
        OverlayPart::Knob => ctl.stick.map(|st| {
            let at = match st.marker {
                Some(d) if st.running => st.centre - Vec2::Y * d,
                _ => st.centre + st.thumb,
            };
            Look { fill: Color::WHITE.with_alpha(0.35 * fade), ..round(at, p2touch::STICK_KNOB, fade) }
        }),
        OverlayPart::RunLine | OverlayPart::RunMarker => {
            let st = ctl.stick.filter(|_| !ctl.layout.always_run)?;
            let d = st.marker?;
            let a = strength(st.running);
            if part == OverlayPart::RunMarker {
                let fill = if st.running { BLUE.with_alpha(0.55 * fade) } else { Color::BLACK.with_alpha(0.35 * a) };
                return Some(Look { fill, ..round(st.centre - Vec2::Y * d, p2touch::RUN_R, a) });
            }
            let len = d - p2touch::RUN_R - p2touch::STICK_RADIUS;
            let centre = st.centre - Vec2::Y * (p2touch::STICK_RADIUS + len * 0.5);
            let fill = if st.running { BLUE.with_alpha(0.95 * fade) } else { Color::WHITE.with_alpha(0.45 * a) };
            (len > 1.0).then(|| Look { centre, size: Vec2::new(2.0, len), fill, edge: Color::NONE, hold: 0.0, text: 0.0 })
        }
        OverlayPart::TrayBack => ctl.tray.then(|| {
            let (a, b) = (Vec2::from(s.tray(0)), Vec2::from(s.tray(Action::TRAY.len() - 1)));
            let r = p2touch::TOP_R + 6.0;
            Look { centre: (a + b) * 0.5, size: Vec2::new(b.x - a.x + 2.0 * r, 2.0 * r), fill: Color::BLACK.with_alpha(0.45), edge: Color::NONE, hold: 0.0, text: 0.0 }
        }),
        OverlayPart::Stamp => (ctl.tray && !ctl.panel).then(|| {
            let (a, b) = (s.tray(0), s.tray(Action::TRAY.len() - 1));
            let centre = Vec2::new((a.0 + b.0) * 0.5, a.1 + p2touch::TOP_R + 16.0);
            Look { centre, size: Vec2::new(200.0, 16.0), fill: Color::NONE, edge: Color::NONE, hold: 0.0, text: 0.5 }
        }),
        OverlayPart::Button(a) => {
            if let Some(i) = Action::TRAY.iter().position(|t| *t == a) {
                let lit = a == Action::Run && ctl.layout.always_run || a == Action::Fps && ctl.layout.fps || a == Action::Cheats && ctl.layout.cheat || a == Action::Gyro && ctl.layout.gyro != Gyro::Off || a == Action::Swap && ctl.layout.swap || a == Action::Buttons && ctl.panel;
                let mut l = round(s.tray(i).into(), p2touch::TOP_R, 1.0);
                l.hold = ctl.hold_fill(a);
                // MENU's finger slid onto it, or a finger of its own.
                let under = ctl.fingers.values().any(|f| (f.zone == Zone::Tray(a) || f.zone == Zone::Button(Action::Pause)) && s.tray_hit(f.last.x, f.last.y) == Some(a));
                if under {
                    l.edge = GOLD;
                }
                return ctl.tray.then(|| if lit { Look { fill: BLUE.with_alpha(0.55), ..l } } else { l });
            }
            if ctl.camera.frozen() && !crate::camera::works_frozen(a) {
                return None;
            }
            let b = ctl.layout.button(a).filter(|b| b.visible || ctl.edit)?;
            let alpha = if ctl.edit { if b.visible { 0.9 } else { 0.35 } } else { strength(ctl.pressed(a)) * b.opacity };
            let mut l = round(Vec2::new(b.x * s.w, b.y * s.h), b.size * s.min_side() * 0.5, alpha);
            if ctl.edit {
                l.edge = if ctl.selected == Some(a) { GOLD } else { BLUE.with_alpha(alpha) };
            } else if a == Action::Cheat || Action::ICONS.contains(&a) && ctl.icons_ago < 1.0 {
                // The picture is the button.
                l.fill = Color::WHITE.with_alpha(if ctl.pressed(a) { 0.2 } else { 0.0 });
                l.edge = Color::NONE;
                l.text = 0.0;
            }
            if a == Action::Cheat {
                l.size *= 1.0 + 0.45 * (ctl.burst / BURST_SECS);
            }
            l.hold = ctl.hold_fill(a);
            Some(l)
        }
        OverlayPart::Bar(i) => ctl.edit.then(|| {
            let hold = ctl.reset.filter(|_| i == 2).map_or(0.0, |r| (r.1 / RESET_SECS).min(1.0));
            let edge = if i == 0 && ctl.selected.is_none() { GOLD } else { Color::WHITE.with_alpha(0.6) };
            Look { fill: Color::BLACK.with_alpha(0.45), edge, hold, ..round(bar_pos(i, s), ED_R, 1.0) }
        }),
        OverlayPart::EditBack => ctl.edit.then(|| {
            let e = EditBar::new(s);
            slab(Vec2::new(e.x + EditBar::W * 0.5, e.y), Vec2::new(EditBar::W, EditBar::H), 0.6)
        }),
        OverlayPart::PanelBack => ctl.panel().map(|g| slab(Vec2::new(g.x + ButtonsPanel::W * 0.5, g.y + ButtonsPanel::H * 0.5), Vec2::new(ButtonsPanel::W, ButtonsPanel::H), 0.92)),
        OverlayPart::MoveSize => ctl.panel().map(|g| {
            let (x, y, w, h) = g.move_size();
            let under = ctl.fingers.values().any(|f| f.zone == Zone::Panel(PanelPart::MoveSize) && ctl.panel_part(f.last) == Some(PanelPart::MoveSize));
            Look { edge: if under { GOLD } else { Color::WHITE.with_alpha(0.5) }, text: 1.0, ..slab(Vec2::new(x + w * 0.5, y + h * 0.5), Vec2::new(w, h), 0.2) }
        }),
        OverlayPart::SlideName(v) => slide_of(ctl, v).map(|(l, _)| slab(Vec2::new(l.x - 48.0, l.y), Vec2::new(80.0, 20.0), 0.0)),
        OverlayPart::SlideValue(v) => slide_of(ctl, v).map(|(l, _)| slab(Vec2::new(l.x + l.w + 36.0, l.y), Vec2::new(44.0, 20.0), 0.0)),
        OverlayPart::SlideTrack(v) => slide_of(ctl, v).map(|(l, _)| Look { fill: Color::WHITE.with_alpha(0.3), ..slab(Vec2::new(l.x + l.w * 0.5, l.y), Vec2::new(l.w, 4.0), 0.0) }),
        OverlayPart::SlideFill(v) => slide_of(ctl, v).map(|(l, now)| {
            let w = (l.at(now) - l.x).max(0.1);
            Look { fill: GOLD, ..slab(Vec2::new(l.x + w * 0.5, l.y), Vec2::new(w, 4.0), 0.0) }
        }),
        OverlayPart::SlideKnob(v) => slide_of(ctl, v).map(|(l, now)| Look { fill: Color::WHITE, ..slab(Vec2::new(l.at(now), l.y), Vec2::splat(22.0), 0.0) }),
        OverlayPart::MenuBack | OverlayPart::SkipHint | OverlayPart::Toast => None,
    }
}

/// Font size that fits the longest line of `text` in a round `d` across (the font is monospaced).
fn font_for(text: &str, d: f32) -> f32 {
    let longest = text.lines().map(|l| l.chars().count()).max().unwrap_or(1).max(1) as f32;
    (d * 0.18).clamp(8.0, 16.0).min(d * 0.82 / (0.62 * longest))
}

pub(crate) fn picture(png: &[u8]) -> Image {
    let read = Image::from_buffer(png, bevy::image::ImageType::Extension("png"), bevy::image::CompressedImageFormats::NONE, true, bevy::image::ImageSampler::linear(), bevy::asset::RenderAssetUsages::RENDER_WORLD);
    read.unwrap_or_default()
}

/// "build 12, Dec 24", from the app's Info.plist.
fn build_stamp() -> String {
    #[cfg(target_os = "ios")]
    {
        let text = unsafe { p2_ios_build_stamp() };
        if !text.is_null() {
            return unsafe { std::ffi::CStr::from_ptr(text) }.to_string_lossy().into_owned();
        }
    }
    String::from(" ")
}

/// Draws the controls where the layout says. Hidden in menus.
pub(crate) fn overlay_system(
    mut commands: Commands,
    ctl: Res<TouchCtl>,
    mut images: ResMut<Assets<Image>>,
    mut pictures: Local<Option<[Handle<Image>; 2]>>,
    mut parts: Query<(&OverlayPart, &mut Node, &mut Visibility, &mut BackgroundColor, &mut BorderColor, &mut BorderGradient)>,
    mut labels: Query<(&OverlayChild, &mut Text, &mut TextFont, &mut TextColor)>,
    mut strokes: Query<(&OverlayChild, &mut BackgroundColor), (Without<OverlayPart>, Without<Text>)>,
    mut faces: Query<(&CheatFace, &mut ImageNode)>,
) {
    if !cfg!(any(target_os = "android", target_os = "ios")) {
        return;
    }
    // The game deletes its entities on scene changes: respawn when there are no nodes.
    if parts.is_empty() {
        let faces = &*pictures.get_or_insert_with(|| [include_bytes!("art/cheat_off.png").as_slice(), include_bytes!("art/cheat_on.png")].map(|png| images.add(picture(png))));
        for p in [OverlayPart::Ring, OverlayPart::RunLine, OverlayPart::Knob, OverlayPart::TrayBack] {
            spawn_part(&mut commands, p, "", faces);
        }
        spawn_part(&mut commands, OverlayPart::RunMarker, "", faces);
        for a in Action::ALL {
            spawn_part(&mut commands, OverlayPart::Button(a), if a == Action::Camera { "" } else { a.label() }, faces);
        }
        for p in [OverlayPart::PanelBack, OverlayPart::EditBack] {
            spawn_part(&mut commands, p, "", faces);
        }
        spawn_part(&mut commands, OverlayPart::MoveSize, "MOVE & SIZE", faces);
        for v in [Bars::Opacity, Bars::Size] {
            for p in [OverlayPart::SlideTrack(v), OverlayPart::SlideFill(v), OverlayPart::SlideKnob(v)] {
                spawn_part(&mut commands, p, "", faces);
            }
            spawn_part(&mut commands, OverlayPart::SlideName(v), "OPACITY", faces);
            spawn_part(&mut commands, OverlayPart::SlideValue(v), "100%", faces);
        }
        for (i, t) in ED_BAR.iter().enumerate() {
            spawn_part(&mut commands, OverlayPart::Bar(i), t, faces);
        }
        spawn_part(&mut commands, OverlayPart::MenuBack, "BACK", faces);
        spawn_part(&mut commands, OverlayPart::SkipHint, "TAP TO SKIP", faces);
        spawn_part(&mut commands, OverlayPart::Toast, " ", faces);
        spawn_part(&mut commands, OverlayPart::Stamp, &build_stamp(), faces);
        return;
    }
    let s = &ctl.screen;
    let min = s.min_side();
    for (part, mut node, mut vis, mut bg, mut edge, mut ring) in &mut parts {
        let look = look_of(&ctl, *part);
        vis.set_if_neq(if look.is_some() { Visibility::Visible } else { Visibility::Hidden });
        let Some(l) = look else { continue };
        // Percent and VMin, not Px: they hold whatever scale the UI is drawn at.
        let vmin = |pt: f32| Val::VMin(pt / min * 100.0);
        let mut n = node.clone();
        n.left = Val::Percent(l.centre.x / s.w.max(1.0) * 100.0);
        n.top = Val::Percent(l.centre.y / s.h.max(1.0) * 100.0);
        n.width = vmin(l.size.x);
        n.height = vmin(l.size.y);
        n.margin = UiRect { left: vmin(-l.size.x * 0.5), top: vmin(-l.size.y * 0.5), ..default() };
        n.border = UiRect::all(Val::Px(if l.hold > 0.0 { 3.0 } else if l.edge == Color::NONE { 0.0 } else { 1.5 }));
        node.set_if_neq(n);
        bg.set_if_neq(BackgroundColor(l.fill));
        edge.set_if_neq(BorderColor::all(l.edge));
        ring.set_if_neq(BorderGradient(if l.hold > 0.0 {
            let end = l.hold * std::f32::consts::TAU;
            vec![ConicGradient::new(UiPosition::CENTER, vec![AngularColorStop::new(GOLD, 0.0), AngularColorStop::new(GOLD, end), AngularColorStop::new(l.edge, end)]).into()]
        } else {
            Vec::new()
        }));
    }
    for (face, mut image) in &mut faces {
        let Some(l) = look_of(&ctl, OverlayPart::Button(Action::Cheat)) else { continue };
        let on = face.0 == ctl.cheat_on;
        // (its label's strength is 0: the picture goes by the button's)
        let b = ctl.layout.button(Action::Cheat).map_or(1.0, |b| b.opacity);
        let shown = ctl.layout.button(Action::Cheat).is_some_and(|b| b.visible);
        let strong = if ctl.edit { if shown { 1.0 } else { 0.35 } } else { ctl.layout.fade * b };
        let color = Color::WHITE.with_alpha(if on { strong } else { 0.0 });
        if image.color != color {
            image.color = color;
        }
    }
    for (child, mut color) in &mut strokes {
        if let Some(l) = look_of(&ctl, child.0) {
            color.set_if_neq(BackgroundColor(Color::WHITE.with_alpha(l.text)));
        }
    }
    for (label, mut text, mut font, mut color) in &mut labels {
        let Some(l) = look_of(&ctl, label.0) else { continue };
        if label.0 == OverlayPart::Button(Action::Look) {
            let t = format!("LOOK\n{}x", ctl.layout.look_sensitivity);
            if text.0 != t {
                text.0 = t;
            }
        }
        let state = match label.0 {
            OverlayPart::SlideName(Bars::Size) => Some(ctl.selected.map_or("ALL".into(), |a| a.label().replace('\n', " "))),
            OverlayPart::SlideValue(v) => slide_of(&ctl, v).map(|(_, now)| format!("{:.0}%", now * 100.0)),
            OverlayPart::Bar(1) => Some(if ctl.selected.and_then(|a| ctl.layout.button(a)).is_some_and(|b| !b.visible) { "SHOW" } else { "HIDE" }.into()),
            OverlayPart::Button(Action::Fps) => Some(format!("FPS\n{}", ctl.layout.max_fps)),
            OverlayPart::SkipHint => Some(crate::pad::skip_hint().to_string()),
            OverlayPart::Button(Action::Gyro) => Some(format!("GYRO\n{}", ctl.layout.gyro.name().to_uppercase())),
            OverlayPart::Button(a) => crate::camera::button_name(a, ctl.camera.frozen()).map(String::from),
            _ => None,
        };
        if let Some(t) = state {
            if text.0 != t {
                text.0 = t;
            }
        }
        if let (OverlayPart::Toast, Some((t, _))) = (label.0, &ctl.toast) {
            if text.0 != *t {
                text.0 = t.clone();
            }
        }
        let size = bevy::text::FontSize::Px(match label.0 {
            OverlayPart::Toast | OverlayPart::MoveSize | OverlayPart::SlideName(_) | OverlayPart::SlideValue(_) => 12.0,
            OverlayPart::Stamp => 10.0,
            OverlayPart::Button(Action::Pause) if ctl.camera.frozen() => 18.0,
            _ => font_for(&text.0, l.size.x),
        });
        if font.font_size != size {
            font.font_size = size;
        }
        color.set_if_neq(TextColor(Color::WHITE.with_alpha(l.text)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::touch::{TouchInput, TouchPhase, touch_screen_input_system};

    const SIZE: (f32, f32) = (852.0, 393.0);

    /// Touches fed through Bevy's own system, one `frame` per step at 60 fps.
    struct Rig {
        app: App,
        ctl: TouchCtl,
        /// Keys down now.
        down: Vec<String>,
        look: Vec2,
        execs: Vec<&'static str>,
        presses: Vec<String>,
        menu: bool,
        taps: usize,
        mouse: Option<(f32, f32)>,
    }

    fn key(c: &str) -> Option<Key> {
        let l = match c {
            "MoveForward" => 'w',
            "Axis aBaseY -" => 's',
            "StrafeLeft" => 'a',
            "StrafeRight" => 'd',
            "Walking" => 'q',
            "Fire" => 'f',
            "Jump" => 'j',
            "NextWeapon" => 'n',
            _ => return None,
        };
        Key::letter(l)
    }

    impl Rig {
        fn new() -> Self {
            let mut app = App::new();
            app.init_resource::<Touches>().add_message::<TouchInput>().add_systems(Update, touch_screen_input_system);
            let mut r = Rig { app, ctl: TouchCtl::load(), down: vec![], look: Vec2::ZERO, execs: vec![], presses: vec![], menu: false, taps: 0, mouse: None };
            r.step(&[]);
            r
        }

        fn step(&mut self, touches: &[(u64, TouchPhase, Vec2)]) {
            for &(id, phase, position) in touches {
                self.app.world_mut().write_message(TouchInput { phase, position, window: Entity::PLACEHOLDER, force: None, id });
            }
            self.app.update();
            let t = self.app.world().resource::<Touches>();
            let out = frame(&mut self.ctl, t, SIZE, self.menu, 1.0 / 60.0, 1.0, &mut key);
            if self.ctl.wants_wheel() {
                let gun = |id: usize| Weapon { id, name: format!("Gun {id}"), ammo: Some(5), usable: id != 13, picture: None };
                self.ctl.open_wheel((10..20).map(gun).collect(), Some(11));
            }
            for e in out.events {
                let n = e.key.name().to_string();
                match e.action {
                    KeyAction::Press => {
                        assert!(!self.down.contains(&n), "{n} pressed twice");
                        self.presses.push(n.clone());
                        self.down.push(n);
                    }
                    KeyAction::Release => self.down.retain(|k| *k != n),
                    _ if e.key == Key::MOUSE_X => self.look.x += e.delta,
                    _ => self.look.y += e.delta,
                }
            }
            self.taps += out.tapped as usize;
            self.mouse = out.mouse;
            self.execs.extend(out.execs);
        }

        fn wait(&mut self, frames: usize) {
            for _ in 0..frames {
                self.step(&[]);
            }
        }

        fn at(&self, a: Action) -> Vec2 {
            let b = self.ctl.layout.button(a).unwrap();
            Vec2::new(b.x * SIZE.0, b.y * SIZE.1)
        }

        fn keys(&self) -> String {
            let mut k = self.down.clone();
            k.sort();
            k.concat()
        }
    }

    use TouchPhase::{Canceled, Ended, Moved, Started};

    #[test]
    fn stick_walks_where_the_thumb_lands_and_runs_on_the_marker() {
        let mut r = Rig::new();
        let p = Vec2::new(150.0, 280.0);
        r.step(&[(1, Started, p)]);
        assert_eq!(r.keys(), "", "landing doesn't move");
        r.step(&[(1, Moved, p - Vec2::Y * 40.0)]);
        assert_eq!(r.keys(), "QW");
        r.step(&[(1, Moved, p - Vec2::Y * 90.0)]);
        assert_eq!(r.keys(), "W");
        r.step(&[(1, Moved, p + Vec2::X * 50.0)]);
        assert_eq!(r.keys(), "DQ");
        r.step(&[(1, Moved, p + Vec2::Y * 50.0)]);
        assert_eq!(r.keys(), "QS");
        r.step(&[(1, Ended, p)]);
        assert_eq!(r.keys(), "");
        assert!(r.ctl.stick.is_none());
        r.ctl.layout.always_run = true;
        r.step(&[(2, Started, p)]);
        r.step(&[(2, Moved, p - Vec2::Y * 40.0)]);
        assert_eq!(r.keys(), "W");
        r.step(&[(2, Canceled, p)]);
        r.step(&[]);
        assert_eq!(r.keys(), "");
    }

    #[test]
    fn fire_looks_while_held() {
        let mut r = Rig::new();
        let p = r.at(Action::Fire);
        r.step(&[(1, Started, p)]);
        r.step(&[(1, Moved, p - Vec2::new(100.0, 0.0))]);
        assert_eq!(r.keys(), "F");
        assert_eq!(r.look, Vec2::new(-100.0, 0.0));
        r.step(&[(1, Ended, p)]);
        assert_eq!(r.keys(), "");
    }

    #[test]
    fn gyro_aims_in_play_and_with_a_finger_that_looks() {
        let mut r = Rig::new();
        let (fire, look) = (r.at(Action::Fire), Vec2::new(500.0, 200.0));
        assert_eq!(r.ctl.gyro(), (false, false, 1.5));
        r.ctl.layout.gyro = Gyro::Touch;
        assert_eq!(r.ctl.gyro(), (true, false, 1.5));
        for p in [fire, look, Vec2::new(150.0, 280.0)] {
            r.step(&[(1, Started, p)]);
            assert!(r.ctl.gyro().1, "{p}");
            r.step(&[(1, Ended, p)]);
            assert!(!r.ctl.gyro().1);
        }
        let save = r.at(Action::QuickSave);
        r.step(&[(1, Started, save)]);
        assert!(!r.ctl.gyro().1);
        r.step(&[(1, Moved, save + Vec2::Y * 90.0)]);
        r.step(&[(1, Ended, save + Vec2::Y * 90.0)]);
        r.ctl.layout.gyro = Gyro::Always;
        assert!(r.ctl.gyro().1);
        r.ctl.tray = true;
        assert_eq!(r.ctl.gyro(), (true, false, 1.5));
        r.ctl.tray = false;
        r.ctl.edit = true;
        assert!(!r.ctl.gyro().1);
        r.ctl.edit = false;
        r.ctl.in_scene = true;
        assert!(!r.ctl.gyro().0);
        r.ctl.in_scene = false;
        r.menu = true;
        r.step(&[]);
        assert!(!r.ctl.gyro().0);
        r.menu = false;
        r.step(&[]);
        r.ctl.travel();
        assert!(!r.ctl.gyro().0);
    }

    #[test]
    fn save_needs_a_hold_and_wins_over_load() {
        let mut r = Rig::new();
        let (s, l) = (r.at(Action::QuickSave), r.at(Action::QuickLoad));
        r.step(&[(1, Started, s)]);
        r.wait(5);
        r.step(&[(1, Ended, s)]);
        assert!(r.execs.is_empty(), "a tap quick saves nothing");
        assert_eq!((r.ctl.page, r.keys()), (Some((Action::QuickSave, 0)), "Escape".into()), "it opens the menu");
        r.ctl.page = None;
        r.step(&[]);
        r.step(&[(2, Started, s)]);
        r.step(&[(2, Moved, s + Vec2::Y * 80.0)]);
        r.step(&[(2, Moved, s)]);
        r.wait(30);
        assert!(r.execs.is_empty(), "sliding off cancels");
        r.step(&[(2, Ended, s)]);
        assert!(r.ctl.page.is_none());
        r.step(&[(3, Started, s), (4, Started, l)]);
        r.wait(60);
        assert_eq!(r.execs, ["QuickSave"]);
        r.step(&[(3, Ended, s), (4, Ended, l)]);
        r.step(&[(5, Started, l)]);
        r.wait(30);
        assert_eq!(r.execs, ["QuickSave", "QuickLoad"]);
    }

    #[test]
    fn menu_taps_open_the_menu_and_holds_open_the_tray() {
        let mut r = Rig::new();
        let m = r.at(Action::Pause);
        r.step(&[(1, Started, m)]);
        assert!(r.presses.is_empty());
        r.step(&[(1, Ended, m)]);
        r.step(&[]);
        assert_eq!((r.presses.len(), r.down.len()), (1, 0));
        r.step(&[(2, Started, m)]);
        r.wait(40);
        r.step(&[(2, Ended, m)]);
        assert!(r.ctl.tray && r.presses.len() == 1);
        let tray = |r: &Rig, a: Action| Vec2::from(r.ctl.screen.tray(Action::TRAY.iter().position(|t| *t == a).unwrap()));
        let run = tray(&r, Action::Run);
        r.step(&[(3, Started, run)]);
        assert!(!r.ctl.layout.always_run, "acts on lifting");
        r.step(&[(3, Ended, run)]);
        assert!(r.ctl.layout.always_run && r.ctl.tray);
        let look = tray(&r, Action::Look);
        r.step(&[(3, Started, look)]);
        r.step(&[(3, Ended, look)]);
        assert!(r.ctl.layout.look_sensitivity != 1.0);
        r.step(&[(3, Started, look)]);
        r.wait(40);
        r.step(&[(3, Ended, look)]);
        assert_eq!(r.ctl.layout.look_sensitivity, 1.0, "held: back to normal");
        r.step(&[(4, Started, Vec2::new(500.0, 200.0))]);
        assert!(!r.ctl.tray);
        r.step(&[(4, Ended, Vec2::new(500.0, 200.0))]);
        // Held, then slid onto a button.
        r.step(&[(5, Started, m)]);
        r.wait(40);
        r.step(&[(5, Moved, tray(&r, Action::Fps))]);
        r.step(&[(5, Ended, tray(&r, Action::Fps))]);
        assert!(r.ctl.layout.fps);
        assert_eq!(r.look, Vec2::ZERO);
    }

    #[test]
    fn cheat_holds_for_the_main_one_and_taps_open_the_menu() {
        let mut r = Rig::new();
        let c = r.at(Action::Cheat);
        r.step(&[(1, Started, c)]);
        r.wait(40);
        r.step(&[(1, Ended, c)]);
        assert_eq!((r.ctl.cheat_ask.take(), r.ctl.cheat_menu.is_some()), (Some(CheatAsk::Main), false));
        // FIRE lets go, and the world waits.
        let f = r.at(Action::Fire);
        r.step(&[(2, Started, f)]);
        r.step(&[(1, Started, c)]);
        r.step(&[(1, Ended, c)]);
        r.step(&[]);
        assert!(r.keys().is_empty() && r.ctl.holds_game() && r.ctl.cheat_ask.is_none());
        r.step(&[(2, Ended, f)]);
        let row = |r: &Rig, i: usize| {
            let b = r.ctl.cheat_menu.as_ref().unwrap().geo.row(i);
            Vec2::new(b.0 + b.2 * 0.5, b.1 + b.3 * 0.5)
        };
        let (a, b) = (row(&r, 0), row(&r, 3));
        r.step(&[(1, Started, b)]);
        assert!(r.ctl.cheat_ask.is_none(), "acts on lifting");
        r.step(&[(1, Ended, b)]);
        assert_eq!(r.ctl.cheat_ask.take(), Some(CheatAsk::Switch(Switch::ALL[3])));
        r.step(&[(1, Started, a)]);
        r.step(&[(1, Moved, b)]);
        r.step(&[(1, Ended, b)]);
        assert!(r.ctl.cheat_ask.is_none() && r.ctl.cheat_menu.is_some(), "slid off a row");
        let g = row(&r, Switch::ALL.len() + 2);
        r.step(&[(1, Started, g)]);
        r.step(&[(1, Ended, g)]);
        assert!(r.ctl.cheat_ask.take() == Some(CheatAsk::Gift(Gift::Medkits)) && r.ctl.cheat_menu.is_some(), "stays for more");
        r.step(&[(1, Started, f)]);
        r.step(&[]);
        r.step(&[(1, Ended, f)]);
        assert!(r.ctl.cheat_menu.is_none());
        assert_eq!(r.presses.concat(), "F", "closing it doesn't shoot");
    }

    #[test]
    fn cheats_last_row_opens_the_list_of_levels() {
        let mut r = Rig::new();
        let (c, f) = (r.at(Action::Cheat), r.at(Action::Fire));
        r.step(&[(1, Started, c)]);
        r.step(&[(1, Ended, c)]);
        let b = r.ctl.cheat_menu.as_ref().unwrap().geo.row(Switch::ALL.len() + Gift::ALL.len());
        let p = Vec2::new(b.0 + b.2 * 0.8, b.1 + b.3 * 0.5);
        r.step(&[(1, Started, p)]);
        r.step(&[(1, Ended, p)]);
        assert!(r.ctl.cheat_menu.is_none() && r.ctl.cheat_ask.is_none() && r.ctl.levels.is_open() && r.ctl.holds_game());
        // Nothing for the game while it is up, nor from the touch beside it that closes it.
        r.step(&[(1, Started, f)]);
        r.step(&[(1, Ended, f)]);
        r.wait(2);
        assert!(!r.ctl.holds_game() && r.presses.is_empty());
    }

    #[test]
    fn continue_takes_its_touches_from_the_menu_and_the_scene() {
        let mut r = Rig::new();
        r.ctl.resume.show_for_test(&r.ctl.screen);
        let p = r.ctl.resume.middle();
        for menu in [true, false] {
            (r.menu, r.ctl.can_skip) = (menu, !menu);
            r.step(&[]);
            r.step(&[(1, Started, p)]);
            assert_eq!(r.mouse, None);
            // Sliding off cancels.
            r.step(&[(1, Moved, p + Vec2::new(300.0, -100.0))]);
            r.step(&[(1, Ended, p + Vec2::new(300.0, -100.0))]);
            assert!(!r.ctl.resume.take_tap());
            r.step(&[(1, Started, p)]);
            r.step(&[(1, Ended, p)]);
            assert!(r.ctl.resume.take_tap());
            r.wait(5);
            assert!(r.presses.is_empty() && r.taps == 0 && !r.ctl.skipping());
        }
        // The last scene ends in the menu while the finger is down.
        r.step(&[(1, Started, p)]);
        (r.menu, r.ctl.can_skip) = (true, false);
        r.step(&[]);
        r.step(&[(1, Ended, p)]);
        assert!(r.ctl.resume.take_tap() && r.presses.is_empty());
        // Elsewhere the menu gets them.
        r.step(&[(1, Started, Vec2::new(500.0, 100.0))]);
        r.step(&[(1, Ended, Vec2::new(500.0, 100.0))]);
        r.wait(5);
        assert_eq!(r.taps, 1);
    }

    #[test]
    fn camera_taps_holds_and_freezes() {
        let mut r = Rig::new();
        let c = r.at(Action::Camera);
        r.step(&[(1, Started, c)]);
        r.step(&[(1, Ended, c)]);
        r.step(&[(1, Started, c)]);
        r.wait(40);
        assert!(!r.ctl.holds_game() && r.ctl.flying().0);
        r.step(&[(1, Ended, c)]);
        // Down, off the button and on: frozen, and FIRE and the stick let go.
        let (f, s) = (r.at(Action::Fire), Vec2::new(150.0, 280.0));
        r.step(&[(2, Started, f), (3, Started, s)]);
        r.step(&[(3, Moved, s - Vec2::Y * 40.0)]);
        assert_eq!(r.keys(), "FQW");
        r.step(&[(1, Started, c)]);
        for y in [15.0, 34.0, 38.0] {
            r.step(&[(1, Moved, c + Vec2::Y * y)]);
        }
        assert!(!r.ctl.holds_game());
        r.step(&[(1, Moved, c + Vec2::Y * 45.0)]);
        assert!(r.ctl.holds_game() && r.keys().is_empty());
        r.step(&[(1, Ended, c), (2, Ended, f), (3, Ended, s)]);
        // The stick and JUMP fly; what isn't shown only looks.
        r.step(&[(2, Started, r.at(Action::Kick)), (3, Started, s)]);
        r.step(&[(3, Moved, s - Vec2::Y * 60.0), (4, Started, r.at(Action::Jump))]);
        assert!(r.ctl.flying().1.distance(Vec2::Y) < 0.01 && r.ctl.flying().2 == 1.0);
        assert!(r.keys().is_empty() && r.presses.concat() == "FQW", "the Dude does nothing");
        r.step(&[(2, Ended, f), (3, Ended, s), (4, Ended, f)]);
        r.look = Vec2::ZERO;
        // The X, held or tapped: no tray, no menu.
        let x = r.at(Action::Pause);
        r.presses.clear();
        r.step(&[(1, Started, x)]);
        r.wait(40);
        assert!(!r.ctl.tray && r.ctl.camera.frozen() && r.ctl.hold_fill(Action::Pause) == 0.0);
        r.step(&[(1, Ended, x)]);
        r.wait(3);
        assert!(!r.ctl.holds_game() && r.presses.is_empty() && r.execs.is_empty());
        // Sliding down again goes back as well, and a drag still going then doesn't turn the Dude.
        let d = c + Vec2::Y * 60.0;
        r.step(&[(1, Started, c)]);
        r.step(&[(1, Moved, d)]);
        r.step(&[(1, Ended, d)]);
        assert!(r.ctl.camera.frozen());
        let free = Vec2::new(500.0, 200.0);
        r.step(&[(1, Started, c), (2, Started, free)]);
        r.look = Vec2::ZERO;
        r.step(&[(1, Moved, d), (2, Moved, free + Vec2::X * 30.0)]);
        assert!(!r.ctl.camera.frozen() && r.look == Vec2::ZERO);
        r.step(&[(2, Moved, free + Vec2::X * 60.0)]);
        assert_eq!(r.look, Vec2::ZERO);
        r.step(&[(1, Ended, d), (2, Ended, free)]);
        // A flick within a frame does too, and leaving the app ends it.
        r.step(&[(1, Started, c)]);
        r.step(&[(1, Moved, d), (1, Ended, d)]);
        assert!(r.ctl.camera.frozen());
        r.ctl.leaving = true;
        r.step(&[]);
        assert!(!r.ctl.holds_game() && r.keys() == "Escape");
        r.wait(2);
        for end in 0..3 {
            r.step(&[(1, Started, c)]);
            r.step(&[(1, Moved, d)]);
            r.step(&[(1, Ended, d)]);
            assert!(r.ctl.camera.frozen());
            match end {
                0 => r.menu = true,
                1 => r.ctl.in_scene = true,
                _ => r.ctl.travel(),
            }
            r.step(&[]);
            assert!(!r.ctl.camera.frozen(), "{end}");
            (r.menu, r.ctl.in_scene) = (false, false);
            r.step(&[]);
        }
    }

    #[test]
    fn the_trays_cheat_shows_it_switched_on_and_hides_it_with_everything_off() {
        let mut r = Rig::new();
        r.ctl.use_tray(Action::Cheats);
        assert_eq!(r.ctl.cheat_ask.take(), Some(CheatAsk::Off));
        assert!(!r.ctl.layout.button(Action::Cheat).unwrap().visible);
        r.ctl.use_tray(Action::Cheats);
        assert_eq!(r.ctl.cheat_ask.take(), Some(CheatAsk::On));
        assert!(r.ctl.layout.button(Action::Cheat).unwrap().visible);
    }

    #[test]
    fn a_menu_drag_holds_the_mouse_and_is_no_tap() {
        let mut r = Rig::new();
        r.menu = true;
        r.step(&[]);
        let p = Vec2::new(400.0, 200.0);
        let mouse = Key::LEFT_MOUSE.name().to_string();
        r.step(&[(1, Started, p)]);
        r.step(&[(1, Moved, p + Vec2::X * 40.0)]);
        r.step(&[(1, Moved, p + Vec2::X * 60.0)]);
        assert_eq!(r.down, [mouse.clone()]);
        r.step(&[(1, Ended, p + Vec2::X * 60.0)]);
        r.wait(4);
        assert!(r.down.is_empty() && r.taps == 0);
        // Slow, but still: a click.
        r.step(&[(1, Started, p)]);
        r.wait(60);
        r.step(&[(1, Ended, p)]);
        r.wait(6);
        assert_eq!((r.presses.concat(), r.taps, r.down.len()), (mouse.repeat(2), 1, 0));
        // A short drag lets go where the finger ended, not where it began.
        let end = p + Vec2::X * 90.0;
        r.step(&[(1, Started, p)]);
        r.step(&[(1, Moved, p + Vec2::X * 40.0)]);
        r.step(&[(1, Moved, end), (1, Ended, end)]);
        let mut at = Vec::new();
        for _ in 0..6 {
            r.step(&[]);
            at.push((r.mouse, r.down.len()));
        }
        let up = at.iter().position(|a| a.1 == 0).unwrap();
        assert!(up > 0 && at[up - 1] == (Some((end.x, end.y)), 1), "{at:?}");
        assert_eq!(r.taps, 1);
        // A quick flick: nothing.
        r.step(&[(1, Started, p)]);
        r.step(&[(1, Moved, p + Vec2::Y * 80.0), (1, Ended, p + Vec2::Y * 80.0)]);
        r.wait(6);
        assert_eq!((r.taps, r.down.len()), (1, 0));
    }

    #[test]
    fn a_still_finger_moves_no_button_in_the_editor() {
        let mut r = Rig::new();
        r.ctl.edit = true;
        let from = r.at(Action::Map);
        r.step(&[(1, Started, from)]);
        r.step(&[(1, Moved, from + Vec2::Y * 70.0)]);
        r.wait(30);
        assert!(r.at(Action::Map).distance(from + Vec2::Y * 70.0) < 1.0);
        r.step(&[(1, Ended, from + Vec2::Y * 70.0)]);
        let bar = |r: &Rig, i: usize| bar_pos(i, &r.ctl.screen);
        // RESET: a tap does nothing.
        r.step(&[(1, Started, bar(&r, 2))]);
        r.step(&[(1, Ended, bar(&r, 2))]);
        assert!(r.at(Action::Map).distance(from) > 10.0);
        r.step(&[(1, Started, bar(&r, 2))]);
        r.wait(45);
        r.step(&[(1, Ended, bar(&r, 2))]);
        assert!(r.at(Action::Map).distance(from) < 1.0);
    }

    #[test]
    fn buttons_panel_slides_the_opacity_and_opens_the_editor() {
        let mut r = Rig::new();
        r.ctl.tray = true;
        let b = Vec2::from(r.ctl.screen.tray(0));
        r.step(&[(1, Started, b)]);
        r.step(&[(1, Ended, b)]);
        let g = r.ctl.panel().unwrap();
        let l = g.opacity();
        r.step(&[(1, Started, Vec2::new(l.at(0.8), l.y))]);
        assert_eq!(r.ctl.layout.fade, 0.8);
        r.step(&[(1, Moved, Vec2::new(l.at(0.35), l.y + 60.0))]);
        assert_eq!(r.ctl.layout.fade, 0.35, "wherever the finger wanders");
        r.step(&[(1, Moved, Vec2::ZERO), (1, Ended, Vec2::ZERO)]);
        assert!(r.ctl.layout.fade == 0.2 && r.ctl.panel().is_some());
        // Again closes it; so does a touch elsewhere.
        r.step(&[(1, Started, b)]);
        r.step(&[(1, Ended, b)]);
        assert!(r.ctl.tray && r.ctl.panel().is_none());
        r.ctl.panel = true;
        let map = r.at(Action::Map);
        r.ctl.layout.set_position(Action::Map, 0.5, 0.5);
        r.ctl.custom = true;
        // Held: everything back.
        r.step(&[(1, Started, b)]);
        r.wait(40);
        r.step(&[(1, Ended, b)]);
        assert!(r.ctl.layout.fade == 1.0 && !r.ctl.custom && r.at(Action::Map).distance(map) < 1.0 && r.ctl.panel().is_none());
        r.step(&[(1, Started, b)]);
        r.step(&[(1, Ended, b)]);
        let (x, y, w, h) = g.move_size();
        let p = Vec2::new(x + w * 0.5, y + h * 0.5);
        r.step(&[(1, Started, p)]);
        r.step(&[(1, Ended, p)]);
        assert!(r.ctl.edit && !r.ctl.tray && r.presses.is_empty() && r.look == Vec2::ZERO);
    }

    #[test]
    fn size_is_for_the_picked_button_or_all() {
        let mut r = Rig::new();
        r.ctl.edit = true;
        let l = EditBar::new(&r.ctl.screen).size();
        let share = |r: &Rig, a: Action| (r.ctl.layout.size_of(Some(a), &r.ctl.screen) * 100.0).round();
        let slide = |r: &mut Rig, v: f32| {
            r.step(&[(1, Started, Vec2::new(l.at(1.0), l.y))]);
            r.step(&[(1, Moved, Vec2::new(l.at(v), l.y))]);
            r.step(&[(1, Ended, Vec2::new(l.at(v), l.y))]);
        };
        let fire = r.at(Action::Fire);
        r.step(&[(1, Started, fire)]);
        r.step(&[(1, Ended, fire)]);
        slide(&mut r, 1.3);
        assert_eq!((share(&r, Action::Fire), share(&r, Action::Jump)), (130.0, 100.0));
        let all = bar_pos(0, &r.ctl.screen);
        r.step(&[(1, Started, all)]);
        r.step(&[(1, Ended, all)]);
        slide(&mut r, 0.8);
        assert_eq!((share(&r, Action::Fire), share(&r, Action::Jump)), (80.0, 80.0));
        assert!(r.ctl.sizing.is_none() && r.ctl.custom);
        // The bar between its parts picks nothing under it.
        r.ctl.selected = Some(Action::Jump);
        let e = EditBar::new(&r.ctl.screen);
        r.step(&[(1, Started, Vec2::new(e.x + 40.0, e.y))]);
        r.step(&[(1, Ended, Vec2::new(e.x + 40.0, e.y))]);
        assert!(r.ctl.selected == Some(Action::Jump));
    }

    #[test]
    fn a_finger_landing_as_the_cheat_menu_opens_does_nothing() {
        let mut r = Rig::new();
        let (c, f) = (r.at(Action::Cheat), r.at(Action::Fire));
        r.step(&[(1, Started, c)]);
        r.step(&[(1, Ended, c), (2, Started, f)]);
        r.wait(3);
        assert!(r.ctl.cheat_menu.is_some() && r.presses.is_empty());
    }

    #[test]
    fn console_opens_a_command_line_that_takes_every_touch() {
        let mut r = Rig::new();
        let f = r.at(Action::Fire);
        r.step(&[(1, Started, f)]);
        assert_eq!(r.keys(), "F");
        let c = r.at(Action::Cheat);
        r.step(&[(3, Started, c)]);
        r.step(&[(3, Ended, c)]);
        let geo = r.ctl.cheat_menu.as_ref().unwrap().geo;
        let b = geo.row(geo.boxes() - 1);
        let p = Vec2::new(b.0 + b.2 * 0.5, b.1 + b.3 * 0.5);
        r.step(&[(3, Started, p)]);
        r.step(&[(3, Ended, p)]);
        assert!(std::mem::take(&mut r.ctl.want_keys) && r.ctl.cheat_menu.is_none());
        r.step(&[(1, Ended, f)]);
        for close in 0..3 {
            r.ctl.keys.open_line();
            r.step(&[]);
            assert!(r.keys().is_empty() && r.ctl.holds_game());
            r.step(&[(2, Started, f)]);
            r.wait(3);
            assert_eq!((r.keys().as_str(), r.look), ("", Vec2::ZERO));
            r.step(&[(2, Ended, f)]);
            match close {
                0 => r.menu = true,
                1 => r.ctl.leaving = true,
                _ => r.ctl.travel(),
            }
            r.step(&[]);
            r.menu = false;
            r.wait(2);
            assert!(!r.ctl.holds_game() && r.keys().is_empty(), "way {close}");
        }
        r.step(&[(1, Ended, f)]);
        r.step(&[(3, Started, f)]);
        assert_eq!(r.keys(), "F");
    }

    #[test]
    fn travel_lets_go_of_the_mouse() {
        let mut r = Rig::new();
        r.menu = true;
        let p = Vec2::new(400.0, 200.0);
        r.step(&[(1, Started, p)]);
        r.step(&[(1, Ended, p)]);
        r.step(&[]);
        assert_eq!(r.down.len(), 1);
        r.ctl.travel();
        r.menu = false;
        r.wait(2);
        assert!(r.down.is_empty());
    }

    #[test]
    fn a_touch_brings_hidden_controls_back() {
        let mut r = Rig::new();
        let p = r.at(Action::Fire);
        r.ctl.pad.hides = true;
        r.step(&[(1, Started, p)]);
        assert!(!r.ctl.pad.hides && r.presses.is_empty(), "it couldn't see FIRE");
        r.step(&[(1, Ended, p)]);
        r.step(&[(1, Started, p)]);
        assert_eq!(r.presses.len(), 1);
        // A scene's hint is seen: that tap skips it.
        let mut r = Rig::new();
        r.ctl.can_skip = true;
        r.step(&[]);
        r.ctl.pad.hides = true;
        r.step(&[(1, Started, p)]);
        r.step(&[(1, Ended, p)]);
        assert_eq!(r.ctl.skip_key(0.01), Some(true));
    }

    #[test]
    fn leaving_the_app_pauses() {
        let mut r = Rig::new();
        r.step(&[(1, Started, r.at(Action::Fire))]);
        r.ctl.leaving = true;
        r.step(&[]);
        r.step(&[]);
        assert_eq!((r.presses.concat(), r.keys()), ("FEscape".into(), String::new()));
        r.menu = true;
        r.ctl.leaving = true;
        r.wait(3);
        assert_eq!(r.presses.len(), 2, "not in a menu");
    }

    #[test]
    fn the_games_icons_move_to_their_buttons() {
        let mut r = Rig::new();
        let hint = (300.0, 4.0, 200.0, 14.0);
        let moves = r.ctl.arrange(&[hint], 1.0, 2.0);
        assert!(r.ctl.icons_ago > 1.0, "no icon seen: the buttons get their rounds back");
        assert!(hint.1 + moves[0].2 >= r.ctl.screen.row_bottom() - 0.5 && moves[0].0 == 1.0, "{moves:?}");
    }

    #[test]
    fn a_menu_opening_lets_go_of_everything() {
        let mut r = Rig::new();
        let p = Vec2::new(150.0, 280.0);
        r.step(&[(1, Started, p), (2, Started, r.at(Action::Fire))]);
        r.step(&[(1, Moved, p - Vec2::Y * 40.0)]);
        assert_eq!(r.keys(), "FQW");
        r.menu = true;
        r.step(&[]);
        assert_eq!(r.keys(), "");
    }

    #[test]
    fn editor_drops_buttons_clear_of_each_other() {
        let mut r = Rig::new();
        r.ctl.edit = true;
        let (from, to) = (r.at(Action::Map), r.at(Action::Jump));
        r.step(&[(1, Started, from)]);
        r.step(&[(1, Moved, to)]);
        assert!(r.at(Action::Map).distance(to) < 1.0);
        r.step(&[(1, Ended, to)]);
        assert!(r.at(Action::Map).distance(to) >= 52.0);
        assert!(r.presses.is_empty() && r.execs.is_empty());
    }

    /// iOS reuses a touch's id at once: after a hitch, one frame can hold the old finger's lift and
    /// the next one's landing.
    #[test]
    fn a_finger_replaced_within_a_frame_leaves_nothing_held() {
        let mut r = Rig::new();
        let p = Vec2::new(150.0, 280.0);
        r.step(&[(1, Started, p)]);
        r.step(&[(1, Moved, p - Vec2::X * 50.0)]);
        assert_eq!(r.keys(), "AQ");
        r.step(&[(1, Ended, p), (1, Started, p)]);
        r.step(&[(1, Ended, p)]);
        r.wait(3);
        assert_eq!(r.keys(), "");
    }

    #[test]
    fn the_games_icons_tap_hold_and_look() {
        let mut r = Rig::new();
        let (w, i, heart) = (r.at(Action::NextWeapon), r.at(Action::UseItem), r.at(Action::QuickHealth));
        r.step(&[(1, Started, w)]);
        assert!(r.presses.is_empty(), "acts on lifting");
        r.step(&[(1, Ended, w)]);
        r.wait(2);
        assert_eq!((r.presses.concat(), r.keys()), ("N".into(), String::new()));
        r.step(&[(1, Started, i), (1, Ended, i)]);
        r.step(&[(1, Started, i)]);
        r.wait(40);
        r.step(&[(1, Ended, i)]);
        r.step(&[(1, Started, heart)]);
        r.step(&[(1, Ended, heart)]);
        let did = ["InventoryActivate", "InventoryNext", "QuickHealth"];
        assert_eq!(r.execs, did);
        r.step(&[(1, Started, heart)]);
        r.step(&[(1, Moved, heart - Vec2::X * 30.0)]);
        r.step(&[(1, Moved, heart)]);
        r.wait(40);
        r.step(&[(1, Ended, heart)]);
        assert_eq!(r.execs, did, "a drag uses nothing");
        assert_eq!(r.look, Vec2::ZERO, "there and back");
    }

    #[test]
    fn the_wheel_opens_by_sliding_and_lifting_picks() {
        let mut r = Rig::new();
        let w = r.at(Action::NextWeapon);
        let f = r.at(Action::Fire);
        r.step(&[(1, Started, w), (2, Started, f)]);
        assert_eq!(r.keys(), "F");
        r.step(&[(1, Moved, w - Vec2::X * 12.0)]);
        r.step(&[]);
        assert!(r.ctl.wheel.is_some() && r.keys().is_empty(), "opens, and FIRE lets go");
        // Straight up from where it went down.
        r.step(&[(1, Moved, w - Vec2::Y * 40.0)]);
        let up = r.ctl.wheel.as_ref().unwrap().hot();
        assert!(matches!(up, Aim::Slice(4 | 5)), "{up:?}");
        r.step(&[(1, Moved, w)]);
        assert_eq!(r.ctl.wheel.as_ref().unwrap().hot(), Aim::Cancel, "back again: nothing");
        // Onto the wheel: the slice under the thumb.
        let on = |r: &Rig, i: usize| { let g = r.ctl.wheel.as_ref().unwrap().geo.icon(i); Vec2::new(g.0, g.1) };
        let p = on(&r, 7);
        r.step(&[(1, Moved, p)]);
        r.step(&[(1, Ended, p)]);
        assert!(r.ctl.wheel.is_none());
        assert_eq!(r.ctl.picked.take(), Some(17));
        r.step(&[(2, Ended, f)]);
        r.wait(2);
        assert_eq!((r.presses.concat(), r.keys(), r.look), ("F".into(), String::new(), Vec2::ZERO));
    }

    #[test]
    fn the_wheel_opens_by_holding_and_a_tap_picks() {
        let mut r = Rig::new();
        let w = r.at(Action::NextWeapon);
        let hold = |r: &mut Rig| {
            r.step(&[(1, Started, w)]);
            r.wait(25);
            r.step(&[(1, Moved, w + Vec2::X * 8.0)]);
            r.step(&[(1, Ended, w)]);
            assert!(r.ctl.wheel.as_ref().is_some_and(|w| w.tap_mode), "stays open");
        };
        let tap = |r: &mut Rig, p: Vec2| {
            r.step(&[(1, Started, p)]);
            r.step(&[(1, Ended, p)]);
            (r.ctl.wheel.is_some(), r.ctl.picked.take())
        };
        hold(&mut r);
        let on = |r: &Rig, i: usize| { let g = r.ctl.wheel.as_ref().unwrap().geo.icon(i); Vec2::new(g.0, g.1) };
        let (empty, held, other) = (on(&r, 3), on(&r, 1), on(&r, 8));
        assert_eq!(tap(&mut r, empty), (true, None), "no ammo");
        r.step(&[(1, Started, other), (1, Ended, other)]);
        assert_eq!((r.ctl.wheel.is_some(), r.ctl.picked.take()), (false, Some(18)), "a tap within a frame");
        hold(&mut r);
        assert_eq!(tap(&mut r, held), (false, None), "the one in hand");
        hold(&mut r);
        assert_eq!(tap(&mut r, Vec2::new(20.0, 200.0)), (false, None), "off it cancels");
        r.step(&[(1, Started, w)]);
        r.wait(25);
        r.step(&[(1, Moved, other)]);
        r.step(&[(1, Ended, other)]);
        assert_eq!((r.ctl.wheel.is_some(), r.ctl.picked.take()), (false, Some(18)), "held, then slid");
        hold(&mut r);
        r.menu = true;
        r.step(&[]);
        assert!(r.ctl.wheel.is_none() && r.presses.is_empty());
    }

    #[test]
    fn a_tap_skips_a_scene() {
        let mut r = Rig::new();
        let p = r.at(Action::Fire);
        r.step(&[(1, Started, p)]);
        r.ctl.can_skip = true;
        r.step(&[(1, Moved, p)]);
        assert_eq!(r.keys(), "", "the scene starting lets go");
        r.step(&[(1, Ended, p)]);
        assert_eq!(r.ctl.skip_key(0.01), None, "that finger skips nothing");
        r.step(&[(1, Started, p)]);
        r.step(&[(1, Ended, p)]);
        let keys: Vec<_> = std::iter::from_fn(|| r.ctl.skip_key(1.0 / 60.0)).collect();
        assert!(keys.len() > 4 && keys[0] && keys.last() == Some(&false), "{keys:?}");
        assert_eq!((r.presses.concat(), r.look), ("F".into(), Vec2::ZERO));
    }

    #[test]
    fn quick_taps_all_count() {
        let mut r = Rig::new();
        let p = r.at(Action::Fire);
        r.step(&[(1, Started, p), (1, Ended, p)]);
        assert_eq!(r.keys(), "F", "down for a frame");
        r.step(&[(1, Started, p)]);
        r.step(&[(1, Ended, p), (1, Started, p)]);
        r.step(&[(1, Ended, p)]);
        assert_eq!((r.presses.len(), r.keys()), (3, String::new()));
    }

    /// Random touches, lifts, cancels and id reuse: with no finger down, nothing stays held.
    #[test]
    fn nothing_stays_held_whatever_the_touches() {
        let mut r = Rig::new();
        let mut seed = 7u32;
        let mut rnd = |n: u32| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 8) % n
        };
        for round in 0..300 {
            let mut down = [false; 3];
            for _ in 0..12 {
                let mut ev = Vec::new();
                for _ in 0..rnd(5) {
                    let id = rnd(3) as usize;
                    let p = Vec2::new(rnd(852) as f32, rnd(393) as f32);
                    let phase = match (down[id], rnd(4)) {
                        (false, _) => Started,
                        (true, 0) => Ended,
                        (true, 1) => Canceled,
                        _ => Moved,
                    };
                    down[id] = !matches!(phase, Ended | Canceled);
                    ev.push((id as u64, phase, p));
                }
                r.menu = rnd(20) == 0;
                r.ctl.can_skip = rnd(30) == 0;
                r.ctl.edit = false;
                r.step(&ev);
            }
            let lift: Vec<_> = (0..3).filter(|i| down[*i]).map(|i| (i as u64, Ended, Vec2::ONE)).collect();
            r.menu = false;
            r.ctl.can_skip = false;
            r.step(&lift);
            r.wait(4);
            assert_eq!(r.keys(), "", "round {round}");
            assert!(r.ctl.stick.is_none() && r.ctl.fingers.is_empty());
        }
    }
}
