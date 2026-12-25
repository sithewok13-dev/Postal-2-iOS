//! The game's side of the CHEAT button, as in the Half-Life, DOOM 3 and Jedi Knight iOS ports. The
//! main cheat is god mode, every weapon and ammo that never runs down, and comes back on each new
//! level. Beside it are switches, each on or off whatever the main cheat is, that end with the level.
//! Turning the main cheat on has the Dude say something: which of his lines, and where it is, is
//! looked up in the installed game, or it is one of the player's own (a Cheat folder next to the
//! game's files).

use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::thread::JoinHandle;

use bevy::math::Vec3;
use p2game::physics::PhysHost;
use p2physics::{ActorId, PhysWorld};
use p2sound::SoundData;
use upkg::library::Library;
use uscript::vm::{ObjId, Value, Vm};

use crate::perflog::report;
use crate::window::Sim;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Switch {
    Noclip,
    Ignored,
    SlowMotion,
    LowGravity,
    FreezePeople,
    ThirdPerson,
}

impl Switch {
    pub(crate) const ALL: [Switch; 6] = [Switch::Noclip, Switch::Ignored, Switch::SlowMotion, Switch::LowGravity, Switch::FreezePeople, Switch::ThirdPerson];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Switch::Noclip => "Noclip",
            Switch::Ignored => "Ignored",
            Switch::SlowMotion => "Slow motion",
            Switch::LowGravity => "Low gravity",
            Switch::FreezePeople => "Freeze people",
            Switch::ThirdPerson => "Third person",
        }
    }

    /// One short line on what it does.
    pub(crate) fn about(self) -> &'static str {
        match self {
            Switch::Noclip => "Fly, and go through walls",
            Switch::Ignored => "People don't see or hear you",
            Switch::SlowMotion => "Everything at half speed",
            Switch::LowGravity => "A quarter of the gravity",
            Switch::FreezePeople => "People and animals stand still",
            Switch::ThirdPerson => "See the Dude from behind",
        }
    }
}

/// Things CHEAT's menu hands out, one tap each, whatever else is on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Gift {
    Weapons,
    Ammo,
    Medkits,
    Armor,
}

impl Gift {
    pub(crate) const ALL: [Gift; p2touch::CheatMenu::GIFTS] = [Gift::Weapons, Gift::Ammo, Gift::Medkits, Gift::Armor];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Gift::Weapons => "All weapons",
            Gift::Ammo => "Ammo",
            Gift::Medkits => "Medkits",
            Gift::Armor => "Body armor",
        }
    }
}

const SLOW: f32 = 0.5;
const LOW_GRAVITY: f32 = 0.25;

/// EPhysics.
const PHYS_FALLING: u8 = 2;
const PHYS_FLYING: u8 = 4;

#[derive(Default)]
pub(crate) struct Cheats {
    main: bool,
    on: [bool; Switch::ALL.len()],
    /// The level all this is for.
    serial: u64,
    /// The main cheat's weapons were given in this level.
    given: bool,
    /// A loaded save may still carry what was on when it was made.
    unclean: bool,
    flight: Option<Flight>,
    gravity: Option<Gravity>,
    voice: Voice,
}

impl Cheats {
    pub(crate) fn main_on(&self) -> bool {
        self.main
    }

    pub(crate) fn is_on(&self, s: Switch) -> bool {
        self.on[s as usize]
    }

    pub(crate) fn set_main(&mut self, sim: &mut Sim, on: bool) {
        self.new_level(sim);
        if on == self.main {
            return;
        }
        self.main = on;
        if on {
            self.voice.speak(&sim.game.host.lib);
        } else if let Some(pc) = sim.game.player_controller.filter(|&pc| live(&sim.game.world.vm, pc)) {
            sim.game.world.vm.set_prop(pc, "bGodMode", Value::Bool(false));
        }
        self.keep_main(sim);
    }

    /// Turning one on needs a player to do it to; off always works.
    pub(crate) fn set(&mut self, sim: &mut Sim, s: Switch, on: bool) {
        self.new_level(sim);
        if on == self.is_on(s) {
            return;
        }
        let who = player(sim);
        if on && who.is_none() {
            return;
        }
        // The dead and a scene's player are in states of their own, which flying would end.
        if on && s == Switch::Noclip && (scene_runs() || who.is_some_and(|(_, pawn)| !alive(&sim.game.world.vm, pawn))) {
            return;
        }
        match s {
            Switch::Noclip => {
                let vm = &mut sim.game.world.vm;
                if let (true, Some((pc, pawn))) = (on, who) {
                    if !take_off(vm, pc, pawn) {
                        land(vm, pc, pawn);
                        return;
                    }
                    self.flight = Some(Flight { pc, pawn, open: vm.actor_loc(pawn) });
                } else if let Some(f) = self.flight.take() {
                    f.end(vm);
                }
            }
            Switch::Ignored => p2game::ai::set_player_ignored(on),
            Switch::SlowMotion => sim.speed = if on { SLOW } else { 1.0 },
            Switch::LowGravity => {
                self.gravity = if on {
                    let Some(ph) = p2game::physics::current() else { return };
                    let was = scale_gravity(&mut ph.world.borrow_mut(), LOW_GRAVITY);
                    Some(Gravity { ph: Rc::downgrade(&ph), was })
                } else {
                    // (a level's physics goes with it, and so does this)
                    if let Some((ph, was)) = self.gravity.take().and_then(|g| Some((g.ph.upgrade()?, g.was))) {
                        restore_gravity(&mut ph.world.borrow_mut(), &was);
                    }
                    None
                };
            }
            Switch::FreezePeople => sim.game.world.vm.frozen_ai = on,
            Switch::ThirdPerson => {
                if let Some(pc) = sim.game.player_controller.filter(|&pc| live(&sim.game.world.vm, pc)) {
                    behind_view(&mut sim.game.world.vm, pc, on);
                }
            }
        }
        self.on[s as usize] = on;
    }

    /// Hands something out, and says how that went.
    pub(crate) fn give(&mut self, sim: &mut Sim, g: Gift) -> String {
        let vm_ok = |vm: &Vm, pawn: ObjId| !scene_runs() && alive(vm, pawn);
        let who = player(sim).filter(|&(_, pawn)| vm_ok(&sim.game.world.vm, pawn));
        let Some((pc, pawn)) = who else { return "Not now".into() };
        hand_out(&mut sim.game.world.vm, pc, pawn, g)
    }

    /// Everything off: the button was hidden.
    pub(crate) fn all_off(&mut self, sim: &mut Sim) {
        for s in Switch::ALL {
            self.set(sim, s, false);
        }
        self.set_main(sim, false);
    }

    /// Once a frame, before the game's input.
    pub(crate) fn frame(&mut self, sim: &mut Sim) {
        self.new_level(sim);
        self.voice.frame(self.main);
        let who = player(sim);
        let scene = scene_runs();
        let vm = &mut sim.game.world.vm;
        // A scene would wait for its people forever.
        vm.frozen_ai = self.is_on(Switch::FreezePeople) && !scene;
        // Dead, or no longer the player's: a body needs its floor.
        if let Some(f) = self.flight.take_if(|f| !scene && f.over(vm)) {
            f.end(vm);
            self.on[Switch::Noclip as usize] = false;
        }
        if let Some((pc, pawn)) = who.filter(|_| !scene) {
            if std::mem::take(&mut self.unclean) {
                clean_save(vm, pc, pawn);
            }
            if let Some(f) = self.flight.as_mut().filter(|f| (f.pc, f.pawn) == (pc, pawn)) {
                f.frame(vm);
            }
            // The game itself went back to the Dude's eyes.
            if self.is_on(Switch::ThirdPerson) && !flag(vm, pc, "bBehindView") {
                self.on[Switch::ThirdPerson as usize] = false;
            }
        }
        self.keep_main(sim);
    }

    /// A new level or a loaded one: the switches end. The old level's objects are gone, so there is
    /// nothing to put back in them.
    fn new_level(&mut self, sim: &mut Sim) {
        if self.serial == sim.game.level_serial {
            return;
        }
        self.serial = sim.game.level_serial;
        self.on = Default::default();
        self.given = false;
        self.unclean = sim.from_save;
        self.flight = None;
        self.gravity = None;
        sim.speed = 1.0;
        sim.game.world.vm.frozen_ai = false;
        p2game::ai::set_player_ignored(false);
    }

    /// God mode, the weapons (once a level) and the ammo, while the main cheat is on.
    fn keep_main(&mut self, sim: &mut Sim) {
        let Some((pc, pawn)) = player(sim).filter(|_| self.main) else { return };
        let vm = &mut sim.game.world.vm;
        vm.set_prop(pc, "bGodMode", Value::Bool(true));
        // (not in a scene, nor over a save's own leftovers: they are cleared first)
        if !self.given && !self.unclean && !scene_runs() && alive(vm, pawn) {
            self.given = true;
            give_weapons(vm, pc, pawn);
        }
        fill_ammo(vm, pawn);
    }
}

fn live(vm: &Vm, o: ObjId) -> bool {
    vm.objects.get(o).is_some_and(|x| !x.deleted)
}

fn obj(vm: &Vm, o: ObjId, name: &str) -> Option<ObjId> {
    vm.get_prop(o, name).and_then(|v| v.as_obj()).filter(|&o| live(vm, o))
}

fn flag(vm: &Vm, o: ObjId, name: &str) -> bool {
    vm.get_prop(o, name).is_some_and(|v| v.as_bool())
}

fn alive(vm: &Vm, pawn: ObjId) -> bool {
    vm.get_prop(pawn, "Health").is_some_and(|h| h.as_float() > 0.0)
}

fn scene_runs() -> bool {
    p2game::cinema::cinema().is_some_and(|c| c.view.borrow().is_some())
}

/// The player's controller and pawn, once the level has started for them.
fn player(sim: &Sim) -> Option<(ObjId, ObjId)> {
    let vm = &sim.game.world.vm;
    let pc = sim.game.player_controller.filter(|&pc| live(vm, pc))?;
    if !crate::frontend::travel_accepted(sim.game.level_serial, Some(pc)) {
        return None;
    }
    Some((pc, obj(vm, pc, "Pawn")?))
}

// --- The main cheat ----------------------------------------------------------------------------

/// The flags on the GameInfo without which the game refuses its cheat codes, or warns about them.
const CHEAT_FLAGS: [&str; 2] = ["bAllowCManager", "bWarnedCheater"];

/// Every weapon, by the game's own code for that. Its cheat flags are up only meanwhile, so no save
/// has them.
fn give_weapons(vm: &mut Vm, pc: ObjId, pawn: ObjId) {
    let before = weapons(vm, pawn).len();
    with_cheats_allowed(vm, |vm| {
        crate::frontend::exec_command(vm, pc, "PackNHeat");
    });
    report(&format!("cheat: weapons {before} -> {}", weapons(vm, pawn).len()));
}

pub(crate) fn with_cheats_allowed(vm: &mut Vm, f: impl FnOnce(&mut Vm)) {
    let game = vm.level.and_then(|l| obj(vm, l, "Game"));
    let was = game.map(|g| CHEAT_FLAGS.map(|n| (n, flag(vm, g, n)))).unwrap_or_default();
    for (n, _) in was.iter().filter(|(n, _)| !n.is_empty()) {
        vm.set_prop(game.unwrap_or_default(), n, Value::Bool(true));
    }
    f(vm);
    for (n, v) in was.iter().filter(|(n, _)| !n.is_empty()) {
        vm.set_prop(game.unwrap_or_default(), n, Value::Bool(*v));
    }
}

fn hand_out(vm: &mut Vm, pc: ObjId, pawn: ObjId, g: Gift) -> String {
    let code = match g {
        Gift::Weapons => "PackNHeat",
        Gift::Medkits => "Healthful",
        Gift::Armor => "BlockMyAss",
        Gift::Ammo => {
            fill_ammo(vm, pawn);
            return "Ammo filled up".into();
        }
    };
    let mut known = false;
    with_cheats_allowed(vm, |vm| known = crate::frontend::exec_command(vm, pc, code));
    report(&format!("cheat: {code}: {}", if known { "done" } else { "the game has no such code" }));
    if known { format!("Got {}", g.name().to_lowercase()) } else { "This game doesn't have that one".into() }
}

fn weapons(vm: &Vm, pawn: ObjId) -> Vec<ObjId> {
    let mut found = Vec::new();
    let mut next = obj(vm, pawn, "Inventory");
    for _ in 0..300 {
        let Some(i) = next else { break };
        if vm.class_is_a(vm.objects[i].class, "Weapon") {
            found.push(i);
        }
        next = obj(vm, i, "Inventory");
    }
    found
}

/// Every weapon that uses ammo has all it can hold.
fn fill_ammo(vm: &mut Vm, pawn: ObjId) {
    for w in weapons(vm, pawn) {
        // The clipboard counts what the errand has collected as its ammo.
        if vm.class_is_a(vm.objects[w].class, "ClipboardWeapon") {
            continue;
        }
        let Some(ammo) = obj(vm, w, "AmmoType").filter(|&a| !flag(vm, a, "bInfinite")) else { continue };
        let n = |p: &str| vm.get_prop(ammo, p).map(|v| v.as_int()).unwrap_or(0);
        let max = n("MaxAmmo");
        if n("AmmoAmount") < max {
            vm.set_prop(ammo, "AmmoAmount", Value::Int(max));
        }
    }
}

/// Takes back what a save made with cheats on has kept (the main cheat puts its own part on again).
fn clean_save(vm: &mut Vm, pc: ObjId, pawn: ObjId) {
    vm.set_prop(pc, "bGodMode", Value::Bool(false));
    if let Some(g) = vm.level.and_then(|l| obj(vm, l, "Game")) {
        for n in CHEAT_FLAGS {
            if let Some(v) = vm.default_value(vm.objects[g].class, n).cloned() {
                vm.set_prop(g, n, v);
            }
        }
    }
    if flag(vm, pc, "bCheatFlying") || vm.state_name(pc).eq_ignore_ascii_case("PlayerFlying") {
        // (it may have been saved inside a wall, and where it flew in is not known any more)
        let open = nearest_path(vm, pawn).unwrap_or_else(|| vm.actor_loc(pawn));
        Flight { pc, pawn, open }.end(vm);
    }
    if flag(vm, pc, "bBehindView") {
        behind_view(vm, pc, false);
    }
}

// --- Noclip ------------------------------------------------------------------------------------

struct Flight {
    pc: ObjId,
    pawn: ObjId,
    /// The last place in the open, with ground below: where to land if it ends inside a wall.
    open: [f32; 3],
}

impl Flight {
    fn frame(&mut self, vm: &mut Vm) {
        if in_the_open(vm, self.pawn) == Some(true) {
            self.open = vm.actor_loc(self.pawn);
        } else if near_the_bottom(vm, self.pawn) {
            self.go_back(vm);
        }
        // Water, ladders and the like put the player on their feet again.
        let walked = ["PlayerWalking", "PlayerSwimming", "PlayerClimbing"].iter().any(|s| vm.state_name(self.pc).eq_ignore_ascii_case(s));
        if walked && alive(vm, self.pawn) {
            take_off(vm, self.pc, self.pawn);
        }
    }

    fn over(&self, vm: &Vm) -> bool {
        !live(vm, self.pc) || obj(vm, self.pc, "Pawn") != Some(self.pawn) || !alive(vm, self.pawn)
    }

    fn end(self, vm: &mut Vm) {
        if live(vm, self.pawn) && in_the_open(vm, self.pawn) == Some(false) {
            self.go_back(vm);
        }
        if live(vm, self.pc) {
            land(vm, self.pc, self.pawn);
        }
    }

    fn go_back(&self, vm: &mut Vm) {
        let h = vm.host();
        if !h.move_actor(vm, self.pawn, self.open, false) {
            vm.set_prop(self.pawn, "Location", Value::Vector(self.open));
        }
    }
}

/// Whether the pawn has flown so far below the level that it would soon count as fallen out of it,
/// which kills.
fn near_the_bottom(vm: &Vm, pawn: ObjId) -> bool {
    p2game::physics::current().is_some_and(|ph| vm.actor_loc(pawn)[2] < ph.world.borrow().kill_z + 1000.0)
}

/// The place nearest to the pawn that people walk through.
fn nearest_path(vm: &Vm, pawn: ObjId) -> Option<[f32; 3]> {
    let at = Vec3::from(vm.actor_loc(pawn));
    let paths = vm.actors.iter().filter(|&&a| live(vm, a) && vm.class_is_a(vm.objects[a].class, "PathNode")).map(|&a| vm.actor_loc(a));
    paths.min_by(|&a, &b| at.distance_squared(a.into()).total_cmp(&at.distance_squared(b.into())))
}

/// Whether the pawn is clear of the level's geometry and has some of it below. None without physics.
fn in_the_open(vm: &Vm, pawn: ObjId) -> Option<bool> {
    let ph = p2game::physics::current()?;
    let w = ph.world.borrow();
    let a = w.get(ph.bridge.borrow().phys(pawn)?)?;
    let at = Vec3::from(vm.actor_loc(pawn));
    Some(!w.level.encroaches(at, &a.cylinder()) && w.level.line(at, at - Vec3::Z * 50_000.0).is_some())
}

fn set_solid(vm: &mut Vm, pawn: ObjId, on: bool) {
    for n in ["bCollideWorld", "bCollideActors", "bBlockActors", "bBlockPlayers"] {
        vm.set_prop(pawn, n, Value::Bool(on));
    }
}

/// False if the game has no such state.
fn take_off(vm: &mut Vm, pc: ObjId, pawn: ObjId) -> bool {
    set_solid(vm, pawn, false);
    // (no drowning)
    vm.set_prop(pawn, "UnderWaterTime", Value::Float(-1.0));
    vm.set_prop(pc, "bCheatFlying", Value::Bool(true));
    let ok = go_to(vm, pc, "PlayerFlying");
    vm.set_prop(pawn, "Physics", Value::Byte(PHYS_FLYING));
    ok
}

/// Back to walking, or falling until there is ground, whatever state the flight was in.
fn land(vm: &mut Vm, pc: ObjId, pawn: ObjId) {
    vm.set_prop(pc, "bCheatFlying", Value::Bool(false));
    if !live(vm, pawn) {
        return;
    }
    set_solid(vm, pawn, true);
    if let Some(air) = vm.default_value(vm.objects[pawn].class, "UnderWaterTime").cloned() {
        vm.set_prop(pawn, "UnderWaterTime", air);
    }
    // The dead, and a pawn in other hands, stay as they are.
    if !alive(vm, pawn) || obj(vm, pc, "Pawn") != Some(pawn) {
        return;
    }
    vm.set_prop(pawn, "Physics", Value::Byte(PHYS_FALLING));
    go_to(vm, pc, "PlayerWalking");
    // (the states change it as they begin and end)
    if vm.get_prop(pawn, "Physics").is_some_and(|p| p.as_int() == PHYS_FLYING as i32) {
        vm.set_prop(pawn, "Physics", Value::Byte(PHYS_FALLING));
    }
}

fn go_to(vm: &mut Vm, pc: ObjId, state: &str) -> bool {
    if !vm.state_name(pc).eq_ignore_ascii_case(state) {
        if let Err(e) = vm.goto_state(pc, state, "") {
            vm.record_error(&format!("cheat {state}"), &e);
        }
    }
    vm.state_name(pc).eq_ignore_ascii_case(state)
}

// --- Gravity, third person -----------------------------------------------------------------------

struct Gravity {
    ph: Weak<PhysHost>,
    was: MapGravity,
}

/// The map's own values: outside the volumes, and each volume's.
struct MapGravity(Vec3, Vec<(ActorId, Vec3)>);

/// Physics reads the volumes at load and keeps its own copy, so this is all there is to change.
fn scale_gravity(w: &mut PhysWorld, by: f32) -> MapGravity {
    let volumes = w.ids().into_iter().filter_map(|id| Some((id, w.get(id)?.volume.as_ref()?.gravity))).collect();
    let was = MapGravity(w.default_volume_info.gravity, volumes);
    set_gravity(w, &was, by);
    was
}

fn restore_gravity(w: &mut PhysWorld, was: &MapGravity) {
    set_gravity(w, was, 1.0);
}

fn set_gravity(w: &mut PhysWorld, of: &MapGravity, by: f32) {
    w.default_volume_info.gravity = of.0 * by;
    for &(id, g) in &of.1 {
        if let Some(v) = w.get_mut(id).and_then(|a| a.volume.as_mut()) {
            v.gravity = g * by;
        }
    }
}

fn behind_view(vm: &mut Vm, pc: ObjId, on: bool) {
    crate::frontend::exec_command(vm, pc, if on { "BehindView 1" } else { "BehindView 0" });
    if flag(vm, pc, "bBehindView") != on {
        vm.set_prop(pc, "bBehindView", Value::Bool(on));
    }
}

// --- The Dude's line ----------------------------------------------------------------------------

/// What to look for in a line's name, the best first. The next ones count only while there are
/// fewer than MIN_LINES to choose from.
const WORDS: [&[&str]; 3] = [&["laugh"], &["giggle", "chuckle", "cackle", "haha", "hehe"], &["yeah", "crazy", "smile", "enjoy", "happy", "party", "nice", "great", "sweet", "fun"]];
const MIN_LINES: usize = 3;
/// In the name or package of a laugh: someone else's.
const OTHERS: &[&str] = &["dialog", "female", "woman", "girl", "gary", "krotchy", "crowd", "audience", "kid", "child", "cop", "swat", "bum", "priest", "habib", "zombie", "monkey", "cat", "dog", "osama", "uncle"];
const SECONDS: std::ops::RangeInclusive<f32> = 0.6..=7.0;
/// Lines tried in one go when they turn out unreadable, or too short or long.
const TRIES: usize = 12;
const LOGGED: usize = 60;
const MAX_FILE: u64 = 30 << 20;

struct Line {
    name: String,
    file: PathBuf,
    /// Where in the package it is; None for a file of the player's own.
    export: Option<usize>,
}

/// The lines of the game that suit, by name alone, and what to log of the search.
fn find_lines(packages: &[(String, PathBuf)]) -> (Vec<Line>, String) {
    let mut lines = Vec::new();
    let mut left = Vec::new();
    for (_, file) in packages.iter().filter(|(n, _)| n.contains("dude")) {
        left.extend(sounds_of(file));
    }
    let all: Vec<String> = left.iter().map(|l| l.name.clone()).collect();
    for words in WORDS {
        if lines.len() < MIN_LINES {
            let (fit, rest): (Vec<Line>, Vec<Line>) = left.into_iter().partition(|l| words.iter().any(|w| last_name(&l.name).contains(w)));
            lines.extend(fit);
            left = rest;
        }
    }
    if lines.is_empty() {
        let others = |n: &str| OTHERS.iter().any(|w| n.contains(w));
        for (_, file) in packages.iter().filter(|(n, _)| !n.contains("dude") && !others(n)) {
            lines.extend(sounds_of(file).into_iter().filter(|l| last_name(&l.name).contains("laugh") && !others(&l.name.to_ascii_lowercase())));
        }
    }
    // Without a fitting one, all there are: a name to add to WORDS may be among them.
    let shown: Vec<&str> = if lines.is_empty() { all.iter().map(|n| n.as_str()).take(LOGGED).collect() } else { lines.iter().map(|l| l.name.as_str()).take(LOGGED).collect() };
    let note = format!("cheat: {} of the Dude's sounds, {} fit: {}", all.len(), lines.len(), shown.join(" "));
    (lines, note)
}

fn last_name(path: &str) -> String {
    path.rsplit('.').next().unwrap_or(path).to_ascii_lowercase()
}

/// The sounds of a package, not decoded.
fn sounds_of(file: &std::path::Path) -> Vec<Line> {
    let Ok(pkg) = upkg::Package::open(file) else { return Vec::new() };
    let plain = |&i: &usize| pkg.export_class(i).eq_ignore_ascii_case("Sound");
    upkg::sound::sound_exports(&pkg).into_iter().filter(plain).map(|i| Line { name: pkg.full_path(upkg::ObjRef::Export(i)), file: file.to_path_buf(), export: Some(i) }).collect()
}

/// The player's own lines: what is in a folder named Cheat among the app's documents.
fn own_lines() -> Vec<Line> {
    if !cfg!(target_os = "ios") {
        return Vec::new();
    }
    let entries = |d: PathBuf| std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path());
    let Some(home) = std::env::var_os("HOME") else { return Vec::new() };
    let folders = entries(PathBuf::from(home).join("Documents")).filter(|p| p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("Cheat")));
    let fits = |p: &PathBuf| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("ogg") || e.eq_ignore_ascii_case("wav")) && p.metadata().is_ok_and(|m| m.is_file() && m.len() <= MAX_FILE);
    folders.flat_map(entries).filter(fits).map(|file| Line { name: file.display().to_string(), file, export: None }).collect()
}

fn decode(l: &Line) -> Option<SoundData> {
    let Some(i) = l.export else { return p2sound::load::decode_file(&l.file).filter(|d| d.frames() > 0) };
    let pkg = upkg::Package::open(&l.file).ok()?;
    let pcm = upkg::sound::read_sound(&pkg, i).ok()?.decode_pcm().ok()?;
    Some(SoundData::from_pcm(&l.name, &pcm)).filter(|d| SECONDS.contains(&d.duration()))
}

/// The order to try `n` lines in: any, but the last one said comes last.
fn order(n: usize, last: Option<usize>, mut seed: u64) -> Vec<usize> {
    let mut v: Vec<usize> = (0..n).filter(|&i| Some(i) != last).collect();
    for i in (1..v.len()).rev() {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        v.swap(i, (seed >> 33) as usize % (i + 1));
    }
    v.extend(last.filter(|&i| i < n));
    v
}

struct Said {
    /// The game's lines, once looked up.
    lines: Vec<Line>,
    pick: Option<(String, Arc<SoundData>)>,
    log: Vec<String>,
}

/// Looks the lines up if that was not done yet, and picks and decodes one.
fn choose(lib: Arc<Library>, lines: Option<Vec<Line>>, last: Option<String>, seed: u64) -> Said {
    let mut log = Vec::new();
    let mut lines = lines.unwrap_or_else(|| {
        let (lines, note) = find_lines(&lib.sound_packages());
        log.push(note);
        lines
    });
    let mut own = own_lines();
    let from = if own.is_empty() { &mut lines } else { &mut own };
    let last = from.iter().position(|l| Some(&l.name) == last.as_ref());
    let mut useless = Vec::new();
    let mut pick = None;
    for i in order(from.len(), last, seed).into_iter().take(TRIES) {
        match decode(&from[i]) {
            Some(d) => {
                pick = Some((from[i].name.clone(), Arc::new(d)));
                break;
            }
            None => useless.push(from[i].name.clone()),
        }
    }
    from.retain(|l| !useless.contains(&l.name));
    log.push(format!("cheat: says {}", pick.as_ref().map(|(n, d)| format!("{n} ({:.1} s)", d.duration())).unwrap_or("nothing".into())));
    Said { lines, pick, log }
}

/// One line at a time. Looking up and decoding are off the main thread: opening the game's sound
/// packages takes longer than a frame.
#[derive(Default)]
struct Voice {
    lines: Option<Vec<Line>>,
    last: Option<String>,
    choosing: Option<JoinHandle<Said>>,
    playing: Option<u64>,
}

impl Voice {
    fn speak(&mut self, lib: &Arc<Library>) {
        if self.choosing.is_some() || self.playing.is_some() || p2game::audio::audio().is_none() {
            return;
        }
        let (lib, lines, last) = (lib.clone(), self.lines.take(), self.last.clone());
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
        self.choosing = std::thread::Builder::new().name("cheat-line".into()).spawn(move || choose(lib, lines, last, seed)).ok();
    }

    /// `wanted`: the main cheat is still on; a line found too late is not said.
    fn frame(&mut self, wanted: bool) {
        let Some(audio) = p2game::audio::audio().filter(|_| self.choosing.is_some() || self.playing.is_some()) else { return };
        self.playing = self.playing.filter(|&v| audio.keep_playing(v));
        if let Some(said) = self.choosing.take_if(|h| h.is_finished()).and_then(|h| h.join().ok()) {
            self.lines = Some(said.lines);
            said.log.iter().for_each(|l| report(l));
            if let Some((name, sound)) = said.pick.filter(|_| wanted) {
                self.playing = audio.play_flat(&sound);
                self.last = Some(name);
            }
        }
    }
}

#[cfg(test)]
#[path = "../../uscript/tests/fake/mod.rs"]
mod fake;

#[cfg(test)]
mod tests {
    use super::*;
    use fake::World;

    fn bools(vm: &Vm, o: ObjId, names: &[&str]) -> Vec<bool> {
        names.iter().map(|n| flag(vm, o, n)).collect()
    }

    const SOLID: [&str; 4] = ["bCollideWorld", "bCollideActors", "bBlockActors", "bBlockPlayers"];

    fn state(vm: &Vm, w: &World) -> (String, i32, Vec<bool>, f32, bool) {
        let n = |o: ObjId, p: &str| vm.get_prop(o, p).unwrap().clone();
        (vm.state_name(w.pc), n(w.pawn, "Physics").as_int(), bools(vm, w.pawn, &SOLID), n(w.pawn, "UnderWaterTime").as_float(), flag(vm, w.pc, "bCheatFlying"))
    }

    #[test]
    fn switches_say_what_they_do_in_a_row_of_the_menu() {
        for (i, s) in Switch::ALL.into_iter().enumerate() {
            assert_eq!(s as usize, i);
            assert!(!s.name().is_empty() && !s.about().is_empty() && s.about().chars().count() <= 38, "{s:?}");
        }
    }

    #[test]
    fn a_code_the_game_lacks_is_owned_up_to() {
        let (mut vm, w) = fake::world("gifts");
        assert_eq!(hand_out(&mut vm, w.pc, w.pawn, Gift::Ammo), "Ammo filled up");
        assert_eq!(hand_out(&mut vm, w.pc, w.pawn, Gift::Medkits), "This game doesn't have that one");
        assert!(!flag(&vm, w.game, "bAllowCManager"));
    }

    #[test]
    fn noclip_ends_walking_with_everything_back() {
        let (mut vm, w) = fake::world("noclip");
        assert!(take_off(&mut vm, w.pc, w.pawn));
        assert_eq!(state(&vm, &w), ("PlayerFlying".into(), PHYS_FLYING as i32, vec![false; 4], -1.0, true));
        let landed = ("PlayerWalking".to_string(), PHYS_FALLING as i32, vec![true; 4], 20.0, false);
        land(&mut vm, w.pc, w.pawn);
        assert_eq!(state(&vm, &w), landed);
        // The game changed the state meanwhile: it is brought back to flying, and still lands.
        let mut f = Flight { pc: w.pc, pawn: w.pawn, open: [0.0; 3] };
        take_off(&mut vm, w.pc, w.pawn);
        vm.goto_state(w.pc, "PlayerSwimming", "").unwrap();
        vm.set_prop(w.pawn, "Physics", Value::Byte(3));
        f.frame(&mut vm);
        assert_eq!(vm.state_name(w.pc), "PlayerFlying");
        vm.goto_state(w.pc, "PlayerSwimming", "").unwrap();
        f.end(&mut vm);
        assert_eq!(state(&vm, &w), landed);
    }

    #[test]
    fn landing_leaves_the_dead_dead() {
        let (mut vm, w) = fake::world("dead");
        take_off(&mut vm, w.pc, w.pawn);
        vm.goto_state(w.pc, "Dead", "").unwrap();
        let f = Flight { pc: w.pc, pawn: w.pawn, open: [0.0; 3] };
        assert!(!f.over(&vm));
        vm.set_prop(w.pawn, "Health", Value::Int(0));
        assert!(f.over(&vm));
        f.end(&mut vm);
        assert_eq!(vm.state_name(w.pc), "Dead");
        assert_eq!(bools(&vm, w.pawn, &SOLID), [true; 4]);
    }

    #[test]
    fn ammo_is_filled_in_every_weapon_that_uses_any() {
        let (mut vm, w) = fake::world("ammo");
        // (held, most it takes, endless by itself) -> held afterwards
        let cases = [("Weapon", 3, 50, false, 50), ("Weapon", 0, 10, false, 10), ("Weapon", 60, 50, false, 60), ("Weapon", 0, 0, false, 0), ("Weapon", 1, 9, true, 1), ("ClipboardWeapon", 2, 10, false, 2)];
        let ammo: Vec<ObjId> = cases.iter().map(|&(class, have, max, endless, _)| w.give(&mut vm, class, have, max, endless)).collect();
        assert_eq!(weapons(&vm, w.pawn).len(), cases.len());
        fill_ammo(&mut vm, w.pawn);
        let have: Vec<i32> = ammo.iter().map(|&a| vm.get_prop(a, "AmmoAmount").unwrap().as_int()).collect();
        assert_eq!(have, cases.map(|c| c.4));
    }

    #[test]
    fn cheat_flags_are_up_only_for_the_code() {
        let (mut vm, w) = fake::world("flags");
        vm.set_prop(w.game, "bWarnedCheater", Value::Bool(true));
        with_cheats_allowed(&mut vm, |vm| assert_eq!(bools(vm, w.game, &CHEAT_FLAGS), [true, true]));
        assert_eq!(bools(&vm, w.game, &CHEAT_FLAGS), [false, true]);
    }

    #[test]
    fn a_loaded_save_keeps_no_cheat() {
        let (mut vm, w) = fake::world("save");
        take_off(&mut vm, w.pc, w.pawn);
        for (o, n) in [(w.pc, "bGodMode"), (w.pc, "bBehindView"), (w.game, "bAllowCManager"), (w.game, "bWarnedCheater")] {
            vm.set_prop(o, n, Value::Bool(true));
        }
        clean_save(&mut vm, w.pc, w.pawn);
        assert_eq!(bools(&vm, w.pc, &["bGodMode", "bBehindView", "bCheatFlying"]), [false; 3]);
        assert_eq!(bools(&vm, w.game, &CHEAT_FLAGS), [false; 2]);
        assert_eq!(vm.state_name(w.pc), "PlayerWalking");
        // Saved in flight without the flag.
        take_off(&mut vm, w.pc, w.pawn);
        vm.set_prop(w.pc, "bCheatFlying", Value::Bool(false));
        clean_save(&mut vm, w.pc, w.pawn);
        assert_eq!(vm.state_name(w.pc), "PlayerWalking");
        assert_eq!(bools(&vm, w.pawn, &SOLID), [true; 4]);
    }

    #[test]
    fn the_way_out_of_a_wall_is_the_nearest_path() {
        let (mut vm, w) = fake::world("paths");
        assert_eq!(nearest_path(&vm, w.pawn), None);
        vm.set_prop(w.pawn, "Location", Value::Vector([100.0, 0.0, 0.0]));
        for x in [-50.0, 180.0, 900.0] {
            let p = fake::spawn(&mut vm, "PathNode");
            vm.set_prop(p, "Location", Value::Vector([x, 0.0, 0.0]));
        }
        assert_eq!(nearest_path(&vm, w.pawn), Some([180.0, 0.0, 0.0]));
    }

    #[test]
    fn gravity_comes_back_exactly() {
        let mut w = PhysWorld::new(Arc::new(p2collide::World::from_triangles(vec![[Vec3::ZERO, Vec3::X, Vec3::Y]])));
        w.default_volume_info.gravity = Vec3::new(0.0, 0.0, -950.0);
        let mut a = p2physics::Actor::new("PhysicsVolume", Vec3::ZERO);
        a.volume = Some(p2physics::VolumeInfo { gravity: Vec3::new(10.0, 0.0, -333.3), ..Default::default() });
        let id = w.add(a);
        let of = |w: &PhysWorld| (w.default_volume_info.gravity, w.get(id).unwrap().volume.as_ref().unwrap().gravity);
        let before = of(&w);
        let was = scale_gravity(&mut w, LOW_GRAVITY);
        assert_eq!(of(&w), (before.0 * LOW_GRAVITY, before.1 * LOW_GRAVITY));
        restore_gravity(&mut w, &was);
        assert_eq!(of(&w), before);
    }

    /// A package of sounds that hold nothing, so finding them must not decode them.
    fn package(dir: &std::path::Path, stem: &str, names: &[&str]) -> (String, PathBuf) {
        let mut w = upkg::writer::PackageWriter::new();
        let class = w.import_path("Engine.Sound", "Core", "Class");
        for n in names {
            w.add_export(class, upkg::ObjRef::Null, n, 0);
        }
        let file = dir.join(format!("{stem}.uax"));
        std::fs::write(&file, w.finish()).unwrap();
        (stem.to_ascii_lowercase(), file)
    }

    #[test]
    fn lines_are_found_by_name() {
        let dir = fake::dir("lines");
        let names = |p: &[(String, PathBuf)]| find_lines(p).0.into_iter().map(|l| l.name).collect::<Vec<_>>();
        let dude = package(&dir, "TheDude", &["dude_hello", "dude_laugh", "dude_nicemess", "dude_Laughs2", "dude_chuckle"]);
        let man = package(&dir, "SomeDialog", &["man_laugh"]);
        let misc = package(&dir, "MiscSounds", &["door", "evil_laugh", "girl_laugh"]);
        let all = [dude, man.clone(), misc.clone()];
        assert_eq!(names(&all), ["thedude.dude_laugh", "thedude.dude_Laughs2", "thedude.dude_chuckle"]);
        // Nothing of his: a laugh that may be, or silence.
        assert_eq!(names(&[man.clone(), misc]), ["miscsounds.evil_laugh"]);
        assert!(names(&[man]).is_empty());
        let (_, note) = find_lines(&[package(&dir, "Dude2", &["a1", "a2"])]);
        assert!(note.contains("0 fit: dude2.a1 dude2.a2"), "{note}");
    }

    #[test]
    fn no_line_is_said_twice_running() {
        for seed in 0..200 {
            let v = order(5, Some(3), seed);
            assert_eq!(v[4], 3);
            let mut all = v.clone();
            all.sort();
            assert_eq!(all, [0, 1, 2, 3, 4]);
        }
        assert_eq!(order(1, Some(0), 7), [0]);
        assert!(order(0, None, 7).is_empty());
        let firsts: std::collections::HashSet<usize> = (0..200).map(|s| order(5, None, s)[0]).collect();
        assert_eq!(firsts.len(), 5);
    }
}
