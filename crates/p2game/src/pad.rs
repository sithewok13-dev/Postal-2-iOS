//! Game controllers (Xbox, PlayStation, MFi), as in the Jedi Knight iOS port. `ios/src/pad.m` reads
//! the controller; what is held here goes to the game through `touchctl`, by the names of the game's
//! own commands like the touch buttons, so one place sees to it that no key stays down.
//! - Playing: the left stick moves in any direction (a small push walks), the right one looks, the
//!   buttons are in `BINDS`. The touch controls hide until the next touch.
//! - The weapon wheel: hold its button, point with a stick, let go. Let go without pointing it stays
//!   open: A picks, B closes.
//! - A scene: A or Menu skips it, if the game allows that.
//! - A menu: the D-pad or left stick goes from item to item, the right stick moves the cursor freely,
//!   A clicks, B goes back.

use bevy::math::Vec2;
use p2canvas::natives::MenuHost;
use p2input::Key;
use p2touch::Action;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use uscript::vm::{ObjId, Vm};

use crate::touchctl::{TouchCtl, TouchFrame, WALK, look_by};

/// The buttons, by their bit in `State::buttons` (the triggers' are set here).
#[derive(Clone, Copy, PartialEq, Debug)]
#[repr(usize)]
enum Btn {
    A,
    B,
    X,
    Y,
    LB,
    RB,
    Up,
    Down,
    Left,
    Right,
    L3,
    R3,
    View,
    Menu,
    LT,
    RT,
}
const BUTTONS: usize = 16;

/// What each button does while playing: its names on Xbox and PlayStation controllers, what a press
/// does (on letting go, if it has a second use), and what holding it does.
const BINDS: [(Btn, &str, &str, Action, Option<Action>); BUTTONS] = [
    (Btn::RT, "RT", "R2", Action::Fire, None),
    (Btn::LT, "LT", "L2", Action::AltFire, None),
    (Btn::A, "A", "CROSS", Action::Jump, None),
    (Btn::B, "B", "CIRCLE", Action::Crouch, None),
    // (POSTAL 2 has no use or reload key; its item key is the closest to both)
    (Btn::X, "X", "SQUARE", Action::UseItem, Some(Action::InvNext)),
    // Held: the weapon wheel.
    (Btn::Y, "Y", "TRIANGLE", Action::NextWeapon, Some(Action::NextWeapon)),
    (Btn::LB, "LB", "L1", Action::PrevWeapon, None),
    (Btn::RB, "RB", "R1", Action::Kick, None),
    (Btn::Up, "D-PAD UP", "D-PAD UP", Action::QuickHealth, None),
    (Btn::Down, "D-PAD DOWN", "D-PAD DOWN", Action::Map, None),
    (Btn::Left, "D-PAD LEFT", "D-PAD LEFT", Action::Zipper, None),
    (Btn::Right, "D-PAD RIGHT", "D-PAD RIGHT", Action::InvNext, None),
    (Btn::L3, "L3", "L3", Action::Run, None),
    (Btn::R3, "R3", "R3", Action::Holster, None),
    (Btn::View, "VIEW", "CREATE", Action::Map, Some(Action::QuickSave)),
    (Btn::Menu, "MENU", "OPTIONS", Action::Pause, None),
];
/// Seconds to hold a button for its second use, as the touch buttons.
const HOLD_SECS: f32 = 0.3;

// The sticks' numbers are the Jedi Knight port's: nothing under the inner share of a full push, all
// of it from the outer one, and the look stick's curve.
const STICK_INNER: f32 = 0.15;
const STICK_OUTER: f32 = 0.95;
const LOOK_CURVE: f32 = 1.6;
/// A full push of the look stick turns as a finger moving this many points a second.
const LOOK_SPEED: f32 = 340.0;
/// The left stick runs once pushed this far, and until it is back under the second.
const RUN_PUSH: f32 = 0.7;
const RUN_LET_GO: f32 = 0.6;
/// A trigger counts as pressed from here.
const TRIGGER_DOWN: f32 = 0.3;
/// A stick or trigger pushed this far is playing with the controller.
const ACTIVE_PUSH: f32 = 0.3;
/// On the wheel a stick points once pushed this far, until it is under the second for a moment (so
/// one let go together with the button still picks).
const WHEEL_AIM: f32 = 0.5;
const WHEEL_LET_GO: f32 = 0.3;
const WHEEL_GRACE: f32 = 0.25;
/// In menus: how far the left stick is pushed to move on, the seconds until that repeats, and how
/// fast the right one moves the cursor (points a second).
const MENU_PUSH: f32 = 0.6;
const REPEAT_FIRST: f32 = 0.4;
const REPEAT_NEXT: f32 = 0.14;
const CURSOR_SPEED: f32 = 520.0;

/// The controller, as `pad.m` fills it in.
#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(crate) struct State {
    connected: i32,
    /// The app is in front; else nothing below counts.
    active: i32,
    playstation: i32,
    buttons: u32,
    /// -1 to 1, up and right being more.
    left: [f32; 2],
    right: [f32; 2],
    triggers: [f32; 2],
}

#[cfg(target_os = "ios")]
unsafe extern "C" {
    fn p2_ios_pad(out: *mut State);
    fn p2_ios_pad_name(out: *mut std::ffi::c_char, size: i32);
}

fn poll() -> State {
    #[allow(unused_mut)]
    let mut s = State::default();
    #[cfg(target_os = "ios")]
    unsafe {
        p2_ios_pad(&mut s);
    }
    s
}

/// The maker's name for it, as far as the message's font has the letters.
fn device_name() -> String {
    #[cfg(target_os = "ios")]
    let name = {
        let mut buf = [0 as std::ffi::c_char; 64];
        unsafe { p2_ios_pad_name(buf.as_mut_ptr(), buf.len() as i32) };
        unsafe { std::ffi::CStr::from_ptr(buf.as_ptr()) }.to_string_lossy().into_owned()
    };
    #[cfg(not(target_os = "ios"))]
    let name = String::new();
    let name: String = name.chars().filter(|c| c.is_ascii() && !c.is_ascii_control()).take(32).collect();
    if name.trim().is_empty() { "Controller".into() } else { name }
}

/// A stick past its round dead zone, 0 to 1 in length.
fn shape(v: [f32; 2]) -> Vec2 {
    let v = Vec2::from(v);
    let m = v.length();
    if !m.is_finite() || m <= STICK_INNER {
        return Vec2::ZERO;
    }
    v / m * ((m - STICK_INNER) / (STICK_OUTER - STICK_INNER)).min(1.0)
}

/// The look stick's turn for this frame, as a finger's move in points (down is more).
fn look_move(stick: Vec2, dt: f32) -> Vec2 {
    let m = stick.length();
    if m <= 0.0 {
        return Vec2::ZERO;
    }
    Vec2::new(stick.x, -stick.y) * (m.powf(LOOK_CURVE) / m * LOOK_SPEED * dt.min(0.05))
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Way {
    Up,
    Down,
    Left,
    Right,
}

impl Way {
    /// On the screen, down being more.
    fn dir(self) -> Vec2 {
        match self {
            Way::Up => Vec2::NEG_Y,
            Way::Down => Vec2::Y,
            Way::Left => Vec2::NEG_X,
            Way::Right => Vec2::X,
        }
    }

    fn key(self) -> Key {
        match self {
            Way::Up => Key::UP,
            Way::Down => Key::DOWN,
            Way::Left => Key::LEFT,
            Way::Right => Key::RIGHT,
        }
    }
}

/// The item that way from the cursor: the nearest, those straight ahead first. Past the last one up
/// or down it goes round to the first.
fn next_item(from: Vec2, way: Way, items: &[Vec2]) -> Option<Vec2> {
    let d = way.dir();
    let split = |p: Vec2| ((p - from).dot(d), (p - from).dot(d.perp()).abs());
    let nearest = |v: &mut dyn Iterator<Item = (f32, Vec2)>| v.min_by(|a, b| a.0.total_cmp(&b.0)).map(|x| x.1);
    let ahead = nearest(&mut items.iter().filter_map(|&p| {
        let (along, off) = split(p);
        // (sideways only what is about level)
        let level = matches!(way, Way::Up | Way::Down) || off < along;
        (along > 2.0 && level).then_some((along + 2.0 * off, p))
    }));
    if ahead.is_some() || matches!(way, Way::Left | Way::Right) {
        return ahead;
    }
    nearest(&mut items.iter().filter_map(|&p| {
        let (along, off) = split(p);
        (along < -2.0).then_some((along + 0.01 * off, p))
    }))
}

/// The menu on the screen, in physical pixels.
#[derive(Default, Clone, Debug)]
struct Menu {
    /// A menu is up (else what has the keys is a full-screen picture, like the map).
    up: bool,
    /// The page or message box: another one has other items.
    page: Option<ObjId>,
    message: bool,
    /// The page's class, for the log.
    class: String,
    /// The middle of each thing to click.
    items: Vec<Vec2>,
    cursor: Vec2,
}

fn num(vm: &Vm, o: ObjId, name: &str) -> f32 {
    vm.get_prop(o, name).map(|v| v.as_float()).unwrap_or(0.0)
}

fn window(vm: &Vm, o: ObjId, name: &str) -> Option<ObjId> {
    vm.get_prop(o, name).and_then(|v| v.as_obj()).filter(|&w| vm.objects.get(w).is_some_and(|x| !x.deleted))
}

fn shown(vm: &Vm, o: ObjId) -> bool {
    vm.get_prop(o, "bWindowVisible").is_some_and(|v| v.as_bool())
}

/// Finds the clickable windows inside `w`, whose corner is at `at`, as far as `clip` (x0, y0, x1, y1)
/// shows them. A message box in front of it all takes over: only its own count then.
fn collect(vm: &Vm, w: ObjId, at: Vec2, clip: [f32; 4], depth: u32, out: &mut Menu) -> bool {
    let mut child = window(vm, w, "FirstChildWindow");
    let mut seen = 0;
    while let Some(c) = child.filter(|_| depth < 16 && seen < 500) {
        seen += 1;
        child = window(vm, c, "NextSiblingWindow");
        if !shown(vm, c) {
            continue;
        }
        let p = at + Vec2::new(num(vm, c, "WinLeft"), num(vm, c, "WinTop"));
        let size = Vec2::new(num(vm, c, "WinWidth"), num(vm, c, "WinHeight"));
        let inside = [clip[0].max(p.x), clip[1].max(p.y), clip[2].min(p.x + size.x), clip[3].min(p.y + size.y)];
        if inside[2] <= inside[0] || inside[3] <= inside[1] {
            continue;
        }
        let class = &vm.classes[vm.objects[c].class].name;
        let is_box = class.contains("MessageBox");
        if is_box {
            out.items.clear();
            out.page = Some(c);
            out.message = true;
        }
        if !class.contains("List") && ["Choice", "Button", "Check", "Slider", "Combo", "Edit"].iter().any(|k| class.contains(k)) {
            let mid = p + size * 0.5;
            if (inside[0]..=inside[2]).contains(&mid.x) && (inside[1]..=inside[3]).contains(&mid.y) {
                out.items.push(mid);
            }
            continue;
        }
        if collect(vm, c, p, inside, depth + 1, out) || is_box {
            return true;
        }
    }
    false
}

fn read_menu(vm: &Vm, host: &MenuHost) -> Menu {
    let mut m = Menu::default();
    let Some(root) = host.base_menu.filter(|_| host.menu_active(vm)) else { return m };
    m.up = true;
    m.page = window(vm, root, "MyMenu");
    m.class = m.page.map(|p| vm.classes[vm.objects[p].class].name.clone()).unwrap_or_default();
    collect(vm, root, Vec2::ZERO, [0.0, 0.0, num(vm, root, "WinWidth"), num(vm, root, "WinHeight")], 0, &mut m);
    let scale = Some(num(vm, root, "GUIScale")).filter(|s| *s > 0.0).unwrap_or(1.0);
    for i in &mut m.items {
        *i *= scale;
    }
    m.cursor = Vec2::new(num(vm, root, "MouseX"), num(vm, root, "MouseY")) * scale;
    m
}

/// Whom the buttons are for.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
enum Mode {
    /// Nobody: something only touch works is open (the editor, CHEAT's menu, a finger's wheel).
    #[default]
    Other,
    Play,
    Wheel,
    Scene,
    Menu,
}

#[derive(Default)]
pub(crate) struct Pad {
    state: State,
    menu: Menu,
    was_connected: bool,
    /// The message about it, for when it can be seen.
    news: Option<String>,
    mode: Mode,
    down: [bool; BUTTONS],
    prev: [bool; BUTTONS],
    /// Held since before it was for `mode`: ignored until let go. The same for the sticks.
    stale: [bool; BUTTONS],
    stick_stale: [bool; 2],
    sticks: [Vec2; 2],
    /// How far the sticks and triggers were pushed in the last frame was enough to count.
    pushed: [bool; 4],
    /// The game's keys of the buttons held.
    held: [Option<Key>; BUTTONS],
    /// Seconds held so far, of a button with a second use.
    timing: [Option<f32>; BUTTONS],
    running: bool,
    /// The wheel: a stick points at something, has done so, and how long it has been back.
    aiming: bool,
    aimed: bool,
    back_for: f32,
    /// Menus: the cursor where the controller put it, the page it was put on the first item of (and
    /// the frames until that), the way held with the seconds until it repeats, and a click to come.
    cursor: Option<Vec2>,
    page: Option<ObjId>,
    place_in: u8,
    way: Option<(Way, f32)>,
    click: Option<Vec2>,
    /// The keys the game is to see down now: `TouchCtl::sync` sees to it.
    pub(crate) keys: Vec<Key>,
    /// The way to walk: right, forward (0, or 1 in length).
    pub(crate) walk: Vec2,
    /// The wheel's button was held: open it.
    pub(crate) ask_wheel: bool,
    /// The last input was the controller's: the touch controls are hidden.
    pub(crate) hides: bool,
    /// The finger that landed in this frame brought them back: it couldn't see what it touched.
    pub(crate) blind: bool,
}

/// Whose names the game's hints use: 0 the touch buttons', 1 an Xbox controller's, 2 a PlayStation
/// one's.
static NAMES: AtomicU8 = AtomicU8::new(0);

/// The controller's button for a game command, for the game's own hints ("press ... to ...").
pub(crate) fn label_for(command: &str) -> Option<String> {
    label_as(command, NAMES.load(Relaxed))
}

/// What skips a scene.
pub(crate) fn skip_hint() -> &'static str {
    match NAMES.load(Relaxed) {
        0 => "TAP TO SKIP",
        1 => "A TO SKIP",
        _ => "CROSS TO SKIP",
    }
}

/// What takes the weapon pointed at on the wheel, or closes it. `held`: its button still is.
pub(crate) fn wheel_hint(held: bool, take: bool) -> &'static str {
    match (held, take, NAMES.load(Relaxed) == 2) {
        (true, true, _) => "let go to take",
        (true, false, _) => "let go to cancel",
        (_, true, false) => "A to take",
        (_, true, true) => "CROSS to take",
        (_, false, false) => "B to cancel",
        (_, false, true) => "CIRCLE to cancel",
    }
}

fn label_as(command: &str, names: u8) -> Option<String> {
    if names == 0 {
        return None;
    }
    let is = |a: Action| a.commands().iter().any(|c| c.eq_ignore_ascii_case(command.trim()));
    let name = |b: &(Btn, &'static str, &'static str, Action, Option<Action>)| if names == 2 { b.2 } else { b.1 };
    let tap = BINDS.iter().find(|b| is(b.3)).map(|b| name(b).to_string());
    tap.or_else(|| BINDS.iter().find(|b| b.4.is_some_and(is)).map(|b| format!("{} (HOLD)", name(b))))
}

impl Pad {
    /// Reads the controller, and the menu it is about to be used on.
    pub(crate) fn read(&mut self, vm: &Vm, host: Option<&MenuHost>, captured: bool) {
        self.state = poll();
        self.menu = host.filter(|_| captured && self.state.connected != 0).map(|h| read_menu(vm, h)).unwrap_or_default();
    }

    /// Lets go of everything; what is held now does nothing until it has been let go.
    pub(crate) fn rest(&mut self) {
        self.keys.clear();
        self.walk = Vec2::ZERO;
        self.ask_wheel = false;
        self.held = Default::default();
        self.timing = Default::default();
        self.stale = [true; BUTTONS];
        self.stick_stale = [true; 2];
        self.running = false;
        self.click = None;
        self.way = None;
    }

    fn pressed(&self, b: Btn) -> bool {
        self.down[b as usize] && !self.prev[b as usize] && !self.stale[b as usize]
    }

    fn hide(&mut self, hides: bool) {
        self.hides = hides;
        NAMES.store(if !hides { 0 } else if self.state.playstation != 0 { 2 } else { 1 }, Relaxed);
    }
}

/// One frame, from `touchctl::frame`, before the fingers. `touched`: a finger landed. `captured`: a
/// menu or a screen has the input.
#[allow(clippy::too_many_arguments)]
pub(crate) fn frame(ctl: &mut TouchCtl, touched: bool, captured: bool, dt: f32, scale: f32, resolve: &mut dyn FnMut(&str) -> Option<Key>, out: &mut TouchFrame) {
    let mut pad = std::mem::take(&mut ctl.pad);
    pad.run(ctl, touched, captured, dt, scale, resolve, out);
    ctl.pad = pad;
}

impl Pad {
    #[allow(clippy::too_many_arguments)]
    fn run(&mut self, ctl: &mut TouchCtl, touched: bool, captured: bool, dt: f32, scale: f32, resolve: &mut dyn FnMut(&str) -> Option<Key>, out: &mut TouchFrame) {
        let s = self.state;
        let connected = s.connected != 0;
        if connected != self.was_connected {
            self.was_connected = connected;
            self.rest();
            self.hide(false);
            self.news = Some(if connected { format!("{} connected", device_name()) } else { "Controller disconnected".into() });
            if let Some(n) = &self.news {
                crate::perflog::report(&format!("pad: {n}"));
            }
        }
        if !captured {
            if let Some(n) = self.news.take() {
                ctl.say(n);
            }
        }
        self.blind = touched && self.hides;
        if self.blind {
            self.hide(false);
        }
        if touched {
            self.cursor = None;
        }
        if !connected || s.active == 0 || ctl.leaving {
            self.rest();
            if ctl.pad_wheel().is_some() {
                ctl.pad_wheel_close(false);
            }
            return;
        }
        for (i, d) in self.down.iter_mut().enumerate() {
            *d = s.buttons >> i & 1 != 0;
        }
        self.down[Btn::LT as usize] = s.triggers[0] > TRIGGER_DOWN;
        self.down[Btn::RT as usize] = s.triggers[1] > TRIGGER_DOWN;
        self.sticks = [shape(s.left), shape(s.right)];
        for (stale, down) in self.stale.iter_mut().zip(self.down) {
            *stale &= down;
        }
        for (stale, v) in self.stick_stale.iter_mut().zip(self.sticks) {
            *stale &= v != Vec2::ZERO;
        }

        let mode = match () {
            _ if captured => Mode::Menu,
            _ if ctl.pad_wheel().is_some() => Mode::Wheel,
            _ if ctl.holds_game() => Mode::Other,
            _ if ctl.can_skip || ctl.in_scene => Mode::Scene,
            _ => Mode::Play,
        };
        if mode != self.mode {
            let sticks = self.stick_stale;
            let was = std::mem::replace(&mut self.mode, mode);
            self.rest();
            self.stale = self.down;
            // The walk goes on after a menu, but a stick that pointed on the wheel doesn't turn the
            // view on its way back, nor one that turned it point on the wheel.
            let wheel = was == Mode::Wheel || mode == Mode::Wheel;
            self.stick_stale = [0, 1].map(|i| (sticks[i] || wheel) && self.sticks[i] != Vec2::ZERO);
            (self.aiming, self.aimed, self.back_for) = (false, false, 0.0);
            (self.cursor, self.page, self.place_in) = (None, None, 0);
        }
        // Only touch works what is up then, so it has to show.
        if mode == Mode::Other && self.hides {
            self.hide(false);
        }
        // By pushing, not by a stick that stays where it is: a touch would hide the controls again.
        let levels = [self.sticks[0].length(), self.sticks[1].length(), s.triggers[0], s.triggers[1]];
        let now = levels.map(|l| l >= ACTIVE_PUSH);
        let moved = now.iter().zip(self.pushed).any(|(n, was)| *n && !was);
        self.pushed = now;
        let any = (0..BUTTONS).any(|i| self.down[i] && !self.prev[i] && !self.stale[i]);
        if (moved || any) && !self.hides && mode != Mode::Other {
            self.hide(true);
            ctl.pad_took_over();
        }

        self.keys.clear();
        self.walk = Vec2::ZERO;
        self.ask_wheel = false;
        match mode {
            Mode::Play => self.play(ctl, dt, scale, resolve, out),
            Mode::Wheel => self.wheel(ctl, dt),
            Mode::Menu => self.menus(ctl, dt, scale, out),
            Mode::Scene => {
                if ctl.can_skip && (self.pressed(Btn::A) || self.pressed(Btn::Menu)) {
                    ctl.pad_skip();
                } else if self.pressed(Btn::Menu) {
                    ctl.pad_menu();
                }
            }
            Mode::Other => {
                if self.pressed(Btn::B) || self.pressed(Btn::Menu) {
                    ctl.pad_close();
                }
            }
        }
        self.prev = self.down;
    }

    fn stick(&self, i: usize) -> Vec2 {
        if self.stick_stale[i] { Vec2::ZERO } else { self.sticks[i] }
    }

    fn play(&mut self, ctl: &mut TouchCtl, dt: f32, scale: f32, resolve: &mut dyn FnMut(&str) -> Option<Key>, out: &mut TouchFrame) {
        if self.pressed(Btn::Menu) {
            // (no key of ours stays down: the menu can keep the game from hearing of it)
            self.rest();
            ctl.pad_menu();
            return;
        }
        let (look, always_run) = ctl.pad_settings();
        for (b, _, _, tap, hold) in BINDS {
            let i = b as usize;
            let down = self.down[i] && !self.stale[i];
            let Some(hold) = hold else {
                if self.pressed(b) {
                    self.held[i] = ctl.pad_press(tap, resolve, out);
                } else if !down {
                    self.held[i] = None;
                }
                self.keys.extend(self.held[i]);
                continue;
            };
            if self.pressed(b) {
                self.timing[i] = Some(0.0);
            } else if let Some(t) = self.timing[i] {
                if !down {
                    self.timing[i] = None;
                    ctl.pad_press(tap, resolve, out);
                } else if t + dt < HOLD_SECS {
                    self.timing[i] = Some(t + dt);
                } else {
                    self.timing[i] = None;
                    if hold == Action::NextWeapon {
                        self.ask_wheel = true;
                    } else {
                        ctl.pad_press(hold, resolve, out);
                    }
                    if hold == Action::QuickSave {
                        ctl.say("Quick save");
                    }
                }
            }
        }
        let l = self.stick(0);
        self.running = l.length() >= if self.running { RUN_LET_GO } else { RUN_PUSH };
        self.walk = l.normalize_or_zero();
        if l != Vec2::ZERO && !self.running && !always_run {
            self.keys.extend(WALK.iter().find_map(|c| resolve(c)));
        }
        let d = look_move(self.stick(1), dt);
        if d != Vec2::ZERO {
            look_by(d, look, scale, out);
        }
    }

    fn wheel(&mut self, ctl: &mut TouchCtl, dt: f32) {
        let (l, r) = (self.stick(0), self.stick(1));
        let v = if l.length() > r.length() { l } else { r };
        if v.length() >= if self.aiming { WHEEL_LET_GO } else { WHEEL_AIM } {
            ctl.pad_wheel_aim(Some(v.x.atan2(v.y).to_degrees()));
            (self.aiming, self.aimed, self.back_for) = (true, true, 0.0);
        } else if self.aiming {
            self.back_for += dt;
            if self.back_for >= WHEEL_GRACE {
                ctl.pad_wheel_aim(None);
                self.aiming = false;
            }
        }
        let Some((tap_mode, can_take)) = ctl.pad_wheel() else { return };
        if self.pressed(Btn::B) || self.pressed(Btn::Menu) {
            ctl.pad_wheel_close(false);
        } else if !tap_mode {
            // The button that opened it is let go: that picks. Not pointed yet, or at a weapon without
            // ammo: it stays open.
            if !self.down[Btn::Y as usize] {
                match can_take {
                    Some(false) => ctl.pad_wheel_stay(),
                    None if !self.aimed => ctl.pad_wheel_stay(),
                    take => ctl.pad_wheel_close(take == Some(true)),
                }
            }
        } else if self.pressed(Btn::A) || self.pressed(Btn::Y) {
            if can_take == Some(true) {
                ctl.pad_wheel_close(true);
            } else if self.pressed(Btn::Y) {
                ctl.pad_wheel_close(false);
            }
        }
    }

    fn menus(&mut self, ctl: &mut TouchCtl, dt: f32, scale: f32, out: &mut TouchFrame) {
        let size = Vec2::new(ctl.screen.w, ctl.screen.h) * scale;
        if let Some(p) = self.click.take() {
            if ctl.resume.covers(p / scale) {
                ctl.resume.tap();
            } else {
                ctl.pad_click(p);
            }
        }
        if !self.menu.up {
            // The map and the like go away with a tap.
            if [Btn::A, Btn::B, Btn::View, Btn::Menu].iter().any(|b| self.pressed(*b)) {
                ctl.pad_click(size * 0.5);
            }
            return;
        }
        if !self.menu.items.is_empty() {
            self.menu.items.extend(ctl.resume.spot().map(|p| p * scale));
        }
        // On a new page the cursor goes to the first item, once that has found its place.
        if self.menu.page != self.page {
            self.page = self.menu.page;
            self.place_in = 4;
            self.cursor = None;
        }
        if self.place_in > 0 {
            self.place_in -= 1;
            if self.place_in == 0 && self.menu.items.is_empty() {
                crate::perflog::report(&format!("pad: found nothing to click in {}, so it gets arrow keys and ENTER (please send this log)", self.menu.class));
            }
            if self.place_in == 0 && self.hides && self.cursor.is_none() {
                self.cursor = self.first_item();
            }
        }
        let at = self.cursor.unwrap_or(self.menu.cursor);
        if let Some(way) = self.way_now(dt) {
            if self.menu.items.is_empty() {
                ctl.pad_tap(way.key());
            } else if let Some(p) = next_item(at, way, &self.menu.items) {
                self.cursor = Some(p);
            }
        }
        let r = self.stick(1);
        if r != Vec2::ZERO {
            let p = (at + look_move(r, dt) * (CURSOR_SPEED / LOOK_SPEED * scale)).clamp(Vec2::ZERO, size);
            self.cursor = Some(p);
        }
        if self.pressed(Btn::A) {
            // The mouse is there a frame before its button goes down. Not put anywhere yet (after a
            // touch, or on a new page), it goes to the first item: what is under it isn't what was meant.
            self.click = self.cursor;
            if self.cursor.is_none() {
                self.cursor = self.first_item();
                if self.cursor.is_none() {
                    ctl.pad_tap(Key::ENTER);
                }
            }
        }
        // Every frame: else it goes back to where the game's own menu keys last put it.
        if let Some(p) = self.cursor {
            out.mouse = Some(p.into());
        }
        // (the main menu has nothing to go back to)
        if (self.pressed(Btn::B) || self.pressed(Btn::Menu)) && (ctl.menu_back || self.menu.message) {
            ctl.pad_tap(Key::ESCAPE);
        }
    }

    /// The top one.
    fn first_item(&self) -> Option<Vec2> {
        self.menu.items.iter().copied().min_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)))
    }

    /// The way the D-pad or the left stick goes now: when pushed, then again and again.
    fn way_now(&mut self, dt: f32) -> Option<Way> {
        let on = |b: Btn| self.down[b as usize] && !self.stale[b as usize];
        let l = self.stick(0);
        let held = match () {
            _ if on(Btn::Up) => Some(Way::Up),
            _ if on(Btn::Down) => Some(Way::Down),
            _ if on(Btn::Left) => Some(Way::Left),
            _ if on(Btn::Right) => Some(Way::Right),
            _ if l.length() < MENU_PUSH => None,
            _ if l.y.abs() >= l.x.abs() => Some(if l.y > 0.0 { Way::Up } else { Way::Down }),
            _ => Some(if l.x > 0.0 { Way::Right } else { Way::Left }),
        };
        let (go, next) = match (held, self.way) {
            (None, _) => (None, None),
            (Some(w), Some((was, left))) if w == was => {
                if left > dt {
                    (None, Some((w, left - dt)))
                } else {
                    (Some(w), Some((w, REPEAT_NEXT)))
                }
            }
            (Some(w), _) => (Some(w), Some((w, REPEAT_FIRST))),
        };
        self.way = next;
        go
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::touch::Touches;
    use p2input::Action as KeyAction;

    struct Rig {
        ctl: TouchCtl,
        state: State,
        menu: Option<Menu>,
        down: Vec<&'static str>,
        presses: Vec<&'static str>,
        execs: Vec<&'static str>,
        look: Vec2,
        mouse: Option<(f32, f32)>,
        taps: usize,
    }

    /// The keys of a player who bound all but the map.
    fn key(c: &str) -> Option<Key> {
        let k = match c {
            "Fire" => 'f',
            "AltFire" => 'g',
            "Jump" => 'j',
            "Duck" => 'c',
            "NextWeapon" => 'n',
            "InventoryNext" => 'i',
            "InventoryActivate" => 'u',
            "Walking" => 'q',
            "DoKick" => 'k',
            _ => return None,
        };
        Key::letter(k)
    }

    impl Rig {
        fn new() -> Self {
            let mut r = Rig { ctl: TouchCtl::load(), state: State { connected: 1, active: 1, ..Default::default() }, menu: None, down: vec![], presses: vec![], execs: vec![], look: Vec2::ZERO, mouse: None, taps: 0 };
            r.step();
            r
        }

        fn step(&mut self) {
            self.ctl.pad.state = self.state;
            self.ctl.pad.menu = self.menu.clone().unwrap_or_default();
            let touches = Touches::default();
            let out = crate::touchctl::frame(&mut self.ctl, &touches, (852.0, 393.0), self.menu.is_some(), 1.0 / 60.0, 1.0, &mut key);
            if self.ctl.wants_wheel() {
                let gun = |id: usize| crate::wheel::Weapon { id, name: format!("Gun {id}"), ammo: Some(5), usable: id != 13, picture: None };
                self.ctl.open_wheel((10..20).map(gun).collect(), Some(11));
            }
            for e in out.events {
                let n = e.key.name();
                match e.action {
                    KeyAction::Press => {
                        assert!(!self.down.contains(&n), "{n} pressed twice");
                        self.presses.push(n);
                        self.down.push(n);
                    }
                    KeyAction::Release => self.down.retain(|k| *k != n),
                    _ if e.key == Key::MOUSE_X => self.look.x += e.delta,
                    _ => self.look.y += e.delta,
                }
            }
            self.execs.extend(out.execs);
            self.mouse = out.mouse;
            self.taps += out.tapped as usize;
        }

        fn wait(&mut self, frames: usize) {
            for _ in 0..frames {
                self.step();
            }
        }

        fn hold(&mut self, b: Btn, on: bool) {
            let bit = 1 << b as u32;
            self.state.buttons = if on { self.state.buttons | bit } else { self.state.buttons & !bit };
            self.step();
        }

        fn tap(&mut self, b: Btn) {
            self.hold(b, true);
            self.hold(b, false);
        }
    }

    #[test]
    fn every_button_is_in_the_table_once() {
        for (i, a) in BINDS.iter().enumerate() {
            assert!(BINDS[..i].iter().all(|b| b.0 != a.0 && b.1 != a.1 && b.2 != a.2), "{:?}", a.0);
            // What isn't a command of the game's is one of those handled here.
            assert!(!a.3.commands().is_empty() || matches!(a.3, Action::Pause | Action::Run), "{:?}", a.3);
        }
        assert_eq!(label_as("Fire", 1).as_deref(), Some("RT"));
        assert_eq!(label_as("duck", 2).as_deref(), Some("CIRCLE"));
        assert_eq!(label_as("QuickSave", 1).as_deref(), Some("VIEW (HOLD)"));
        assert_eq!(label_as("Fire", 0), None);
    }

    #[test]
    fn sticks_have_a_round_dead_zone() {
        assert_eq!(shape([0.1, 0.1]), Vec2::ZERO);
        assert_eq!(shape([f32::NAN, 0.0]), Vec2::ZERO);
        assert!((shape([0.0, 0.97]).y - 1.0).abs() < 1e-6);
        assert!(shape([0.7, 0.7]).length() <= 1.0 + 1e-6);
        let (small, full) = (look_move(Vec2::X * 0.25, 0.01).x, look_move(Vec2::X, 0.01).x);
        assert!(small > 0.0 && small < full * 0.15, "{small} {full}");
        assert!((full - LOOK_SPEED * 0.01).abs() < 1e-3);
        assert!(look_move(Vec2::Y, 0.01).y < 0.0, "up is up");
    }

    #[test]
    fn buttons_hold_the_games_keys() {
        let mut r = Rig::new();
        r.state.triggers[1] = 1.0;
        r.hold(Btn::A, true);
        r.wait(3);
        assert_eq!(r.down, ["F", "J"]);
        assert!(r.ctl.pad.hides);
        r.state.triggers[1] = 0.0;
        r.hold(Btn::A, false);
        assert!(r.down.is_empty());
        // A command without a key runs by itself.
        r.tap(Btn::Down);
        assert_eq!(r.execs, ["QuickUseMap"]);
    }

    #[test]
    fn a_second_use_needs_a_hold() {
        let mut r = Rig::new();
        r.tap(Btn::X);
        r.step();
        assert_eq!(r.presses, ["U"]);
        r.hold(Btn::X, true);
        r.wait(30);
        r.hold(Btn::X, false);
        assert_eq!(r.presses, ["U", "I"]);
        r.hold(Btn::View, true);
        r.wait(30);
        r.hold(Btn::View, false);
        assert_eq!(r.execs, ["QuickSave"]);
        assert!(r.down.is_empty());
    }

    #[test]
    fn the_left_stick_walks_and_runs() {
        let mut r = Rig::new();
        r.state.left = [0.0, 0.4];
        r.step();
        assert_eq!((r.down.clone(), r.ctl.pad.walk), (vec!["Q"], Vec2::Y));
        r.state.left = [0.7, 0.7];
        r.step();
        assert!(r.down.is_empty() && (r.ctl.pad.walk - Vec2::splat(0.5f32.sqrt())).length() < 1e-3);
        r.state.left = [0.0, 0.0];
        r.step();
        assert_eq!(r.ctl.pad.walk, Vec2::ZERO);
        r.state.right = [-1.0, 0.0];
        r.step();
        assert!(r.look.x < 0.0 && r.look.y == 0.0);
    }

    #[test]
    fn nothing_stays_held() {
        // Gone, the app left, a level loading, a menu, a scene: each with FIRE and a stick held.
        for what in 0..5 {
            let mut r = Rig::new();
            r.state.triggers[1] = 1.0;
            r.state.left = [0.0, 0.4];
            r.step();
            assert_eq!(r.down, ["F", "Q"]);
            match what {
                0 => r.state = State::default(),
                1 => r.state.active = 0,
                2 => r.ctl.travel(),
                3 => r.menu = Some(Menu { up: true, ..Default::default() }),
                _ => r.ctl.can_skip = true,
            }
            r.step();
            assert!(!r.down.contains(&"F") && r.presses.len() == 2, "{what}: {:?}", r.down);
            if what != 2 {
                assert!(r.down.is_empty() && r.ctl.pad.walk == Vec2::ZERO, "{what}: {:?}", r.down);
            }
            // Back again, FIRE still down: only a new press counts.
            r.state = State { connected: 1, active: 1, triggers: [0.0, 1.0], ..Default::default() };
            (r.menu, r.ctl.can_skip) = (None, false);
            r.wait(3);
            assert!(r.down.is_empty(), "{what}");
            r.state.triggers[1] = 0.0;
            r.step();
            r.state.triggers[1] = 1.0;
            r.step();
            assert_eq!(r.down, ["F"], "{what}");
        }
    }

    #[test]
    fn the_wheel_picks_by_letting_go() {
        let mut r = Rig::new();
        r.hold(Btn::Y, true);
        r.state.right = [0.0, 1.0];
        r.wait(20);
        assert!(r.ctl.pad_wheel().is_some() && r.ctl.holds_game());
        assert!(r.presses.is_empty(), "no next weapon too");
        // The stick was turning the view: it has to come back first.
        assert_eq!(r.ctl.pad_wheel().unwrap().1, None);
        r.state.right = [0.0, 0.0];
        r.step();
        r.state.right = [0.2, 1.0];
        r.step();
        assert_eq!(r.ctl.pad_wheel().unwrap().1, Some(true));
        r.hold(Btn::Y, false);
        assert!(r.ctl.wheel.is_none() && r.ctl.picked == Some(15), "{:?}", r.ctl.picked);
        // And the view stays where it is until the stick has rested.
        r.look = Vec2::ZERO;
        r.wait(2);
        assert_eq!(r.look, Vec2::ZERO);
        // Not pointed: it stays, and B closes it without crouching.
        (r.ctl.picked, r.state.right) = (None, [0.0, 0.0]);
        r.hold(Btn::Y, true);
        r.wait(20);
        r.hold(Btn::Y, false);
        assert!(r.ctl.pad_wheel().is_some_and(|w| w.0));
        r.tap(Btn::B);
        assert!(r.ctl.wheel.is_none() && r.ctl.picked.is_none() && r.presses.is_empty());
        r.tap(Btn::Y);
        r.step();
        assert_eq!(r.presses, ["N"]);
    }

    #[test]
    fn a_or_menu_skips_a_scene() {
        for b in [Btn::A, Btn::Menu] {
            let mut r = Rig::new();
            r.ctl.can_skip = true;
            r.step();
            r.hold(b, true);
            assert_eq!(r.ctl.skip_key(0.01), Some(true));
            r.ctl.can_skip = false;
            r.wait(3);
            assert!(r.presses.is_empty());
        }
        let mut r = Rig::new();
        r.ctl.in_scene = true;
        r.step();
        r.tap(Btn::A);
        assert!(r.ctl.skip_key(0.01).is_none() && r.presses.is_empty());
        r.tap(Btn::Menu);
        r.step();
        assert_eq!((r.presses.clone(), r.down.len()), (vec!["Escape"], 0));
    }

    #[test]
    fn b_closes_whatever_a_finger_opened() {
        for what in 0..3 {
            let mut r = Rig::new();
            r.tap(Btn::A);
            match what {
                0 => r.ctl.levels.ask(),
                1 => r.ctl.keys.open_line(),
                _ => {
                    r.ctl.camera.slid(Vec2::new(0.0, 60.0));
                }
            }
            r.wait(2);
            assert!(r.ctl.holds_game() && !r.ctl.pad.hides, "{what}");
            r.presses.clear();
            r.tap(Btn::B);
            r.wait(2);
            assert!(!r.ctl.holds_game() && r.presses.is_empty() && r.down.is_empty(), "{what}");
        }
    }

    #[test]
    fn a_picks_continue() {
        let mut r = Rig::new();
        r.ctl.resume.show_for_test(&r.ctl.screen);
        let p = r.ctl.resume.middle();
        r.tap(Btn::Menu);
        r.menu = Some(Menu { up: true, page: Some(1), items: vec![Vec2::new(p.x, p.y - 80.0)], ..Default::default() });
        r.wait(5);
        r.tap(Btn::Down);
        r.presses.clear();
        r.tap(Btn::A);
        r.wait(5);
        assert!(r.ctl.resume.take_tap() && r.presses.is_empty() && r.taps == 0);
    }

    #[test]
    fn menus_go_from_item_to_item() {
        let mut r = Rig::new();
        let items = vec![Vec2::new(400.0, 100.0), Vec2::new(410.0, 140.0), Vec2::new(390.0, 180.0)];
        r.tap(Btn::Menu);
        r.menu = Some(Menu { up: true, page: Some(1), items, ..Default::default() });
        r.ctl.menu_back = true;
        r.wait(4);
        assert_eq!(r.mouse, Some((400.0, 100.0)), "it starts on the first");
        r.tap(Btn::Down);
        assert_eq!(r.ctl.pad.cursor, Some(Vec2::new(410.0, 140.0)));
        r.state.left = [0.0, -1.0];
        r.step();
        r.state.left = [0.0, 0.0];
        r.step();
        r.tap(Btn::Down);
        assert_eq!(r.ctl.pad.cursor, Some(Vec2::new(400.0, 100.0)), "round to the first");
        r.presses.clear();
        r.tap(Btn::A);
        r.wait(5);
        assert_eq!((r.presses.clone(), r.taps, r.down.len()), (vec!["LeftMouse"], 1, 0));
        r.tap(Btn::B);
        r.step();
        assert_eq!((r.presses.clone(), r.down.len()), (vec!["LeftMouse", "Escape"], 0));
        // Without items it knows: the keys.
        r.presses.clear();
        r.menu = Some(Menu { up: true, page: Some(2), ..Default::default() });
        r.wait(5);
        r.tap(Btn::Down);
        r.tap(Btn::A);
        r.step();
        assert_eq!(r.presses, ["Down", "Enter"]);
        // The map: a tap, so it closes.
        r.menu = Some(Menu::default());
        r.step();
        r.tap(Btn::B);
        r.wait(5);
        assert_eq!((r.taps, r.down.len()), (2, 0));
    }

    #[test]
    fn a_first_a_shows_where_the_cursor_is() {
        // The menu was opened by touch: A doesn't click whatever was touched last.
        let mut r = Rig::new();
        r.menu = Some(Menu { up: true, page: Some(1), items: vec![Vec2::new(400.0, 100.0)], cursor: Vec2::new(400.0, 300.0), ..Default::default() });
        r.wait(6);
        assert_eq!(r.mouse, None, "a menu used by touch keeps its own cursor");
        r.tap(Btn::A);
        r.wait(5);
        assert_eq!((r.taps, r.mouse), (0, Some((400.0, 100.0))));
        r.tap(Btn::A);
        r.wait(5);
        assert_eq!((r.taps, r.mouse), (1, Some((400.0, 100.0))), "and it stays there");
    }

    #[test]
    fn items_beside_are_level() {
        let items = [Vec2::new(100.0, 100.0), Vec2::new(300.0, 110.0), Vec2::new(120.0, 200.0)];
        assert_eq!(next_item(items[0], Way::Right, &items), Some(items[1]));
        assert_eq!(next_item(items[1], Way::Right, &items), None);
        assert_eq!(next_item(items[0], Way::Down, &items), Some(items[2]));
        assert_eq!(next_item(items[0], Way::Up, &items), Some(items[2]));
        assert_eq!(next_item(items[0], Way::Up, &[]), None);
    }
}
