//! CONTINUE over the main menu, and the save made when the app is left.
//!
//! Leaving the app saves to a slot of its own (`save::RESUME_SLOT`), in the one update there still is
//! and before the pause menu opens in it: iOS may end the app in the background at any time.
//!
//! CONTINUE is drawn over the main menu and the logo scenes before it, and loads the newest save of
//! any kind. `touchctl` gives it its touches before the menu gets any.

use std::time::{Duration, SystemTime};

use bevy::prelude::*;
use p2touch::Screen;
use uscript::vm::{ObjId, Value, Vm};

use crate::perflog::report;
use crate::touchctl::TouchCtl;
use crate::window::Sim;
use p2game::save;

/// A save made this shortly before leaving is as good.
const RECENT: Duration = Duration::from_secs(10);
/// States of the player's controller in which nothing is to be saved: a level that is only starting
/// (the game makes its own save there), and death.
const NOT_IN: [&str; 2] = ["PlayerPrepSave", "Dead"];
/// Held keys and the main cheat, which are not to be in the save: nobody lets go of them after loading.
const LEFT_OUT: [&str; 5] = ["bGodMode", "bFire", "bAltFire", "bRun", "bDuck"];

#[cfg(target_os = "ios")]
unsafe extern "C" {
    fn p2_ios_background_begin();
    fn p2_ios_background_end();
}

/// Time to finish while the app goes to the background (true), and no more needed (false).
fn background(_on: bool) {
    #[cfg(target_os = "ios")]
    unsafe {
        if _on { p2_ios_background_begin() } else { p2_ios_background_end() }
    }
}

/// The app is being left, with no menu up: saves, if there is a game to save.
pub(crate) fn leaving(sim: &mut Sim) {
    if !cfg!(any(target_os = "android", target_os = "ios")) || at_startup(sim) {
        return;
    }
    if let Some(why) = blocked(sim) {
        report(&format!("autosave: not now, {why}"));
        return;
    }
    let Some(pc) = sim.game.player_controller else { return };
    background(true);
    let t = std::time::Instant::now();
    let was = clear(&mut sim.game.world.vm, pc);
    let done = save::save_resume(&mut sim.game);
    for (n, v) in was {
        sim.game.world.vm.set_prop(pc, n, v);
    }
    // Saving opens every package the level names. Without them the app is less likely to be ended.
    if cfg!(target_os = "ios") {
        sim.game.host.lib.trim_large_cache(0);
    }
    background(false);
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    match done {
        Ok(s) => report(&format!("autosave: {} bytes, {} objects, {ms:.0} ms{}", s.bytes, s.objects, crate::perflog::mem_tag())),
        Err(e) => report(&format!("autosave failed: {e} ({ms:.0} ms)")),
    }
}

/// Sets what `LEFT_OUT` names to off; returns what it was.
fn clear(vm: &mut Vm, pc: ObjId) -> Vec<(&'static str, Value)> {
    let mut was = Vec::new();
    for n in LEFT_OUT {
        let off = match vm.get_prop(pc, n) {
            Some(Value::Bool(true)) => Value::Bool(false),
            Some(Value::Byte(1..)) => Value::Byte(0),
            _ => continue,
        };
        was.extend(vm.get_prop(pc, n).cloned().map(|v| (n, v)));
        vm.set_prop(pc, n, off);
    }
    was
}

/// Why there is nothing to save, or no saving, now.
fn blocked(sim: &mut Sim) -> Option<String> {
    if p2game::cinema::cinema().is_some_and(|c| c.view.borrow().is_some() || c.in_scene() || c.can_skip()) {
        return Some("a scene runs".into());
    }
    if sim.game.host.pending_travel.borrow().is_some() {
        return Some("a level is about to load".into());
    }
    let pc = sim.game.player_controller?;
    if !crate::frontend::travel_accepted(sim.game.level_serial, Some(pc)) {
        return Some("the level is starting".into());
    }
    if let Some(why) = player_blocked(&sim.game.world.vm, pc) {
        return Some(why);
    }
    let last = save::saves(&save::save_dir()).first().and_then(|s| s.1.elapsed().ok());
    if last.is_some_and(|age| age < RECENT) {
        return Some("saved just before".into());
    }
    (!allowed(&mut sim.game.world.vm, pc)).then(|| "the game doesn't allow it here".into())
}

fn player_blocked(vm: &Vm, pc: ObjId) -> Option<String> {
    let live = |o: &ObjId| vm.objects.get(*o).is_some_and(|x| !x.deleted);
    let obj = |o: ObjId, n: &str| vm.get_prop(o, n).and_then(|v| v.as_obj()).filter(live);
    if !live(&pc) {
        return Some("no player".into());
    }
    if vm.level.and_then(|l| obj(l, "Pauser")).is_some() {
        return Some("paused".into());
    }
    let state = vm.state_name(pc);
    if NOT_IN.iter().any(|s| state.eq_ignore_ascii_case(s)) {
        return Some(format!("the player is in {state}"));
    }
    let alive = obj(pc, "Pawn").and_then(|p| vm.get_prop(p, "Health")).is_some_and(|h| h.as_float() > 0.0);
    (!alive).then(|| "the Dude is not alive".into())
}

/// The game's own say on saving, if it has one: a function of the player or of the GameInfo.
fn allowed(vm: &mut Vm, pc: ObjId) -> bool {
    const ASK: &str = "IsSaveAllowed";
    let game = vm.level.and_then(|l| vm.get_prop(l, "Game")).and_then(|v| v.as_obj()).filter(|&g| vm.objects.get(g).is_some_and(|x| !x.deleted));
    let mut asked = false;
    for (o, args) in [(Some(pc), vec![]), (game, vec![Value::Object(Some(pc))])] {
        let Some(o) = o else { continue };
        if vm.find_function(vm.objects[o].class, ASK).is_none() {
            continue;
        }
        asked = true;
        match vm.call_event(o, ASK, args) {
            Ok(Some(v)) if !v.as_bool() => return false,
            Ok(_) => {}
            Err(e) => vm.record_error(ASK, &e),
        }
    }
    if !asked {
        static ONCE: std::sync::Once = std::sync::Once::new();
        ONCE.call_once(|| {
            let names: Vec<String> = [Some(pc), game].into_iter().flatten().flat_map(|o| functions_with(vm, o, "save")).collect();
            report(&format!("autosave: this game has no {ASK}; please send this line back: {}", names.join(" ")));
        });
    }
    true
}

/// `Class.Function` of an object's functions with `word` in their name.
fn functions_with(vm: &Vm, o: ObjId, word: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut class = Some(vm.objects[o].class);
    while let Some(c) = class {
        let (f, name) = (vm.classes[c].field, &vm.classes[c].name);
        let Some(pkg) = vm.pkgs.get(f.pkg as usize) else { break };
        let functions = pkg.children(f.export as usize).into_iter().filter(|&k| matches!(pkg.objects.get(k), Some(Some(uscript::ScriptObject::Function(_)))));
        found.extend(functions.map(|k| pkg.export_name(k)).filter(|n| n.to_ascii_lowercase().contains(word)).map(|n| format!("{name}.{n}")));
        class = vm.classes[c].super_;
    }
    found
}

/// Whether this is the map with the logos and the main menu.
fn at_startup(sim: &Sim) -> bool {
    let stem = |s: &str| std::path::Path::new(s).file_stem().and_then(|s| s.to_str()).unwrap_or(s).to_ascii_lowercase();
    stem(&sim.game.level.map.name) == stem(&sim.game.world.cfg.startup_map)
}

// --- CONTINUE ----------------------------------------------------------------------------------

const SIZE: Vec2 = Vec2::new(250.0, 56.0);
const EDGE_GAP: f32 = 12.0;
const SLOP: f32 = 6.0;
const NOTE_SECS: f32 = 6.0;
/// Frames "LOADING" is up before the load, which holds everything still, and after which a load that
/// has not changed the level has failed.
const LOAD_AT: u32 = 3;
const LOAD_FAILED: u32 = 30;
/// Frames after which the main menu was really up: the game also shows it for a moment before the
/// logos, to load its pictures.
const MENU_FRAMES: u32 = 20;

/// CONTINUE as it is on the screen, and what it stands for.
#[derive(Default)]
pub(crate) struct Offer {
    /// Its place is one to show it at (whether or not there is a save).
    here: bool,
    /// Left, top.
    at: Vec2,
    /// The slots to offer, the newest first, and what the first one is.
    slots: Vec<(i32, SystemTime)>,
    line: String,
    /// Why the last one didn't load, for a few seconds.
    note: Option<(String, f32)>,
    tapped: bool,
    /// Loading: frames since the tap, and the level it was in.
    loading: Option<(u32, u64)>,
    /// For how many frames the main menu was up, and in which level.
    menu: (u64, u32),
    /// A main menu was seen.
    seen: bool,
    told: bool,
}

impl Offer {
    fn shown(&self) -> bool {
        self.here && (!self.slots.is_empty() || self.note.is_some())
    }

    pub(crate) fn covers(&self, p: Vec2) -> bool {
        let d = p - self.at;
        self.shown() && (-SLOP..=SIZE.x + SLOP).contains(&d.x) && (-SLOP..=SIZE.y + SLOP).contains(&d.y)
    }

    /// Where a controller finds it.
    pub(crate) fn spot(&self) -> Option<Vec2> {
        self.shown().then(|| self.at + SIZE * 0.5)
    }

    pub(crate) fn tap(&mut self) {
        self.tapped = self.loading.is_none() && !self.slots.is_empty();
    }

    fn place(&mut self, s: &Screen) {
        self.at = Vec2::new(s.left + EDGE_GAP, s.h - s.bottom - EDGE_GAP - SIZE.y);
    }

    /// Describes the newest save left to offer.
    fn describe(&mut self, dir: &std::path::Path) {
        self.line = self.slots.first().map_or(String::new(), |&(slot, time)| {
            let name = save::slot_title(dir, slot).map_or_else(|| format!("Save {slot}"), |n| place_of(&n));
            format!("{name}, {}", ago(time.elapsed().unwrap_or_default()))
        });
    }

    /// The first one is of no use: says why, and offers the next.
    fn drop_first(&mut self, why: &str, dir: &std::path::Path) {
        if !self.slots.is_empty() {
            let (slot, _) = self.slots.remove(0);
            report(&format!("continue: save {slot} didn't load: {why}"));
        }
        // (the details, in brackets, are for the log)
        let short = why.split(" (").next().unwrap_or_default();
        self.note = Some((format!("That save didn't load: {short}"), NOTE_SECS));
        self.loading = None;
        self.describe(dir);
    }

    #[cfg(test)]
    pub(crate) fn show_for_test(&mut self, s: &Screen) {
        self.place(s);
        self.here = true;
        self.slots = vec![(1, SystemTime::now())];
    }

    #[cfg(test)]
    pub(crate) fn middle(&self) -> Vec2 {
        self.at + SIZE * 0.5
    }

    #[cfg(test)]
    pub(crate) fn take_tap(&mut self) -> bool {
        std::mem::take(&mut self.tapped)
    }
}

/// "Monday, Suburbs" of "Monday - Suburbs - Average - POSTAL 2".
fn place_of(name: &str) -> String {
    let place = name.split(" - ").map(str::trim).filter(|p| !p.is_empty()).take(2).collect::<Vec<_>>().join(", ");
    // (as much as fits beside the time)
    if place.chars().count() > 26 { place.chars().take(25).chain(['.', '.']).collect() } else { place }
}

fn ago(d: Duration) -> String {
    let (m, h, days) = (d.as_secs() / 60, d.as_secs() / 3600, d.as_secs() / 86400);
    match (m, h, days) {
        (0, ..) => "just now".into(),
        (_, 0, _) => format!("{m} min ago"),
        (_, 1, _) => "1 hour ago".into(),
        (.., 0) => format!("{h} hours ago"),
        (.., 1) => "1 day ago".into(),
        _ => format!("{days} days ago"),
    }
}

/// The game's name for its main menu, which differs between its versions; not the pause menu's.
fn is_main_menu(class: &str) -> bool {
    let c = class.to_ascii_lowercase();
    c.contains("menumain") || c.contains("mainmenu")
}

/// Once a frame before the touches: whether CONTINUE is shown, and what a tap on it does.
pub(crate) fn frame(touch: &mut TouchCtl, sim: &mut Sim, root: Option<ObjId>, captured: bool, dt: f32) {
    let screen = touch.screen;
    let o = &mut touch.resume;
    let mut here = cfg!(any(target_os = "android", target_os = "ios")) && screen.w > 1.0 && at_startup(sim);
    if o.menu.0 != sim.game.level_serial {
        o.menu = (sim.game.level_serial, 0);
    }
    // The main menu has closed (a new game starts), or something is about to load.
    here &= (captured || o.menu.1 < MENU_FRAMES) && sim.game.host.pending_travel.borrow().is_none();
    if here && captured {
        let vm = &sim.game.world.vm;
        let window = |of: Option<ObjId>, name: &str| of.and_then(|o| vm.get_prop(o, name)).and_then(|v| v.as_obj()).filter(|&w| vm.objects.get(w).is_some_and(|x| !x.deleted));
        let menu = window(root, "MyMenu");
        // A question box over the menu.
        let asks = [root, menu].into_iter().any(|w| window(w, "ModalWindow").is_some_and(|m| vm.get_prop(m, "bWindowVisible").is_some_and(|v| v.as_bool())));
        let class = menu.map(|m| vm.classes[vm.objects[m].class].name.as_str());
        here = class.is_some_and(is_main_menu);
        o.seen |= here;
        o.menu.1 += here as u32;
        if let Some(c) = class.filter(|_| !o.seen && !o.told) {
            o.told = true;
            report(&format!("continue: the first menu is {c}; please send this line back if CONTINUE is not on the main menu"));
        }
        here &= !asks;
    }
    let dir = save::save_dir();
    if here && !o.here {
        o.slots = save::saves(&dir);
        o.describe(&dir);
    }
    o.here = here;
    o.place(&screen);
    if let Some(n) = o.note.as_mut() {
        n.1 -= dt;
        if n.1 <= 0.0 {
            o.note = None;
        }
    }
    if std::mem::take(&mut o.tapped) {
        o.note = None;
        let Some(&(slot, _)) = o.slots.first() else { return };
        match save::save_problem(&sim.game, &save::slot_path(&dir, slot)) {
            Some(why) => o.drop_first(&why, &dir),
            None => o.loading = Some((0, sim.game.level_serial)),
        }
    }
    let Some((n, serial)) = o.loading.as_mut() else { return };
    *n += 1;
    let (n, serial) = (*n, *serial);
    if sim.game.level_serial != serial || !here {
        // (arrived, or the player went elsewhere in the menu first)
        o.loading = None;
    } else if n == LOAD_AT {
        if let Some(&(slot, _)) = o.slots.first() {
            save::request_load(slot);
        }
    } else if n >= LOAD_FAILED {
        o.drop_first("see game_log.txt", &dir);
    }
}

#[derive(Component)]
pub(crate) struct ContinueRoot;

/// What is on the screen: its title, the line under it, whether that is a warning.
#[derive(PartialEq)]
pub(crate) struct Drawn(&'static str, String, bool, Vec2, Screen);

pub(crate) fn continue_system(mut commands: Commands, ctl: Res<TouchCtl>, roots: Query<Entity, With<ContinueRoot>>, mut drawn: Local<Option<Drawn>>) {
    let o = &ctl.resume;
    let now = (o.shown() && !ctl.hidden).then(|| match &o.note {
        _ if o.loading.is_some() => Drawn("LOADING...", o.line.clone(), false, o.at, ctl.screen),
        Some((why, _)) => Drawn(if o.slots.is_empty() { "NO SAVE LEFT" } else { "CONTINUE" }, why.clone(), true, o.at, ctl.screen),
        None => Drawn("CONTINUE", o.line.clone(), false, o.at, ctl.screen),
    });
    if *drawn == now && roots.is_empty() == now.is_none() {
        return;
    }
    for e in &roots {
        commands.entity(e).despawn();
    }
    *drawn = now;
    let Some(Drawn(title, line, bad, at, s)) = drawn.as_ref() else { return };
    let vmin = |pt: f32| Val::VMin(pt / s.min_side() * 100.0);
    let text = |t: &str, size: f32, colour: Color| (Text::new(t), TextFont { font_size: bevy::text::FontSize::Px(size), ..default() }, TextLayout { justify: Justify::Center, ..default() }, TextColor(colour));
    let node = Node {
        position_type: PositionType::Absolute,
        left: Val::Percent(at.x / s.w.max(1.0) * 100.0),
        top: Val::Percent(at.y / s.h.max(1.0) * 100.0),
        width: vmin(SIZE.x),
        height: vmin(SIZE.y),
        flex_direction: FlexDirection::Column,
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        border: UiRect::all(Val::Px(1.5)),
        border_radius: BorderRadius::all(vmin(14.0)),
        ..default()
    };
    let (red, grey) = (Color::srgb(0.58, 0.12, 0.09), Color::srgb(0.8, 0.76, 0.74));
    commands.spawn((ContinueRoot, GlobalZIndex(1500), node, BackgroundColor(Color::srgba(0.07, 0.03, 0.03, 0.88)), BorderColor::all(red))).with_children(|p| {
        p.spawn(text(title, 17.0, Color::srgb(1.0, 0.85, 0.3)));
        p.spawn(text(line, 10.5, if *bad { Color::srgb(1.0, 0.5, 0.4) } else { grey }));
    });
}

#[cfg(test)]
#[path = "../../uscript/tests/fake/mod.rs"]
mod fake;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_says_where_and_when() {
        assert_eq!(place_of("Monday - Suburbs - Average - POSTAL 2"), "Monday, Suburbs");
        assert_eq!(place_of("Holiday"), "Holiday");
        assert!(place_of("Wednesday - The Very Long Name Of A Level").chars().count() <= 27);
        let s = |n| ago(Duration::from_secs(n));
        assert_eq!([s(5), s(60), s(3599), s(3600), s(7300), s(86400), s(400_000)], ["just now", "1 min ago", "59 min ago", "1 hour ago", "2 hours ago", "1 day ago", "4 days ago"]);
    }

    #[test]
    fn the_pause_menu_is_no_main_menu() {
        assert!(is_main_menu("MenuMain") && is_main_menu("AWMainMenu"));
        assert!(!is_main_menu("MenuGame") && !is_main_menu("MenuLoad"));
    }

    #[test]
    fn a_save_that_fails_makes_way_for_the_next() {
        let dir = fake::dir("offer");
        let mut o = Offer { here: true, slots: vec![(4, SystemTime::now()), (7, SystemTime::now())], ..Default::default() };
        o.tap();
        assert!(o.take_tap());
        o.loading = Some((1, 1));
        o.tap();
        assert!(!o.take_tap(), "one at a time");
        o.drop_first("broken (a long reason)", &dir);
        assert_eq!(o.note.as_ref().unwrap().0, "That save didn't load: broken");
        assert!(o.shown() && o.slots[0].0 == 7 && o.line.starts_with("Save 7,") && o.loading.is_none());
        o.drop_first("broken", &dir);
        assert!(o.shown(), "the reason is still up");
        o.tap();
        assert!(!o.take_tap());
        o.note = None;
        assert!(!o.shown());
    }

    #[test]
    fn it_is_on_the_screen() {
        let s = Screen { w: 852.0, h: 393.0, left: 59.0, right: 59.0, top: 0.0, bottom: 21.0 };
        let mut o = Offer::default();
        o.place(&s);
        assert!(o.at.x > s.left && o.at.y + SIZE.y < s.h - s.bottom);
        assert!(!o.covers(o.at), "not while there is nothing to offer");
    }

    #[test]
    fn only_the_living_save() {
        let (mut vm, w) = fake::world("resume");
        assert_eq!(player_blocked(&vm, w.pc), None);
        assert!(allowed(&mut vm, w.pc), "a game that has no say");
        vm.goto_state(w.pc, "Dead", "").unwrap();
        assert!(player_blocked(&vm, w.pc).is_some());
        vm.goto_state(w.pc, "PlayerWalking", "").unwrap();
        vm.set_prop(w.pawn, "Health", Value::Int(0));
        assert!(player_blocked(&vm, w.pc).is_some());
    }

    #[test]
    fn god_mode_is_left_out_of_the_save() {
        let (mut vm, w) = fake::world("resume-god");
        assert!(clear(&mut vm, w.pc).is_empty());
        vm.set_prop(w.pc, "bGodMode", Value::Bool(true));
        let was = clear(&mut vm, w.pc);
        assert_eq!(vm.get_prop(w.pc, "bGodMode"), Some(&Value::Bool(false)));
        assert_eq!(was, [("bGodMode", Value::Bool(true))]);
    }
}
