//! Touch controls, as in the Half-Life, DOOM 3 and Jedi Knight iOS ports (the layout and its
//! numbers are in `p2touch`). Touches become the same events the keyboard and mouse produce, so the
//! player's own bindings decide what each control does:
//! - The move stick appears where the left thumb lands. It walks (holding the game's walk key), and
//!   runs once pushed onto the marker above it, or always with RUN on.
//! - A drag anywhere else looks, also one that starts on FIRE or the buttons round it.
//! - The game's own icons are buttons: weapon (tap: next, hold: previous), item (tap: use, hold: next
//!   one) and heart (tap: heal). They act on lifting; a drag from one looks instead.
//! - SAVE and LOAD: a tap opens the game's own page, a hold (a ring filling round them) quick saves
//!   or loads; sliding off cancels.
//! - MENU: a tap opens the game's menu, a hold its tray (CHEAT, EDIT, FPS, LOOK speed, RUN).
//! - While a menu is up every tap is a click at its position (dragging does nothing).
//! On desktop there are no touches, so nothing here runs.

use std::collections::HashMap;

use bevy::input::touch::Touches;
use bevy::prelude::*;
use p2input::bevy_map::InputEvent;
use p2input::{Action as KeyAction, Key};
use p2touch::{Action, Layout, Screen};

/// The walk key's names in the game's bindings (`Shift=Walking`).
const WALK: [&str; 2] = ["Walking", "Button bRun"];
/// The stick's ways: the usual names of the game's bindings, then the axis they move, so a way is
/// found whatever its name is (see `Frontend::command_key`).
const FORWARD: [&str; 2] = ["MoveForward", "Axis aBaseY +"];
const BACK: [&str; 3] = ["MoveBackward", "MoveBack", "Axis aBaseY -"];
const LEFT: [&str; 2] = ["StrafeLeft", "Axis aStrafe -"];
const RIGHT: [&str; 2] = ["StrafeRight", "Axis aStrafe +"];
/// Looking up and down against across, as in the other ports (0.40 to 0.49).
const LOOK_Y: f32 = 0.82;
/// A press that stays this close (px) and this short (s) is a tap.
const TAP_SLOP_PX: f32 = 24.0;
/// A finger that moves this far (points) from one of the game's icons is looking, not tapping it.
const ICON_SLOP: f32 = 14.0;
const TAP_MAX_SECS: f32 = 0.5;

#[derive(Clone, Copy, PartialEq)]
enum Zone {
    MenuBack,
    Menu,
    Button(Action),
    Tray(Action),
    Stick,
    Look,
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

/// Editor toolbar: label and centre x (fraction of the screen's width).
const ED_R: f32 = 22.0;
const ED_BAR: [(&str, f32); 5] = [("-", 0.30), ("+", 0.40), ("RESET", 0.50), ("HIDE", 0.60), ("DONE", 0.70)];

fn bar_pos(i: usize, s: &Screen) -> Vec2 {
    Vec2::new(ED_BAR[i].1 * s.w, s.top_row() + p2touch::TOP_R + 14.0 + ED_R)
}

struct PendingTap {
    pos: (f32, f32),
    frame: u8,
}

#[derive(Resource)]
pub(crate) struct TouchCtl {
    layout: Layout,
    /// The layout was changed (or read from the file): keep it, whatever the screen.
    custom: bool,
    screen: Screen,
    fingers: HashMap<u64, Finger>,
    /// Queued menu tap: moves mouse first, then presses on frame 1 and releases on frame 3
    /// (UWindow ignores Press+Release on the same frame).
    pending_tap: Option<PendingTap>,
    /// Layout editor on: touches move/resize controls instead of playing.
    edit: bool,
    selected: Option<Action>,
    drag: Option<(u64, Action)>,
    /// MENU's tray is open.
    tray: bool,
    /// Keys tapped this frame: down for it, up at the next.
    taps: Vec<Key>,
    /// Keys the game was told are down. Every frame ends by making them the ones held by fingers
    /// (and tapped) at that moment, so none can stay down on its own.
    down: Vec<Key>,
    /// SAVE or LOAD was tapped: the menu is opening, to go to that page (and for how many frames).
    pub(crate) page: Option<(Action, u32)>,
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
            tray: false,
            taps: Vec::new(),
            down: Vec::new(),
            page: None,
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
    }

    /// Tells the game about the keys that changed: see `down`.
    fn sync(&mut self, out: &mut TouchFrame) {
        let mut want: Vec<Key> = std::mem::take(&mut self.taps);
        want.extend(self.fingers.values().flat_map(|f| f.keys.iter().copied()));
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
        let tap = (f.last - f.start).length() <= TAP_SLOP_PX && f.age <= TAP_MAX_SECS;
        match f.zone {
            Zone::Stick => self.stick = None,
            Zone::Button(Action::Pause) if !f.done => self.taps.push(Key::ESCAPE),
            Zone::Button(a @ (Action::QuickSave | Action::QuickLoad)) if !f.done => {
                self.taps.push(Key::ESCAPE);
                self.page = Some((a, 0));
            }
            Zone::Button(a) if Action::ICONS.contains(&a) && !f.done => {
                self.press(a, resolve, out);
            }
            Zone::MenuBack if tap => self.taps.push(Key::ESCAPE),
            Zone::Menu if tap => {
                let pos = (f.last.x * scale, f.last.y * scale);
                out.mouse = Some(pos);
                // Flush any previous tap that already pressed before starting a new one.
                if self.pending_tap.take().is_some_and(|t| t.frame >= 1) {
                    out.events.push(ev(Key::LEFT_MOUSE, KeyAction::Release, 0.0));
                }
                // Queue Press on frame +1 and Release on frame +3 so UWindow updates MouseWindow first.
                self.pending_tap = Some(PendingTap { pos, frame: 0 });
            }
            _ => {}
        }
    }

    /// The game's top text (hints) moves under the top row: strip's bottom and right end, in
    /// physical pixels. None while the row isn't shown.
    pub(crate) fn text_strip(&self, scale: f32) -> Option<(f32, f32)> {
        let on = cfg!(any(target_os = "android", target_os = "ios")) && !self.menu;
        on.then(|| (self.screen.row_bottom() * scale, (self.screen.icons_left() - 4.0) * scale))
    }

    pub(crate) fn shows_fps(&self) -> bool {
        self.layout.fps && !self.menu
    }

    /// The screen changed (or its safe area became known): lay the controls out for it.
    fn set_screen(&mut self, (w, h): (f32, f32)) {
        let [left, right, top, bottom] = safe_area();
        let screen = Screen { w, h, left, right, top, bottom };
        if screen != self.screen {
            self.screen = screen;
            if !self.custom {
                self.layout = Layout::standard(&screen);
            }
        }
    }

    fn save_layout(&mut self) {
        self.custom = true;
        let Some(path) = layout_path() else { return };
        if let Err(e) = std::fs::write(&path, self.layout.to_text()) {
            eprintln!("touch_layout.txt: {e}");
        }
        self.mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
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
        match Layout::from_text(&text, Layout::standard(&self.screen)) {
            Ok(l) => {
                self.layout = l;
                self.custom = true;
            }
            Err(e) => eprintln!("touch_layout.txt: {e}; keeping the layout as it was"),
        }
    }

    fn pressed(&self, a: Action) -> bool {
        self.fingers.values().any(|f| f.zone == Zone::Button(a) || f.zone == Zone::Tray(a))
    }

    /// How full a button's hold ring is (0..1).
    fn hold_fill(&self, a: Action) -> f32 {
        let Some(secs) = a.hold_secs() else { return 0.0 };
        let held = self.fingers.values().filter(|f| f.zone == Zone::Button(a) && !f.done).map(|f| f.age / secs);
        held.fold(0.0, f32::max).min(1.0)
    }
}

pub(crate) struct TouchFrame {
    pub(crate) events: Vec<InputEvent>,
    /// Cursor position to use this frame (menus follow the finger).
    pub(crate) mouse: Option<(f32, f32)>,
    /// Commands to run directly (tap buttons without a bound key).
    pub(crate) execs: Vec<&'static str>,
    /// The cheat/dev menu button was tapped.
    pub(crate) cheats: bool,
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
    let label = Action::label_for(command)?;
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
    ctl.set_screen(size);
    ctl.reload_if_changed(dt);
    let screen = ctl.screen;
    let mut out = TouchFrame { events: Vec::new(), mouse: None, execs: Vec::new(), cheats: false };
    PLAYING.store(!menu, std::sync::atomic::Ordering::Relaxed);
    // A menu opening (or closing) mid-touch must not leave keys held: the matching release would
    // arrive while the game no longer listens (the character kept walking by itself).
    if menu != was_menu {
        ctl.release_all();
    }
    if menu {
        ctl.edit = false;
    }
    if ctl.edit {
        edit_frame(ctl, touches);
        ctl.sync(&mut out);
        return out;
    }

    // Advance any in-flight multi-frame menu tap (Move -> Press -> Release across frames).
    if let Some(mut tap) = ctl.pending_tap.take() {
        if menu {
            out.mouse = Some(tap.pos);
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
                }
            }
        } else if tap.frame >= 1 {
            // The menu closed on the press: LEFT_MOUSE is also Fire, so it must not stay down.
            out.events.push(ev(Key::LEFT_MOUSE, KeyAction::Release, 0.0));
        }
    }

    // Lifted fingers, before the new ones: iOS gives a lifted finger's id to the next one at once, so
    // one frame can hold both.
    let lifted: Vec<u64> = touches.iter_just_released().map(|t| t.id()).collect();
    for id in lifted {
        if let Some(f) = ctl.fingers.remove(&id) {
            ctl.lift(f, scale, resolve, &mut out);
        }
    }

    // New fingers: which zone they start in.
    for t in touches.iter_just_pressed() {
        let p = t.position();
        // (an old finger with this id was canceled within the frame)
        if ctl.fingers.remove(&t.id()).is_some_and(|f| f.zone == Zone::Stick) {
            ctl.stick = None;
        }
        let tray = if ctl.tray { screen.tray_hit(p.x, p.y) } else { None };
        let zone = if menu && ctl.menu_back && p.x < w * 0.15 && p.y < h * 0.20 {
            Zone::MenuBack
        } else if menu {
            out.mouse = Some((p.x * scale, p.y * scale));
            Zone::Menu
        } else if let Some(a) = tray {
            Zone::Tray(a)
        } else if let Some(a) = ctl.layout.hit(p.x, p.y, w, h) {
            Zone::Button(a)
        } else if p.x < w * p2touch::STICK_ZONE && ctl.stick.is_none() {
            ctl.stick = Some(Stick { centre: p, thumb: Vec2::ZERO, marker: p2touch::run_marker(p.y, &screen), running: false });
            Zone::Stick
        } else {
            Zone::Look
        };
        let mut f = Finger { zone, start: p, last: p, age: 0.0, done: false, keys: Vec::new() };
        match zone {
            Zone::Tray(Action::Edit) => {
                ctl.release_all();
                ctl.edit = true;
                ctl.selected = None;
                ctl.sync(&mut out);
                return out;
            }
            Zone::Tray(Action::Cheats) => {
                out.cheats = true;
                ctl.tray = false;
            }
            Zone::Tray(Action::Run) => {
                ctl.layout.always_run = !ctl.layout.always_run;
                ctl.save_layout();
            }
            Zone::Tray(Action::Fps) => {
                ctl.layout.fps = !ctl.layout.fps;
                ctl.save_layout();
            }
            Zone::Tray(Action::Look) => {
                ctl.layout.next_look();
                ctl.save_layout();
            }
            // A touch off the open tray closes it, and still acts (MENU's only closes it).
            Zone::Button(Action::Pause) => {
                f.done = ctl.tray;
                ctl.tray = false;
            }
            Zone::Button(a) => {
                ctl.tray = false;
                if a.hold_secs().is_none() && !Action::ICONS.contains(&a) {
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
    for t in touches.iter() {
        let p = t.position();
        let Some(f) = ctl.fingers.get_mut(&t.id()) else { continue };
        f.age += dt;
        let d = p - f.last;
        f.last = p;
        if matches!(f.zone, Zone::Button(a) if Action::ICONS.contains(&a)) && p.distance(f.start) > ICON_SLOP {
            f.zone = Zone::Look;
        }
        let mut look = f.zone == Zone::Look;
        match f.zone {
            Zone::Menu => out.mouse = Some((p.x * scale, p.y * scale)),
            Zone::Stick => {
                let Some(st) = ctl.stick.as_mut() else { continue };
                let off = p - st.centre;
                let always = ctl.layout.always_run;
                st.running = !always && st.marker.is_some() && p2touch::on_run_marker(off.x, off.y, st.running);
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
                if let Some(secs) = a.hold_secs().filter(|_| !f.done) {
                    if ctl.layout.hit(p.x, p.y, w, h) != Some(a) {
                        f.done = true;
                    } else if f.age >= secs {
                        f.done = true;
                        held_now.push(a);
                    }
                }
            }
            _ => {}
        }
        if look && d != Vec2::ZERO {
            let g = ctl.layout.look_sensitivity;
            // On iOS we lower UIView.contentScaleFactor (e.g. 3.0 -> 1.5) to cut GPU
            // fillrate; keep camera look delta independent of render scale.
            let look_scale = if cfg!(target_os = "ios") { 3.0 } else { scale };
            out.events.push(ev(Key::MOUSE_X, KeyAction::Axis, d.x * g * look_scale));
            out.events.push(ev(Key::MOUSE_Y, KeyAction::Axis, -d.y * g * look_scale * LOOK_Y));
        }
    }
    // Both held at once: SAVE wins, so a slip can't throw away progress.
    let saving = ctl.pressed(Action::QuickSave);
    for a in held_now {
        match a {
            Action::Pause => ctl.tray = true,
            Action::QuickLoad if saving => {}
            _ => {
                ctl.press(a.held(), resolve, &mut out);
            }
        }
    }

    // Fingers no longer down: one that came and went within this frame is a tap; any other was
    // canceled by the system (Control Center, edge swipes, alerts) or its lift was missed.
    let gone: Vec<u64> = ctl.fingers.keys().copied().filter(|id| touches.get_pressed(*id).is_none()).collect();
    for id in gone {
        let Some(f) = ctl.fingers.remove(&id) else { continue };
        if touches.just_released(id) {
            ctl.lift(f, scale, resolve, &mut out);
        } else if f.zone == Zone::Stick {
            ctl.stick = None;
        }
    }
    ctl.sync(&mut out);
    out
}

/// Layout editor: drag a button to move it, tap it to select it, then use the toolbar to resize,
/// hide or reset. Nothing reaches the game while it is on.
fn edit_frame(ctl: &mut TouchCtl, touches: &Touches) {
    let s = ctl.screen;
    let bar: Vec<(f32, f32, f32)> = (0..ED_BAR.len()).map(|i| bar_pos(i, &s)).map(|c| (c.x, c.y, ED_R)).collect();
    for t in touches.iter_just_pressed() {
        let p = t.position();
        if let Some(i) = (0..ED_BAR.len()).find(|&i| p.distance(bar_pos(i, &s)) <= ED_R + p2touch::TOUCH_SLOP) {
            match i {
                0 | 1 => {
                    if let Some(a) = ctl.selected {
                        ctl.layout.scale_button(a, if i == 0 { 0.9 } else { 1.1 });
                        ctl.layout.settle(a, &s, &bar);
                    }
                }
                2 => {
                    // The places and sizes only: LOOK and RUN stay.
                    ctl.layout.buttons = Layout::standard(&s).buttons;
                    ctl.selected = None;
                    ctl.drag = None;
                }
                3 => {
                    // (never MENU: it is the way back here)
                    if let Some(a) = ctl.selected.filter(|a| *a != Action::Pause) {
                        let shown = ctl.layout.button(a).is_some_and(|b| b.visible);
                        ctl.layout.set_visible(a, !shown);
                        if !shown {
                            ctl.layout.settle(a, &s, &bar);
                        }
                    }
                }
                _ => {
                    ctl.edit = false;
                    ctl.drag = None;
                }
            }
            ctl.save_layout();
        } else if ctl.drag.is_none() {
            ctl.selected = ctl.layout.hit_any(p.x, p.y, s.w, s.h);
            ctl.drag = ctl.selected.map(|a| (t.id(), a));
        }
    }
    if let Some((id, a)) = ctl.drag {
        if let Some(t) = touches.get_pressed(id) {
            // By the finger's travel, so a button doesn't jump under it.
            let d = t.delta();
            if let Some(b) = ctl.layout.button(a).cloned() {
                ctl.layout.set_position(a, b.x + d.x / s.w, b.y + d.y / s.h);
            }
        } else {
            ctl.drag = None;
            ctl.layout.settle(a, &s, &bar);
            ctl.save_layout();
        }
    }
}

// --- On-screen controls (mobile only) ----------------------------------------------------------

/// What one overlay node draws.
#[derive(Component, Clone, Copy, PartialEq)]
pub(crate) enum OverlayPart {
    Ring,
    Knob,
    RunLine,
    RunMarker,
    TrayBack,
    Button(Action),
    /// Editor toolbar button.
    Bar(usize),
    MenuBack,
}

/// Text children of the parts, which survive level teardown along with their parents.
#[derive(Component)]
pub(crate) struct OverlayChild(OverlayPart);

const BLUE: Color = Color::srgb(0.47, 0.78, 1.0);
const GOLD: Color = Color::srgb(1.0, 0.8, 0.3);

fn spawn_part(commands: &mut Commands, part: OverlayPart, text: &str) {
    let node = Node {
        position_type: PositionType::Absolute,
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        border: UiRect::all(Val::Px(1.5)),
        border_radius: BorderRadius::MAX,
        ..default()
    };
    let z = GlobalZIndex(match part {
        OverlayPart::Button(a) if !Action::TRAY.contains(&a) => 1000,
        OverlayPart::TrayBack => 1001,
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

/// The part's look, or None when it is hidden.
fn look_of(ctl: &TouchCtl, part: OverlayPart) -> Option<Look> {
    let s = &ctl.screen;
    if part == OverlayPart::MenuBack {
        return ctl.menu_back.then(|| Look { size: Vec2::new(84.0, 44.0), ..round(Vec2::new(s.w * 0.075, s.h * 0.10), 22.0, 1.0) });
    }
    if ctl.menu {
        return None;
    }
    let strength = |on: bool| if on { 1.0 } else { p2touch::IDLE_ALPHA };
    match part {
        OverlayPart::Ring => ctl.stick.map(|st| round(st.centre, p2touch::STICK_RADIUS, 0.8)),
        OverlayPart::Knob => ctl.stick.map(|st| {
            let at = match st.marker {
                Some(d) if st.running => st.centre - Vec2::Y * d,
                _ => st.centre + st.thumb,
            };
            Look { fill: Color::WHITE.with_alpha(0.35), ..round(at, p2touch::STICK_KNOB, 1.0) }
        }),
        OverlayPart::RunLine | OverlayPart::RunMarker => {
            let st = ctl.stick.filter(|_| !ctl.layout.always_run)?;
            let d = st.marker?;
            let a = strength(st.running);
            if part == OverlayPart::RunMarker {
                let fill = if st.running { BLUE.with_alpha(0.55) } else { Color::BLACK.with_alpha(0.35 * a) };
                return Some(Look { fill, ..round(st.centre - Vec2::Y * d, p2touch::RUN_R, a) });
            }
            let len = d - p2touch::RUN_R - p2touch::STICK_RADIUS;
            let centre = st.centre - Vec2::Y * (p2touch::STICK_RADIUS + len * 0.5);
            let fill = if st.running { BLUE.with_alpha(0.95) } else { Color::WHITE.with_alpha(0.45 * a) };
            (len > 1.0).then(|| Look { centre, size: Vec2::new(2.0, len), fill, edge: Color::NONE, hold: 0.0, text: 0.0 })
        }
        OverlayPart::TrayBack => ctl.tray.then(|| {
            let (a, b) = (Vec2::from(s.tray(0)), Vec2::from(s.tray(Action::TRAY.len() - 1)));
            let r = p2touch::TOP_R + 6.0;
            Look { centre: (a + b) * 0.5, size: Vec2::new(b.x - a.x + 2.0 * r, 2.0 * r), fill: Color::BLACK.with_alpha(0.45), edge: Color::NONE, hold: 0.0, text: 0.0 }
        }),
        OverlayPart::Button(a) => {
            if let Some(i) = Action::TRAY.iter().position(|t| *t == a) {
                let lit = a == Action::Run && ctl.layout.always_run || a == Action::Fps && ctl.layout.fps;
                let l = round(s.tray(i).into(), p2touch::TOP_R, 1.0);
                return ctl.tray.then(|| if lit { Look { fill: BLUE.with_alpha(0.55), ..l } } else { l });
            }
            let b = ctl.layout.button(a).filter(|b| b.visible || ctl.edit)?;
            let alpha = if ctl.edit { if b.visible { 0.9 } else { 0.35 } } else { strength(ctl.pressed(a)) * b.opacity };
            let mut l = round(Vec2::new(b.x * s.w, b.y * s.h), b.size * s.min_side() * 0.5, alpha);
            if ctl.edit {
                l.edge = if ctl.selected == Some(a) { GOLD } else { BLUE.with_alpha(alpha) };
            } else if s.on_icon(b) {
                // Only a ring: the game's icon shows through.
                l.fill = Color::WHITE.with_alpha(if ctl.pressed(a) { 0.2 } else { 0.0 });
                l.text = 0.0;
            }
            l.hold = ctl.hold_fill(a);
            Some(l)
        }
        OverlayPart::Bar(i) => ctl.edit.then(|| Look { fill: Color::BLACK.with_alpha(0.6), ..round(bar_pos(i, s), ED_R, 1.0) }),
        OverlayPart::MenuBack => None,
    }
}

/// Font size that fits the longest line of `text` in a round `d` across (the font is monospaced).
fn font_for(text: &str, d: f32) -> f32 {
    let longest = text.lines().map(|l| l.chars().count()).max().unwrap_or(1).max(1) as f32;
    (d * 0.18).clamp(8.0, 16.0).min(d * 0.82 / (0.62 * longest))
}

/// Draws the controls where the layout says. Hidden in menus.
pub(crate) fn overlay_system(
    mut commands: Commands,
    ctl: Res<TouchCtl>,
    mut parts: Query<(&OverlayPart, &mut Node, &mut Visibility, &mut BackgroundColor, &mut BorderColor, &mut BorderGradient)>,
    mut labels: Query<(&OverlayChild, &mut Text, &mut TextFont, &mut TextColor)>,
    mut strokes: Query<(&OverlayChild, &mut BackgroundColor), (Without<OverlayPart>, Without<Text>)>,
) {
    if !cfg!(any(target_os = "android", target_os = "ios")) {
        return;
    }
    // The game deletes its entities on scene changes: respawn when there are no nodes.
    if parts.is_empty() {
        for p in [OverlayPart::Ring, OverlayPart::RunLine, OverlayPart::Knob, OverlayPart::TrayBack] {
            spawn_part(&mut commands, p, "");
        }
        spawn_part(&mut commands, OverlayPart::RunMarker, "");
        for a in Action::ALL {
            spawn_part(&mut commands, OverlayPart::Button(a), a.label());
        }
        for (i, (t, _)) in ED_BAR.iter().enumerate() {
            spawn_part(&mut commands, OverlayPart::Bar(i), t);
        }
        spawn_part(&mut commands, OverlayPart::MenuBack, "BACK");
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
        let size = bevy::text::FontSize::Px(font_for(&text.0, l.size.x));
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
            "PrevWeapon" => 'p',
            _ => return None,
        };
        Key::letter(l)
    }

    impl Rig {
        fn new() -> Self {
            let mut app = App::new();
            app.init_resource::<Touches>().add_message::<TouchInput>().add_systems(Update, touch_screen_input_system);
            let mut r = Rig { app, ctl: TouchCtl::load(), down: vec![], look: Vec2::ZERO, execs: vec![], presses: vec![], menu: false };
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
        let run = Vec2::from(r.ctl.screen.tray(4));
        r.step(&[(3, Started, run)]);
        r.step(&[(3, Ended, run)]);
        assert!(r.ctl.layout.always_run && r.ctl.tray);
        r.step(&[(4, Started, Vec2::new(500.0, 200.0))]);
        assert!(!r.ctl.tray);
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
        r.step(&[(1, Started, w)]);
        r.wait(40);
        r.step(&[(1, Ended, w)]);
        r.wait(2);
        assert_eq!((r.presses.concat(), r.keys()), ("NP".into(), String::new()));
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
                r.ctl.edit = false;
                r.step(&ev);
            }
            let lift: Vec<_> = (0..3).filter(|i| down[*i]).map(|i| (i as u64, Ended, Vec2::ONE)).collect();
            r.menu = false;
            r.step(&lift);
            r.wait(4);
            assert_eq!(r.keys(), "", "round {round}");
            assert!(r.ctl.stick.is_none() && r.ctl.fingers.is_empty());
        }
    }
}
