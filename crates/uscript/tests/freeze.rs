//! `Vm::frozen_ai`: who the world holds still.

mod fake;

use uscript::vm::{ObjId, Value, Vm};

/// How far each actor's timer has run: it runs with the actor's tick.
fn timers(vm: &Vm, of: &[ObjId]) -> Vec<bool> {
    of.iter().map(|&a| vm.get_prop(a, "TimerCounter").unwrap().as_float() > 0.0).collect()
}

fn tick(vm: &mut Vm) {
    for a in vm.actors.clone() {
        vm.set_prop(a, "TimerRate", Value::Float(100.0));
        vm.set_prop(a, "TimerCounter", Value::Float(0.0));
    }
    vm.tick_world(0.1);
}

#[test]
fn freezing_holds_people_and_nothing_else() {
    let (mut vm, w) = fake::world("freeze");
    let first = fake::someone(&mut vm);
    let bystander = fake::spawn(&mut vm, "Pawn");
    let gun = fake::spawn(&mut vm, "Weapon");
    vm.set_prop(gun, "Owner", Value::Object(Some(w.pawn)));
    tick(&mut vm);
    assert_eq!(timers(&vm, &first), [true; 3]);
    vm.frozen_ai = true;
    // Someone new is held from the start.
    let new = fake::someone(&mut vm);
    tick(&mut vm);
    assert_eq!(timers(&vm, &first), [false; 3]);
    assert_eq!(timers(&vm, &new), [false; 3]);
    assert_eq!(timers(&vm, &[w.pc, w.pawn, gun, bystander, w.game]), [true; 5]);
    // The dead go on dying.
    vm.set_prop(new[1], "Health", Value::Int(0));
    tick(&mut vm);
    assert_eq!(timers(&vm, &new), [true; 3]);
    assert_eq!(timers(&vm, &first), [false; 3]);
    vm.frozen_ai = false;
    tick(&mut vm);
    assert_eq!(timers(&vm, &first), [true; 3]);
}
