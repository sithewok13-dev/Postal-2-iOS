//! A made-up game for tests that must run without the installed one: a Core.u whose only content is
//! the player's states, and classes with the properties the tests need.
#![allow(dead_code)]

use std::path::PathBuf;
use upkg::ObjRef;
use upkg::writer::{Bytes, PackageWriter, raw_ref};
use uscript::vm::{ClassId, ClassInfo, FieldId, ObjId, Slot, Ty, Value, Vm};

pub struct World {
    pub game: ObjId,
    pub pc: ObjId,
    pub pawn: ObjId,
}

/// A new empty folder of the test's own.
pub fn dir(test: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("p2fake-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

const STATES: [&str; 5] = ["PlayerWalking", "PlayerFlying", "PlayerSwimming", "PlayerClimbing", "Dead"];

/// Export 0 holds the states; the classes point at it.
fn core() -> Vec<u8> {
    let mut w = PackageWriter::new();
    let class = w.import("Core", "Class", ObjRef::Null, "State");
    let holder = w.add_export(class, ObjRef::Null, "Holder", 0);
    let states = STATES.map(|n| w.add_export(class, holder, n, 0));
    for i in 0..=states.len() {
        let next = if i == 0 { ObjRef::Null } else { states.get(i).copied().unwrap_or(ObjRef::Null) };
        let children = if i == 0 { states[0] } else { ObjRef::Null };
        let mut b = Bytes::default();
        // No properties, super, next, script text, children, friendly name.
        for r in [w.name("None") as i32, 0, raw_ref(next), 0, raw_ref(children), 0] {
            b.compact(r);
        }
        // Line, text position, script size.
        for _ in 0..3 {
            b.i32(0);
        }
        b.u64(0);
        b.u64(u64::MAX);
        b.u16(u16::MAX);
        b.u32(0);
        w.set_data(i, b.0, 0);
    }
    w.finish()
}

pub fn class(vm: &mut Vm, name: &str, super_: Option<ClassId>, props: &[(&str, Ty, Value)]) -> ClassId {
    let field = FieldId { pkg: 0, export: 0 };
    let (mut slots, mut defaults) = super_.map(|s| (vm.classes[s].slots.clone(), vm.classes[s].defaults.clone())).unwrap_or_default();
    for (n, ty, v) in props {
        slots.push(Slot { name: n.to_string(), field, ty: ty.clone(), flags: 0 });
        defaults.push(v.clone());
    }
    let slot_index = slots.iter().enumerate().map(|(i, s)| (s.name.to_ascii_lowercase().into(), i)).collect();
    vm.classes.push(ClassInfo { field, name: name.into(), package: "Fake".into(), super_, flags: 0, slots, slot_by_field: Default::default(), defaults, slot_index, slot_hash: None });
    vm.classes.len() - 1
}

/// A player with a pawn, in a level with a GameInfo.
pub fn world(test: &str) -> (Vm, World) {
    let d = dir(test);
    std::fs::write(d.join("Core.u"), core()).unwrap();
    let mut vm = Vm::new(&d).expect("vm");
    let b = |n: &'static str, v: bool| (n, Ty::Bool, Value::Bool(v));
    let i = |n: &'static str, v: i32| (n, Ty::Int, Value::Int(v));
    let f = |n: &'static str, v: f32| (n, Ty::Float, Value::Float(v));
    let o = |n: &'static str| (n, Ty::Object, Value::Object(None));
    let actor = class(&mut vm, "Actor", None, &[f("Ticks", 0.0), f("TimerRate", 0.0), f("TimerCounter", 0.0), b("bTimerLoop", false), f("LifeSpan", 0.0), ("Location", Ty::Vector, Value::Vector([0.0; 3])), ("Rotation", Ty::Rotator, Value::Rotator([0; 3])), o("Owner")]);
    let level = class(&mut vm, "LevelInfo", Some(actor), &[o("Game"), f("TimeSeconds", 0.0), f("TimeDilation", 1.0)]);
    let game = class(&mut vm, "GameInfo", Some(actor), &[b("bAllowCManager", false), b("bWarnedCheater", false)]);
    let pawn = class(&mut vm, "Pawn", Some(actor), &[i("Health", 100), ("Physics", Ty::Byte, Value::Byte(1)), b("bCollideWorld", true), b("bCollideActors", true), b("bBlockActors", true), b("bBlockPlayers", true), f("UnderWaterTime", 20.0), o("Controller"), o("Inventory"), o("Weapon")]);
    let controller = class(&mut vm, "Controller", Some(actor), &[o("Pawn"), o("Enemy")]);
    let player = class(&mut vm, "PlayerController", Some(controller), &[b("bGodMode", false), b("bCheatFlying", false), b("bBehindView", false)]);
    class(&mut vm, "AIController", Some(controller), &[]);
    let inventory = class(&mut vm, "Inventory", Some(actor), &[o("Inventory")]);
    let weapon = class(&mut vm, "Weapon", Some(inventory), &[o("AmmoType")]);
    class(&mut vm, "PathNode", Some(actor), &[]);
    class(&mut vm, "ClipboardWeapon", Some(weapon), &[]);
    class(&mut vm, "Ammunition", Some(inventory), &[i("AmmoAmount", 0), i("MaxAmmo", 0), b("bInfinite", false)]);
    let [level, game, pawn, pc] = [level, game, pawn, player].map(|c| vm.new_object(c));
    vm.actors = vec![level, game, pawn, pc];
    vm.level = Some(level);
    vm.set_prop(level, "Game", Value::Object(Some(game)));
    vm.set_prop(pc, "Pawn", Value::Object(Some(pawn)));
    vm.set_prop(pawn, "Controller", Value::Object(Some(pc)));
    vm.goto_state(pc, "PlayerWalking", "").unwrap();
    (vm, World { game, pc, pawn })
}

pub fn spawn(vm: &mut Vm, class: &str) -> ObjId {
    let c = vm.classes.iter().position(|c| c.name == class).unwrap();
    let a = vm.new_object(c);
    vm.actors.push(a);
    a
}

impl World {
    /// Gives the pawn a weapon; returns its ammo.
    pub fn give(&self, vm: &mut Vm, class: &str, have: i32, max: i32, endless: bool) -> ObjId {
        let (w, a) = (spawn(vm, class), spawn(vm, "Ammunition"));
        vm.set_prop(a, "AmmoAmount", Value::Int(have));
        vm.set_prop(a, "MaxAmmo", Value::Int(max));
        vm.set_prop(a, "bInfinite", Value::Bool(endless));
        vm.set_prop(w, "AmmoType", Value::Object(Some(a)));
        // In the chain before what is there: weapon, its ammo, the rest.
        let first = vm.get_prop(self.pawn, "Inventory").unwrap().clone();
        vm.set_prop(a, "Inventory", first);
        vm.set_prop(w, "Inventory", Value::Object(Some(a)));
        vm.set_prop(self.pawn, "Inventory", Value::Object(Some(w)));
        a
    }
}

/// Someone the AI drives: controller, pawn and the weapon it carries.
pub fn someone(vm: &mut Vm) -> [ObjId; 3] {
    let [c, p, w] = ["AIController", "Pawn", "Weapon"].map(|n| spawn(vm, n));
    vm.set_prop(c, "Pawn", Value::Object(Some(p)));
    vm.set_prop(p, "Controller", Value::Object(Some(c)));
    vm.set_prop(w, "Owner", Value::Object(Some(p)));
    [c, p, w]
}
