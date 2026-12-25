//! The phone's keyboard for the game's text boxes and console (CONSOLE in CHEAT's menu).
//!
//! CONSOLE opens a command line of our own at the top of the screen, the world holding still: what is
//! typed, the last answers, and the latest commands to run again while it is empty. Return runs the line
//! as the game's console would. When one of the game's menus has a text box in focus (or its own
//! console is typing) the keyboard comes up by itself, what is typed goes there as keys and
//! characters, and a small bar shows it, as the box may be behind the keyboard.
//! `ios/src/keyboard.m` is the keyboard itself.

use std::cell::RefCell;
use std::collections::{HashSet, VecDeque};

use bevy::input::touch::Touches;
use bevy::prelude::*;
use p2canvas::natives::MenuHost;
use p2input::bevy_map::InputEvent;
use p2input::{Action as KeyAction, Key};
use p2touch::Screen;
use uscript::vm::{ObjId, Vm};

use crate::perflog::report;
use crate::touchctl::TouchCtl;
use crate::window::Sim;

/// The latest commands, offered while the line is empty: this many side by side.
const RECENT: usize = 5;

const BACKSPACE: char = '\u{8}';
const RETURN: char = '\n';
/// The longest line, and how many answers and commands are kept.
const LONGEST: usize = 200;
const KEEP: usize = 40;
/// Frames a text box is in focus before the keyboard comes, and out of it before it goes: the focus
/// moves about while a page opens.
const FOCUS_FRAMES: u32 = 2;
const LOST_FRAMES: u32 = 3;

// --- The phone's side --------------------------------------------------------------------------

#[cfg(target_os = "ios")]
mod phone {
    unsafe extern "C" {
        fn p2_ios_keyboard_show(on: i32);
        fn p2_ios_keyboard_wanted() -> i32;
        fn p2_ios_keyboard_height() -> f32;
        fn p2_ios_keyboard_take(out: *mut std::ffi::c_char, cap: i32) -> i32;
    }

    pub fn show(on: bool) {
        unsafe { p2_ios_keyboard_show(on as i32) }
    }

    /// False once the phone put it away by itself, or could not show it.
    pub fn wanted() -> bool {
        unsafe { p2_ios_keyboard_wanted() != 0 }
    }

    /// How much of the screen it covers, from the bottom (points).
    pub fn height() -> f32 {
        unsafe { p2_ios_keyboard_height() }
    }

    /// What was typed since the last call, Return and backspace as control characters.
    pub fn take() -> String {
        let mut buf = [0u8; 1024];
        let n = unsafe { p2_ios_keyboard_take(buf.as_mut_ptr().cast(), buf.len() as i32) };
        String::from_utf8_lossy(&buf[..(n.max(0) as usize).min(buf.len())]).into_owned()
    }
}

#[cfg(not(target_os = "ios"))]
mod phone {
    pub fn show(_on: bool) {}
    pub fn wanted() -> bool {
        false
    }
    pub fn height() -> f32 {
        0.0
    }
    pub fn take() -> String {
        String::new()
    }
}

// --- State -------------------------------------------------------------------------------------

/// The game's text box that is typed in.
#[derive(Clone, PartialEq, Debug)]
struct Field {
    id: ObjId,
    value: String,
    /// It is the game's own console, over the game rather than in a menu.
    console: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Run,
    Up,
    /// The phone's keyboard up or down.
    Keys,
    Close,
    /// What is typed: the keyboard comes back.
    Line,
    Hint(usize),
}

#[derive(Default)]
pub(crate) struct Keyboard {
    /// The command line is open.
    open: bool,
    text: String,
    answers: Vec<(String, Tone)>,
    history: Vec<String>,
    /// The history was read from the phone.
    known: bool,
    /// Which command UP brought back.
    at: Option<usize>,
    field: Option<Field>,
    /// The text box the keyboard was put away over: it stays away until that is tapped.
    put_away: Option<ObjId>,
    /// The text box in focus lately, and for how many frames.
    seen: (Option<ObjId>, u32),
    /// Typed, and still to go to the game: one a frame, as each is a key going down and up.
    queue: VecDeque<char>,
    /// The key the game was told is down.
    down: Option<Key>,
    /// The game's console has to be closed.
    escape: bool,
    /// The phone's keyboard was asked for.
    up: bool,
    height: f32,
    finger: Option<(u64, Hit)>,
    /// Classes of the menus' focused controls already in the log.
    noted: HashSet<String>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Tone {
    Asked,
    Answer,
    Wrong,
}

/// Only what the game's fonts and boxes know; quotes and dashes the phone made pretty go back.
fn plain(c: char) -> Option<char> {
    match c {
        '\u{2018}' | '\u{2019}' => Some('\''),
        '\u{201c}' | '\u{201d}' => Some('"'),
        '\u{2013}' | '\u{2014}' => Some('-'),
        '\r' => Some(RETURN),
        BACKSPACE | RETURN | ' '..='~' | '\u{a1}'..='\u{ff}' => Some(c),
        _ => None,
    }
}

/// The key that types a character on a US keyboard.
fn key_of(c: char) -> Key {
    let shifted = |c: char| ")!@#$%^&*(".find(c).and_then(|i| Key::digit(i as u8));
    match c {
        ' ' => Key::SPACE,
        BACKSPACE => Key::BACKSPACE,
        RETURN => Key::ENTER,
        '-' | '_' => Key::MINUS,
        '=' | '+' => Key::EQUALS,
        '.' | '>' => Key::PERIOD,
        ',' | '<' => Key::COMMA,
        '/' | '?' => Key::SLASH,
        ';' | ':' => Key::SEMICOLON,
        '\'' | '"' => Key::SINGLE_QUOTE,
        '[' | '{' => Key::LEFT_BRACKET,
        ']' | '}' => Key::RIGHT_BRACKET,
        '\\' | '|' => Key::BACKSLASH,
        // (never the tilde's key, which opens the console)
        _ => Key::letter(c).or_else(|| c.to_digit(10).and_then(|d| Key::digit(d as u8))).or_else(|| shifted(c)).unwrap_or(Key::UNICODE),
    }
}

impl Keyboard {
    /// It takes every touch, and the world waits for it.
    pub(crate) fn busy(&self) -> bool {
        self.open || self.field.as_ref().is_some_and(|f| f.console)
    }

    /// Whether a touch there, over one of the game's menus, is for the bar.
    pub(crate) fn covers(&self, p: Vec2, s: &Screen) -> bool {
        self.field.is_some() && self.place(s).panel.holds(p, 4.0)
    }

    fn raise(&mut self) {
        if !self.up {
            self.up = true;
            phone::show(true);
        }
    }

    fn lower(&mut self) {
        if std::mem::take(&mut self.up) {
            phone::show(false);
        }
    }

    pub(crate) fn open_line(&mut self) {
        self.close();
        self.open = true;
        self.text.clear();
        self.raise();
    }

    /// Everything goes; a key the game was told is down comes up at the next frame.
    pub(crate) fn close(&mut self) {
        if let Some(f) = self.field.take() {
            self.put_away = Some(f.id);
            self.escape = f.console;
        }
        self.open = false;
        self.at = None;
        self.finger = None;
        self.queue.clear();
        self.lower();
    }

    /// The level is gone, and its text boxes and console with it.
    pub(crate) fn travel(&mut self) {
        self.close();
        self.escape = false;
        self.put_away = None;
        self.seen = (None, 0);
    }

    /// Typing into the command line; the lines to run.
    fn edit(&mut self, typed: &str) -> Vec<String> {
        let mut run = Vec::new();
        for c in typed.chars().filter_map(plain) {
            match c {
                BACKSPACE => {
                    self.text.pop();
                }
                RETURN => run.extend(self.enter()),
                c if self.text.chars().count() < LONGEST => self.text.push(c),
                _ => {}
            }
        }
        run
    }

    fn enter(&mut self) -> Option<String> {
        let line = std::mem::take(&mut self.text).trim().to_string();
        self.at = None;
        if line.is_empty() {
            return None;
        }
        self.history.retain(|h| *h != line);
        self.history.push(line.clone());
        if self.history.len() > KEEP {
            self.history.remove(0);
        }
        self.say(format!("> {line}"), Tone::Asked);
        Some(line)
    }

    fn say(&mut self, text: String, tone: Tone) {
        self.answers.push((text, tone));
        if self.answers.len() > KEEP {
            self.answers.remove(0);
        }
    }

    /// The command before the one shown; past the oldest, the latest again.
    fn older(&mut self) {
        let Some(last) = self.history.len().checked_sub(1) else { return };
        let i = self.at.and_then(|i| i.checked_sub(1)).unwrap_or(last);
        self.at = Some(i);
        self.text = self.history[i].clone();
    }

    /// The commands to run again, the latest first.
    fn recent(&self) -> Vec<String> {
        self.history.iter().rev().take(RECENT).cloned().collect()
    }

    fn act(&mut self, hit: Hit) -> Option<String> {
        match hit {
            Hit::Run => return self.enter(),
            Hit::Up => self.older(),
            // (a text box of the game's has only this one, and it is done with)
            Hit::Keys if !self.open => self.close(),
            Hit::Keys if self.up => self.lower(),
            Hit::Keys | Hit::Line => self.raise(),
            Hit::Close => self.close(),
            Hit::Hint(i) => {
                self.text = self.recent().get(i).cloned().unwrap_or_default();
                return self.enter();
            }
        }
        None
    }

    /// The fingers on the bar; what was tapped acts when it lifts there.
    fn touch(&mut self, touches: &Touches, s: &Screen) -> Option<Hit> {
        let place = self.place(s);
        let mut acted = None;
        // The lift first: iOS gives a lifted finger's id to the next one at once.
        if let Some((id, hit)) = self.finger {
            if let Some(t) = touches.get_released(id) {
                self.finger = None;
                acted = (place.hit(t.position()) == Some(hit)).then_some(hit);
            } else if touches.get_pressed(id).is_none() {
                self.finger = None;
            }
        }
        for t in touches.iter_just_pressed() {
            let hit = place.hit(t.position());
            if touches.get_pressed(t.id()).is_some() {
                self.finger = hit.map(|h| (t.id(), h));
            } else if touches.get_released(t.id()).is_some_and(|r| place.hit(r.position()) == hit) {
                // A tap within the frame.
                acted = acted.or(hit);
            }
        }
        acted
    }

    /// Tells the game of the next thing typed: its key goes down, and up a frame later. A character
    /// needs both the key and itself, as text boxes take none without a key down.
    fn step(&mut self, events: &mut Vec<InputEvent>, typed: &mut Vec<char>) {
        if let Some(key) = self.down.take() {
            events.push(InputEvent { key, action: KeyAction::Release, delta: 0.0 });
        }
        let key = if std::mem::take(&mut self.escape) {
            Key::ESCAPE
        } else if let Some(c) = self.queue.pop_front() {
            match c {
                RETURN => {
                    // The box is done with, so the keyboard goes.
                    self.close();
                    self.escape = false;
                }
                BACKSPACE => {}
                c => typed.push(c),
            }
            key_of(c)
        } else {
            return;
        };
        self.down = Some(key);
        events.push(InputEvent { key, action: KeyAction::Press, delta: 0.0 });
    }

    /// Follows the game's focus: the text box in it, if any, and whether that was just tapped.
    fn follow(&mut self, now: Option<Field>, tapped: bool) {
        let id = now.as_ref().map(|f| f.id);
        self.seen = if self.seen.0 == id { (id, self.seen.1.saturating_add(1)) } else { (id, 1) };
        if tapped || self.seen.1 >= LOST_FRAMES && id != self.put_away {
            self.put_away = None;
        }
        match now {
            Some(f) if self.field.as_ref().is_some_and(|x| x.id == f.id) => self.field = Some(f),
            Some(f) if self.put_away != Some(f.id) && self.seen.1 >= FOCUS_FRAMES => {
                self.field = Some(f);
                self.raise();
            }
            // The first ESCAPE may only have emptied its line, and it would keep every key to itself.
            Some(f) if f.console && self.field.is_none() && self.down.is_none() => self.escape = self.put_away == Some(f.id),
            None if self.field.is_some() && self.seen.1 >= LOST_FRAMES => {
                self.close();
                // (it is closed already)
                self.escape = false;
                self.put_away = None;
            }
            _ => {}
        }
    }
}

// --- The game's side ---------------------------------------------------------------------------

thread_local! {
    /// What the game told the player while a command ran.
    static HEARD: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
}

/// For every level: the game answers cheats and the like with `ClientMessage`.
pub(crate) fn level_hook(vm: &mut Vm) {
    vm.watch_calls("ClientMessage", |_, _, args, after| {
        if let (false, Some(text)) = (after, args.first()) {
            HEARD.with(|h| {
                if let Some(heard) = h.borrow_mut().as_mut() {
                    heard.push(text.as_str().to_string());
                }
            });
        }
    });
}

fn lines_path() -> Option<std::path::PathBuf> {
    let home = std::env::var_os("HOME").filter(|_| cfg!(target_os = "ios"))?;
    Some(std::path::PathBuf::from(home).join("Documents/console_history.txt"))
}

/// What was run in the console before, the latest last.
fn old_lines() -> Vec<String> {
    let text = lines_path().and_then(|p| std::fs::read(p).ok()).unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    let mut lines: Vec<String> = text.lines().map(|l| l.chars().filter(|c| !c.is_control()).take(LONGEST).collect::<String>().trim().to_string()).filter(|l| !l.is_empty()).collect();
    lines.drain(..lines.len().saturating_sub(KEEP));
    lines
}

fn keep_lines(lines: &[String]) {
    let Some(path) = lines_path() else { return };
    if let Err(e) = std::fs::write(path, lines.join("\n")) {
        report(&format!("console_history.txt: {e}"));
    }
}

/// Runs a line as the game's console does, cheats included, and says what came back.
fn run(vm: &mut Vm, pc: ObjId, line: &str) -> Vec<(String, Tone)> {
    let (verb, rest) = line.split_once(char::is_whitespace).map_or((line, ""), |(v, r)| (v, r.trim()));
    let is = |names: &[&str]| names.iter().any(|n| verb.eq_ignore_ascii_case(n));
    let from = vm.log.len();
    HEARD.with(|h| *h.borrow_mut() = Some(Vec::new()));
    let mut answer = (false, None);
    if is(&["Sissy"]) {
        // (the game's own switch for its cheats: what it sets has to stay)
        answer = crate::frontend::exec_answer(vm, pc, line);
    } else {
        crate::cheats::with_cheats_allowed(vm, |vm| answer = crate::frontend::exec_answer(vm, pc, line));
    }
    let heard = HEARD.with(|h| h.borrow_mut().take()).unwrap_or_default();
    let mut out: Vec<(String, Tone)> = heard.into_iter().map(|t| (t, Tone::Answer)).collect();
    for l in vm.log.iter().skip(from).filter(|l| !l.contains("Accessed None")) {
        let wrong = l.starts_with("ScriptError");
        out.push((l.strip_prefix("ScriptLog: ").unwrap_or(l).to_string(), if wrong { Tone::Wrong } else { Tone::Answer }));
    }
    out.retain(|(t, _)| !t.trim().is_empty());
    out.dedup();
    if out.len() > 8 {
        let more = out.len() - 7;
        out.truncate(7);
        out.push((format!("({more} more lines)"), Tone::Answer));
    }
    match answer {
        (false, Some(r)) if r == "1" && !is(&["get"]) => out.push(("Done".into(), Tone::Answer)),
        (false, Some(r)) if !r.is_empty() => out.push((r, Tone::Answer)),
        (false, None) if is(&["open", "start", "travel", "servertravel"]) && !rest.is_empty() => out.push((format!("Loading {rest}"), Tone::Answer)),
        (false, None) if is(&["get", "set"]) => out.push((format!("Nothing by that name: {verb} takes a class, a property{}", if is(&["set"]) { " and a value" } else { "" }), Tone::Wrong)),
        (false, None) => out.push((format!("Unknown command: {verb}"), Tone::Wrong)),
        _ if out.is_empty() => out.push(("Done".into(), Tone::Answer)),
        _ => {}
    }
    out
}

fn obj(vm: &Vm, o: ObjId, name: &str) -> Option<ObjId> {
    vm.get_prop(o, name).and_then(|v| v.as_obj()).filter(|&o| live(vm, o))
}

fn live(vm: &Vm, o: ObjId) -> bool {
    vm.objects.get(o).is_some_and(|x| !x.deleted)
}

fn no(vm: &Vm, o: ObjId, name: &str) -> bool {
    vm.get_prop(o, name).is_some_and(|v| !v.as_bool())
}

fn text_of(vm: &Vm, o: ObjId, name: &str) -> String {
    vm.get_prop(o, name).map(|v| v.as_str().to_string()).unwrap_or_default()
}

/// The control of the open menu that has the keys.
fn focus(vm: &Vm, root: ObjId) -> Option<ObjId> {
    if let Some(w) = obj(vm, root, "KeyFocusWindow") {
        return Some(w);
    }
    let mut at = obj(vm, root, "ActiveWindow")?;
    for _ in 0..16 {
        let Some(next) = obj(vm, at, "ActiveWindow") else { break };
        at = next;
    }
    Some(at)
}

/// The text box a control is, or holds: one on the screen that takes typing (a drop-down's doesn't).
fn text_box(vm: &Vm, control: ObjId) -> Option<ObjId> {
    let is = |o: &ObjId| vm.class_is_a(vm.objects[*o].class, "UWindowEditBox");
    let b = [Some(control), obj(vm, control, "EditBox")].into_iter().flatten().find(is)?;
    let mut shown = !no(vm, b, "bCanEdit");
    let mut at = Some(b);
    for _ in 0..16 {
        let Some(w) = at else { break };
        shown &= !no(vm, w, "bWindowVisible");
        at = obj(vm, w, "ParentWindow");
    }
    shown.then_some(b)
}

/// Takes what was typed and tapped before the game gets this frame's input. `events` and `typed` hold
/// no touches yet: what else there is, is not for the game while the command line is open.
pub(crate) fn before(touch: &mut TouchCtl, touches: &Touches, sim: &mut Sim, events: &mut Vec<InputEvent>, typed: &mut Vec<char>) {
    let s = touch.screen;
    let opened = std::mem::take(&mut touch.want_keys) && !touch.menu;
    let k = &mut touch.keys;
    if opened {
        if !std::mem::replace(&mut k.known, true) {
            k.history = old_lines();
        }
        k.open_line();
    }
    k.height = phone::height();
    if k.up && !phone::wanted() {
        k.up = false;
        if k.field.is_some() {
            k.close();
        } else if k.height <= 0.0 && !k.noted.contains("") {
            // (on an iPad it may only have been put away with its own key)
            report("keys: the phone's keyboard did not come up");
            k.noted.insert(String::new());
        }
    }
    if k.open || k.field.is_some() {
        let mut text = if k.up { phone::take() } else { String::new() };
        if cfg!(not(target_os = "ios")) {
            text.extend(typed.iter());
            text.extend(events.iter().filter(|e| e.action == KeyAction::Press).filter_map(|e| match e.key {
                Key::BACKSPACE => Some(BACKSPACE),
                Key::ENTER => Some(RETURN),
                _ => None,
            }));
        }
        typed.clear();
        // (a menu still follows a controller; a real keyboard types through the phone's)
        let menu = !k.busy();
        events.retain(|e| menu || e.action == KeyAction::Release);
        // (the finger that opened it is just lifting)
        let hit = if opened { None } else { k.touch(touches, &s) };
        if k.open {
            let mut lines = k.edit(&text);
            lines.extend(hit.and_then(|h| k.act(h)));
            let ran = !lines.is_empty();
            for line in lines {
                let vm = &mut sim.game.world.vm;
                let answers = match sim.game.player_controller.filter(|&pc| live(vm, pc)) {
                    Some(pc) => run(vm, pc, &line),
                    None => vec![("No player to do that".into(), Tone::Wrong)],
                };
                report(&format!("keys: {line} -> {}", answers.iter().map(|a| a.0.as_str()).collect::<Vec<_>>().join(" | ")));
                answers.into_iter().for_each(|(t, tone)| k.say(t, tone));
            }
            if ran {
                keep_lines(&k.history);
            }
        } else {
            k.queue.extend(text.chars().filter_map(plain));
            hit.and_then(|h| k.act(h));
        }
    }
    k.step(events, typed);
}

/// Follows the game's focus once it had this frame's input. `tapped`: a finger clicked in the menu.
pub(crate) fn after(touch: &mut TouchCtl, vm: &Vm, host: Option<&MenuHost>, menu_up: bool, tapped: bool) {
    let k = &mut touch.keys;
    // Elsewhere a real keyboard types into the game by itself.
    if !cfg!(target_os = "ios") || k.open {
        return;
    }
    let console = host.and_then(|h| h.console).filter(|&c| live(vm, c) && vm.state_name(c).eq_ignore_ascii_case("Typing"));
    if let Some(id) = console {
        k.follow(Some(Field { id, value: text_of(vm, id, "TypedStr"), console: true }), false);
        return;
    }
    let root = host.and_then(|h| h.base_menu).filter(|&r| menu_up && live(vm, r));
    let control = root.and_then(|r| focus(vm, r));
    let found = control.and_then(|c| text_box(vm, c));
    if let (Some(root), Some(c), None) = (root, control, found) {
        let name = &vm.classes[vm.objects[c].class].name;
        if k.noted.len() < 40 && !k.noted.contains(name) {
            let menu = obj(vm, root, "MyMenu").map_or("no menu", |m| vm.classes[vm.objects[m].class].name.as_str());
            report(&format!("keys: {name} has the keys in {menu}, and is no text box; if that page wants typing and no keyboard came, send this log"));
            k.noted.insert(name.clone());
        }
    }
    // A tap on the box brings back a keyboard that was put away.
    let under = root.and_then(|r| obj(vm, r, "MouseWindow"));
    let tapped = tapped && under.is_some_and(|m| found == Some(m) || found.and_then(|b| obj(vm, b, "ParentWindow")) == Some(m));
    k.follow(found.map(|id| Field { id, value: text_of(vm, id, "Value"), console: false }), tapped);
}

// --- On the screen -----------------------------------------------------------------------------

const EDGE_GAP: f32 = 6.0;
const PAD: f32 = 5.0;
const ROW: f32 = 36.0;
const BUTTON: f32 = 48.0;
const HINT_H: f32 = 32.0;
const LINE_H: f32 = 14.0;
/// Text sizes, and how wide a letter is against its height (the font is monospaced).
const TYPED_SIZE: f32 = 14.0;
const ANSWER_SIZE: f32 = 10.5;
const LETTER: f32 = 0.6;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Rect {
    fn holds(&self, p: Vec2, slop: f32) -> bool {
        (self.x - slop..=self.x + self.w + slop).contains(&p.x) && (self.y - slop..=self.y + self.h + slop).contains(&p.y)
    }
}

/// Where the bar's parts are, in points.
#[derive(Clone, PartialEq, Debug, Default)]
struct Place {
    panel: Rect,
    line: Rect,
    buttons: Vec<(Hit, Rect)>,
    hints: Vec<Rect>,
    /// The answers' first line, and how many there is room for.
    answers: (f32, usize),
}

impl Place {
    fn hit(&self, p: Vec2) -> Option<Hit> {
        let button = self.buttons.iter().find(|b| b.1.holds(p, 2.0)).map(|b| b.0);
        let hint = || self.hints.iter().position(|h| h.holds(p, 2.0)).map(Hit::Hint);
        button.or_else(hint).or_else(|| self.line.holds(p, 2.0).then_some(Hit::Line))
    }
}

/// Cuts a line to the width, at spaces where there are any.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut rest: Vec<char> = line.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        while rest.len() > width {
            let cut = rest[..width].iter().rposition(|c| *c == ' ').filter(|c| *c > width / 2).map_or(width, |c| c + 1);
            let tail = rest.split_off(cut);
            out.push(rest.iter().collect::<String>().trim_end().to_string());
            rest = tail;
        }
        out.push(rest.into_iter().collect());
    }
    out
}

impl Keyboard {
    fn place(&self, s: &Screen) -> Place {
        let (left, right) = if self.open { (s.left + EDGE_GAP, s.w - s.right - EDGE_GAP) } else { (s.w * 0.2, s.w * 0.8) };
        let top = s.top + EDGE_GAP;
        let hits: &[Hit] = if self.open { &[Hit::Run, Hit::Up, Hit::Keys, Hit::Close] } else { &[Hit::Keys] };
        let first = right - hits.len() as f32 * (BUTTON + PAD);
        let y = top + PAD;
        let mut place = Place {
            line: Rect { x: left + PAD, y, w: first - left - 2.0 * PAD, h: ROW },
            buttons: hits.iter().enumerate().map(|(i, h)| (*h, Rect { x: first + i as f32 * (BUTTON + PAD), y, w: BUTTON, h: ROW })).collect(),
            ..default()
        };
        let mut bottom = y + ROW + PAD;
        if self.open {
            // On its way up it is taken to cover a little more than half.
            let keys = if self.height > 0.0 { self.height } else if self.up { s.h * 0.55 } else { 0.0 };
            let lowest = (s.h - keys - EDGE_GAP).min(s.h - s.bottom - EDGE_GAP);
            if self.text.is_empty() && !self.history.is_empty() {
                let w = (right - left - PAD) / RECENT as f32;
                place.hints = (0..self.recent().len()).map(|i| Rect { x: left + PAD + i as f32 * w, y: bottom, w: w - PAD, h: HINT_H }).collect();
                bottom += HINT_H + PAD;
            }
            let room = ((lowest - bottom - PAD) / LINE_H).floor().max(0.0) as usize;
            place.answers = (bottom, room);
            let lines = self.answer_lines(right - left - 4.0 * PAD).len().min(room);
            if lines > 0 {
                bottom += lines as f32 * LINE_H + PAD;
            }
        }
        place.panel = Rect { x: left, y: top, w: right - left, h: bottom - top };
        place
    }

    fn answer_lines(&self, width: f32) -> Vec<(String, Tone)> {
        let n = (width / (ANSWER_SIZE * LETTER)).max(8.0) as usize;
        self.answers.iter().flat_map(|(t, tone)| wrap(t, n).into_iter().map(|l| (l, *tone))).collect()
    }

    /// Everything on the screen, back to front.
    fn boxes(&self, s: &Screen) -> Vec<Item> {
        if !self.open && self.field.is_none() {
            return Vec::new();
        }
        let p = self.place(s);
        let mut out = vec![Item { at: p.panel, fill: PANEL, edge: EDGE, ..default() }];
        // The end of what is typed, as that is where it goes on.
        let value = self.field.as_ref().map_or(&self.text, |f| &f.value);
        let fits = (((p.line.w - 3.0 * PAD) / (TYPED_SIZE * LETTER)) as usize).saturating_sub(1).max(4);
        let skip = value.chars().count().saturating_sub(fits);
        let shown = value.chars().skip(skip).collect();
        out.push(Item { at: p.line, fill: Color::BLACK.with_alpha(0.55), edge: Color::WHITE.with_alpha(0.25), text: shown, size: TYPED_SIZE, colour: Color::WHITE, caret: true, ..default() });
        for (hit, at) in &p.buttons {
            let text = match hit {
                Hit::Run => "RUN",
                Hit::Up => "UP",
                Hit::Keys if self.up => "HIDE",
                Hit::Keys => "TYPE",
                _ => "X",
            };
            let under = self.finger.is_some_and(|f| f.1 == *hit);
            let fill = if under { GOLD.with_alpha(0.35) } else { Color::WHITE.with_alpha(0.1) };
            out.push(Item { at: *at, fill, edge: Color::WHITE.with_alpha(0.4), text: text.into(), size: 12.0, colour: Color::WHITE, middle: true, ..default() });
        }
        for (i, (at, line)) in p.hints.iter().zip(self.recent()).enumerate() {
            let fits = (((at.w - 2.0 * PAD) / (10.5 * LETTER)) as usize).max(4);
            let text = if line.chars().count() > fits { line.chars().take(fits - 2).chain("..".chars()).collect() } else { line };
            let fill = if self.finger.is_some_and(|f| f.1 == Hit::Hint(i)) { GOLD.with_alpha(0.35) } else { Color::WHITE.with_alpha(0.07) };
            out.push(Item { at: *at, fill, text, size: 10.5, colour: GOLD, middle: true, ..default() });
        }
        let lines = self.answer_lines(p.panel.w - 4.0 * PAD);
        for (i, (text, tone)) in lines.iter().skip(lines.len().saturating_sub(p.answers.1)).enumerate() {
            let colour = match tone {
                Tone::Asked => GOLD,
                Tone::Answer => Color::srgb(0.85, 0.83, 0.8),
                Tone::Wrong => RED,
            };
            let at = Rect { x: p.panel.x + PAD, y: p.answers.0 + i as f32 * LINE_H, w: p.panel.w - 2.0 * PAD, h: LINE_H };
            out.push(Item { at, text: text.clone(), size: ANSWER_SIZE, colour, ..default() });
        }
        out
    }
}

const PANEL: Color = Color::srgba(0.07, 0.03, 0.03, 0.92);
const EDGE: Color = Color::srgb(0.58, 0.12, 0.09);
const RED: Color = Color::srgb(0.93, 0.33, 0.16);
const GOLD: Color = Color::srgb(1.0, 0.85, 0.3);

/// One box of the bar.
#[derive(Clone, PartialEq, Debug)]
struct Item {
    at: Rect,
    fill: Color,
    edge: Color,
    text: String,
    size: f32,
    colour: Color,
    middle: bool,
    caret: bool,
}

impl Default for Item {
    fn default() -> Self {
        Item { at: Rect::default(), fill: Color::NONE, edge: Color::NONE, text: String::new(), size: 0.0, colour: Color::NONE, middle: false, caret: false }
    }
}

#[derive(Component)]
pub(crate) struct BarRoot;

/// What the bar on the screen was drawn for.
#[derive(PartialEq, Default)]
pub(crate) struct Drawn(Vec<Item>, Screen);

/// Draws the bar anew whenever what it shows changes, over everything else.
pub(crate) fn bar_system(mut commands: Commands, ctl: Res<TouchCtl>, roots: Query<Entity, With<BarRoot>>, mut drawn: Local<Drawn>) {
    let s = ctl.screen;
    let now = Drawn(ctl.keys.boxes(&s), s);
    if *drawn == now && roots.is_empty() == now.0.is_empty() {
        return;
    }
    for e in &roots {
        commands.entity(e).despawn();
    }
    *drawn = now;
    if drawn.0.is_empty() {
        return;
    }
    let min = s.min_side();
    let vmin = |pt: f32| Val::VMin(pt / min * 100.0);
    let root = Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() };
    commands.spawn((BarRoot, GlobalZIndex(1600), root)).with_children(|p| {
        for i in &drawn.0 {
            let node = Node {
                position_type: PositionType::Absolute,
                left: Val::Percent(i.at.x / s.w.max(1.0) * 100.0),
                top: Val::Percent(i.at.y / s.h.max(1.0) * 100.0),
                width: vmin(i.at.w),
                height: vmin(i.at.h),
                align_items: AlignItems::Center,
                justify_content: if i.middle { JustifyContent::Center } else { JustifyContent::Start },
                padding: UiRect::horizontal(vmin(if i.middle { 0.0 } else { PAD })),
                border: UiRect::all(Val::Px(if i.edge == Color::NONE { 0.0 } else { 1.5 })),
                border_radius: BorderRadius::all(vmin(8.0)),
                ..default()
            };
            let text = |t: &str, size: f32, colour: Color| {
                (Text::new(t), TextFont { font_size: bevy::text::FontSize::Px(size), ..default() }, TextLayout { linebreak: bevy::text::LineBreak::NoWrap, ..default() }, TextColor(colour))
            };
            p.spawn((node, BackgroundColor(i.fill), BorderColor::all(i.edge))).with_children(|p| {
                if !i.text.is_empty() {
                    p.spawn(text(&i.text, i.size, i.colour));
                }
                if i.caret {
                    p.spawn((Node { width: vmin(2.0), height: vmin(i.size * 1.2), margin: UiRect::left(vmin(1.0)), ..default() }, BackgroundColor(GOLD)));
                }
            });
        }
    });
}

#[cfg(test)]
#[path = "../../uscript/tests/fake/mod.rs"]
mod fake;

#[cfg(test)]
mod tests {
    use super::*;
    use uscript::vm::{Ty, Value};

    const SCREEN: Screen = Screen { w: 852.0, h: 393.0, left: 59.0, right: 59.0, top: 0.0, bottom: 21.0 };

    /// What the game is told in a frame, as "+key", "-key" and characters.
    fn step(k: &mut Keyboard) -> String {
        let (mut events, mut typed) = (Vec::new(), Vec::new());
        k.step(&mut events, &mut typed);
        let keys = events.iter().map(|e| format!("{}{}", if e.action == KeyAction::Press { '+' } else { '-' }, e.key.name()));
        keys.chain(typed.iter().map(|c| format!("'{c}'"))).collect::<Vec<_>>().join(" ")
    }

    fn field(id: ObjId, console: bool) -> Option<Field> {
        Some(Field { id, value: "Dude".into(), console })
    }

    #[test]
    fn the_line_is_edited_run_and_brought_back() {
        let mut k = Keyboard::default();
        k.open_line();
        assert!(k.busy() && k.up);
        assert_eq!(k.edit("Pack\u{201c}\u{8}NHeet\u{8}\u{8}at"), Vec::<String>::new());
        assert_eq!(k.text, "PackNHeat");
        assert_eq!(k.edit("\n \nget a b\nopen"), ["PackNHeat", "get a b"]);
        assert_eq!(k.text, "open");
        for want in ["get a b", "PackNHeat", "get a b"] {
            k.act(Hit::Up);
            assert_eq!(k.text, want);
        }
        assert_eq!(k.recent(), ["get a b", "PackNHeat"]);
        assert_eq!(k.act(Hit::Hint(1)).as_deref(), Some("PackNHeat"), "one tap runs it");
        assert_eq!(k.history, ["get a b", "PackNHeat"], "each once, the latest last");
        assert_eq!(k.act(Hit::Hint(1)).as_deref(), Some("get a b"));
        assert!(k.text.is_empty() && k.act(Hit::Hint(9)).is_none());
        k.act(Hit::Keys);
        assert!(k.open && !k.up);
        k.act(Hit::Line);
        assert!(k.up);
        k.act(Hit::Close);
        assert!(!k.busy() && !k.up && step(&mut k).is_empty());
    }

    #[test]
    fn a_text_box_gets_each_key_once() {
        let mut k = Keyboard::default();
        k.follow(field(7, false), false);
        assert!(!k.up, "the focus may only pass by");
        k.follow(field(7, false), false);
        assert!(k.up && !k.busy(), "the menu still takes touches");
        k.queue.extend("aA!\u{8}\nx".chars());
        assert_eq!(step(&mut k), "+A 'a'");
        assert_eq!(step(&mut k), "-A +A 'A'");
        assert_eq!(step(&mut k), "-A +1 '!'");
        assert_eq!(step(&mut k), "-1 +Backspace");
        assert_eq!(step(&mut k), "-Backspace +Enter");
        assert!(!k.up && k.field.is_none(), "Return is the end of it");
        assert_eq!(step(&mut k), "-Enter");
        assert_eq!(step(&mut k), "");
    }

    #[test]
    fn the_keyboard_follows_the_focus() {
        let mut k = Keyboard::default();
        let frames = |k: &mut Keyboard, f: Option<Field>, n: usize| (0..n).for_each(|_| k.follow(f.clone(), false));
        frames(&mut k, field(7, false), 5);
        k.act(Hit::Keys);
        frames(&mut k, field(7, false), 50);
        assert!(!k.up && k.field.is_none(), "put away, it stays so");
        k.follow(field(7, false), true);
        assert!(k.up, "until the box is tapped");
        frames(&mut k, None, 1);
        assert!(k.up);
        frames(&mut k, None, 3);
        assert!(!k.up && k.field.is_none());
        frames(&mut k, field(7, false), 3);
        assert!(k.up, "in focus anew");
        frames(&mut k, field(8, false), 3);
        assert!(k.up && k.field.as_ref().unwrap().id == 8);
        k.queue.push_back('a');
        step(&mut k);
        k.close();
        assert_eq!((step(&mut k).as_str(), k.up), ("-A", false), "nothing stays held");
    }

    #[test]
    fn the_games_console_is_closed_with_the_bar() {
        let mut k = Keyboard::default();
        k.follow(field(3, true), false);
        k.follow(field(3, true), false);
        assert!(k.busy());
        k.close();
        assert_eq!(step(&mut k), "+Escape");
        k.follow(field(3, true), false);
        assert_eq!(step(&mut k), "-Escape");
        k.follow(field(3, true), false);
        assert_eq!(step(&mut k), "+Escape", "it only emptied its line");
        k.follow(None, false);
        assert_eq!(step(&mut k), "-Escape");
        assert_eq!(step(&mut k), "");
        for _ in 0..3 {
            k.follow(None, false);
        }
        k.follow(field(3, true), false);
        k.follow(field(3, true), false);
        k.travel();
        assert_eq!(step(&mut k), "", "the next level gets no ESCAPE");
        k.follow(field(3, true), false);
        k.follow(field(3, true), false);
        // Return: the console closes itself.
        k.queue.push_back(RETURN);
        assert_eq!(step(&mut k), "+Enter");
        assert_eq!(step(&mut k), "-Enter");
        assert_eq!(step(&mut k), "");
    }

    #[test]
    fn the_bar_is_clear_of_the_keyboard_and_the_edges() {
        for (screen, height) in [(SCREEN, 0.0), (SCREEN, 209.0), (Screen { w: 667.0, h: 375.0, ..default() }, 200.0), (Screen { w: 1180.0, h: 820.0, top: 24.0, bottom: 20.0, ..default() }, 440.0)] {
            let mut k = Keyboard::default();
            k.open_line();
            k.height = height;
            assert!(k.place(&screen).hints.is_empty());
            k.history = (0..8).map(|i| format!("set a rather long line {i}")).collect();
            for i in 0..60 {
                k.say(format!("answer {i} {}", "word ".repeat(i)), Tone::Answer);
            }
            for text in ["", "BehindView 1"] {
                k.text = text.into();
                let p = k.place(&screen);
                let low = if height > 0.0 { screen.h - height } else { screen.h * 0.45 + 0.1 };
                for b in k.boxes(&screen) {
                    assert!(b.at.x >= screen.left && b.at.x + b.at.w <= screen.w - screen.right + 0.1 && b.at.y >= screen.top && b.at.y + b.at.h <= low, "{b:?}");
                }
                assert!(p.answers.1 >= 3, "room for {} answers", p.answers.1);
                assert_eq!(p.hints.is_empty(), !text.is_empty());
                let mid = |r: &Rect| Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5);
                for (h, r) in &p.buttons {
                    assert_eq!(p.hit(mid(r)), Some(*h));
                }
                assert_eq!(p.hit(mid(&p.line)), Some(Hit::Line));
                for (i, r) in p.hints.iter().enumerate() {
                    assert_eq!(p.hit(mid(r)), Some(Hit::Hint(i)));
                }
            }
        }
    }

    #[test]
    fn the_bars_buttons_act_as_the_finger_lifts() {
        use bevy::input::touch::{touch_screen_input_system, TouchInput, TouchPhase::{Ended, Started}};
        let mut app = App::new();
        app.init_resource::<Touches>().add_message::<TouchInput>().add_systems(Update, touch_screen_input_system);
        let mut k = Keyboard::default();
        k.open_line();
        let place = k.place(&SCREEN);
        let at = |h: Hit| {
            let r = place.buttons.iter().find(|b| b.0 == h).unwrap().1;
            Vec2::new(r.x + r.w * 0.5, r.y + r.h * 0.5)
        };
        let mut step = |k: &mut Keyboard, touches: &[(u64, bevy::input::touch::TouchPhase, Hit)]| {
            for &(id, phase, hit) in touches {
                app.world_mut().write_message(TouchInput { phase, position: at(hit), window: Entity::PLACEHOLDER, force: None, id });
            }
            app.update();
            k.touch(app.world().resource::<Touches>(), &SCREEN)
        };
        assert_eq!(step(&mut k, &[(1, Started, Hit::Up)]), None);
        // The next finger has the lifted one's id, in the same frame.
        assert_eq!(step(&mut k, &[(1, Ended, Hit::Up), (1, Started, Hit::Run)]), Some(Hit::Up));
        assert_eq!(step(&mut k, &[(1, Ended, Hit::Run)]), Some(Hit::Run));
        assert_eq!(step(&mut k, &[(2, Started, Hit::Close), (2, Ended, Hit::Close)]), Some(Hit::Close), "a quick tap");
        assert_eq!(step(&mut k, &[]), None);
        // It was down before the bar came.
        k.finger = None;
        step(&mut k, &[(3, Started, Hit::Close)]);
        k.finger = None;
        assert_eq!(step(&mut k, &[(3, Ended, Hit::Close)]), None);
    }

    #[test]
    fn answers_are_cut_at_words() {
        assert_eq!(wrap("one two three", 8), ["one two", "three"]);
        assert_eq!(wrap("abcdefghij", 4), ["abcd", "efgh", "ij"]);
        assert_eq!(wrap("a\nb", 4), ["a", "b"]);
        assert!(wrap("", 4).is_empty());
    }

    #[test]
    fn commands_answer() {
        let (mut vm, w) = fake::world("keys");
        let said = |vm: &mut Vm, l: &str| run(vm, w.pc, l).into_iter().map(|a| a.0).collect::<Vec<_>>();
        assert_eq!(said(&mut vm, "Frobnicate 1"), ["Unknown command: Frobnicate"]);
        assert_eq!(said(&mut vm, "open suburbs-1"), ["Loading suburbs-1"]);
        assert!(said(&mut vm, "get Pawn")[0].starts_with("Nothing by that name"));
        assert!(!vm.get_prop(w.game, "bAllowCManager").unwrap().as_bool(), "the cheat flags go back");
    }

    #[test]
    fn text_boxes_are_known_by_class_and_on_the_screen() {
        let (mut vm, _) = fake::world("boxes");
        let b = |n: &'static str| (n, Ty::Bool, Value::Bool(true));
        let o = |n: &'static str| (n, Ty::Object, Value::Object(None));
        let window = fake::class(&mut vm, "UWindowWindow", None, &[b("bWindowVisible"), o("ParentWindow"), o("ActiveWindow")]);
        let root = fake::class(&mut vm, "UWindowRootWindow", Some(window), &[o("KeyFocusWindow")]);
        let edit = fake::class(&mut vm, "UWindowEditBox", Some(window), &[b("bCanEdit"), ("Value", Ty::Str, Value::Str("".into()))]);
        let named = fake::class(&mut vm, "SaveNameBox", Some(edit), &[]);
        let control = fake::class(&mut vm, "UWindowEditControl", Some(window), &[o("EditBox")]);
        let [root, page, name, holder] = [root, window, named, control].map(|c| vm.new_object(c));
        let put = |vm: &mut Vm, a: ObjId, n: &str, b: ObjId| assert!(vm.set_prop(a, n, Value::Object(Some(b))));
        assert_eq!(focus(&vm, root), None);
        put(&mut vm, root, "ActiveWindow", page);
        put(&mut vm, page, "ActiveWindow", holder);
        put(&mut vm, holder, "EditBox", name);
        put(&mut vm, name, "ParentWindow", holder);
        put(&mut vm, holder, "ParentWindow", page);
        assert_eq!(focus(&vm, root), Some(holder));
        assert_eq!(text_box(&vm, holder), Some(name));
        put(&mut vm, root, "KeyFocusWindow", name);
        assert_eq!(focus(&vm, root).and_then(|c| text_box(&vm, c)), Some(name));
        assert_eq!(text_box(&vm, page), None);
        vm.set_prop(name, "bCanEdit", Value::Bool(false));
        assert_eq!(text_box(&vm, name), None, "a drop-down's");
        vm.set_prop(name, "bCanEdit", Value::Bool(true));
        vm.set_prop(page, "bWindowVisible", Value::Bool(false));
        assert_eq!(text_box(&vm, name), None, "on a page that is gone");
    }

    #[test]
    fn letters_go_with_their_keys() {
        for (c, key) in [('z', "Z"), ('0', "0"), (')', "0"), ('(', "9"), ('_', "Minus"), ('"', "SingleQuote"), ('~', "Unicode"), ('\u{e9}', "Unicode")] {
            assert_eq!(key_of(c).name(), key, "{c}");
        }
        assert_eq!(['\u{2019}', '\u{1f600}', '\t', '\r'].map(plain), [Some('\''), None, None, Some('\n')]);
    }
}
