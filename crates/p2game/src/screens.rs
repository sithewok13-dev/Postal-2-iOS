//! Tapping through the game's full-screen pages (the map with the day's errands, the newspaper).
//! They close with an end key, but only heed it once they have shown everything, which takes the map
//! a good while: it writes the errands one by one. So a tap before that runs the page's own clock
//! ahead until it waits for the player, and the next one closes it.

use p2input::Key;
use uscript::vm::{ObjId, Value, Vm};

use crate::perflog::report;

/// One step of a page's clock, and how many go into a frame while it is hurried.
const STEP: f32 = 0.05;
const STEPS: usize = 20;
/// The furthest a tap runs a page ahead.
const FURTHEST: f32 = 120.0;
/// A page on which nothing has changed for this long, and that has nothing planned, is waiting.
const QUIET: f32 = 0.3;

/// What changes on a page while it is still busy.
type Look = (String, Vec<Value>);

#[derive(Default)]
pub(crate) struct Pages {
    seen: Option<(ObjId, Look)>,
    quiet: f32,
    /// Hurrying, by this much so far.
    ahead: Option<f32>,
    /// It was run ahead as far as it goes and never came to wait: from here a tap closes it as soon
    /// as it takes one.
    restless: bool,
}

fn on(vm: &Vm, o: ObjId, name: &str) -> bool {
    vm.get_prop(o, name).is_some_and(|v| v.as_bool())
}

/// The page that is up.
fn page(vm: &Vm, pc: ObjId) -> Option<ObjId> {
    vm.get_prop(pc, "CurrentScreen").and_then(|v| v.as_obj()).filter(|&s| !vm.objects[s].deleted && on(vm, s, "bIsRunning"))
}

/// Its clock and its own tick, as `frontend` runs them.
pub(crate) fn step(vm: &mut Vm, page: ObjId) {
    if let Some(l) = vm.level {
        let now = vm.get_prop(l, "TimeSecondsAlways").map_or(0.0, |v| v.as_float());
        vm.set_prop(l, "TimeSecondsAlways", Value::Float(now + STEP));
    }
    vm.fire_event(page, "Tick", vec![Value::Float(STEP)]);
}

impl Pages {
    /// Looks at the page once more, `dt` later; whether it waits for the player.
    fn waits(&mut self, vm: &Vm, page: ObjId, dt: f32) -> bool {
        let props = ["RevealErrand", "RevealCount", "bDelayedGoto", "DelayTime", "bShowMsg"];
        let look = (vm.state_name(page).to_string(), props.iter().filter_map(|p| vm.get_prop(page, p).cloned()).collect());
        let now = Some((page, look));
        if self.seen == now {
            self.quiet += dt;
        } else {
            (self.seen, self.quiet) = (now, 0.0);
        }
        !on(vm, page, "bDelayedGoto") && (self.quiet >= QUIET || on(vm, page, "bShowMsg"))
    }

    /// Once a frame, before the game's input. The key to press for the player, if any.
    pub(crate) fn frame(&mut self, vm: &mut Vm, pc: ObjId, dt: f32, tapped: bool, step: &mut dyn FnMut(&mut Vm, ObjId)) -> Option<Key> {
        let Some(mut p) = page(vm, pc) else {
            *self = Pages::default();
            return None;
        };
        let mut waits = self.waits(vm, p, dt);
        if tapped && self.ahead.is_none() {
            if waits || self.restless && !on(vm, p, "bDelayedGoto") {
                return Some(end_key(vm, p));
            }
            self.ahead = Some(0.0);
        }
        let mut ahead = self.ahead?;
        for _ in 0..STEPS {
            if waits || ahead >= FURTHEST {
                report(&format!("screen: {} hurried by {ahead:.1} s, now in {}{}", vm.classes[vm.objects[p].class].name, vm.state_name(p), if waits { "" } else { ", still busy" }));
                self.ahead = None;
                self.restless = !waits;
                return None;
            }
            step(vm, p);
            ahead += STEP;
            match page(vm, pc) {
                Some(next) => p = next,
                None => {
                    *self = Pages::default();
                    return None;
                }
            }
            waits = self.waits(vm, p, STEP);
        }
        self.ahead = Some(ahead);
        None
    }
}

fn end_key(vm: &Vm, page: ObjId) -> Key {
    match vm.get_prop(page, "EndKeys") {
        Some(Value::Array(k)) if !k.is_empty() => Key(k[0].as_int() as u8),
        _ => Key::ENTER,
    }
}

#[cfg(test)]
#[path = "../../uscript/tests/fake/mod.rs"]
mod fake;

#[cfg(test)]
mod tests {
    use super::*;
    use uscript::vm::Ty;

    /// A map that writes three errands, 4 s each, then waits.
    fn map(test: &str) -> (Vm, ObjId, ObjId) {
        let (mut vm, _) = fake::world(test);
        let b = |n: &'static str, v: bool| (n, Ty::Bool, Value::Bool(v));
        let screen = fake::class(&mut vm, "MapScreen", None, &[b("bIsRunning", true), b("bDelayedGoto", true), b("bShowMsg", false), ("RevealErrand", Ty::Int, Value::Int(0)), ("Clock", Ty::Float, Value::Float(0.0))]);
        let player = fake::class(&mut vm, "ScreenPlayer", None, &[("CurrentScreen", Ty::Object, Value::Object(None))]);
        let (s, pc) = (vm.new_object(screen), vm.new_object(player));
        vm.set_prop(pc, "CurrentScreen", Value::Object(Some(s)));
        (vm, pc, s)
    }

    fn write(vm: &mut Vm, s: ObjId) {
        let t = vm.get_prop(s, "Clock").unwrap().as_float() + STEP;
        vm.set_prop(s, "Clock", Value::Float(t));
        vm.set_prop(s, "RevealErrand", Value::Int((t / 4.0).min(3.0) as i32));
        vm.set_prop(s, "bDelayedGoto", Value::Bool(t < 12.0));
    }

    #[test]
    fn a_tap_finishes_the_writing_and_the_next_closes() {
        let (mut vm, pc, s) = map("pages");
        let mut p = Pages::default();
        assert_eq!(p.frame(&mut vm, pc, 0.016, false, &mut write), None);
        assert_eq!(vm.get_prop(s, "Clock").unwrap().as_float(), 0.0, "in its own time until tapped");
        assert_eq!(p.frame(&mut vm, pc, 0.016, true, &mut write), None);
        let frames = (0..60).take_while(|_| p.ahead.is_some() && p.frame(&mut vm, pc, 0.016, false, &mut write).is_none()).count();
        assert!(frames < 20, "{frames}");
        let clock = vm.get_prop(s, "Clock").unwrap().as_float();
        assert!((12.0..13.0).contains(&clock) && vm.get_prop(s, "RevealErrand").unwrap().as_int() == 3, "{clock}");
        assert_eq!(p.frame(&mut vm, pc, 0.016, true, &mut write), Some(Key::ENTER));
        // On its way out nothing is pressed again, and once it is gone nothing is left over.
        vm.set_prop(s, "bDelayedGoto", Value::Bool(true));
        assert_eq!(p.frame(&mut vm, pc, 0.016, true, &mut |vm, s| drop(vm.set_prop(s, "bIsRunning", Value::Bool(false)))), None);
        assert!(p.ahead.is_none() && p.seen.is_none());
        assert_eq!(p.frame(&mut vm, pc, 0.016, true, &mut write), None);
    }

    #[test]
    fn a_page_that_never_waits_is_let_go_of() {
        let (mut vm, pc, _) = map("busy");
        let mut p = Pages::default();
        p.frame(&mut vm, pc, 0.016, true, &mut |_, _| {});
        for _ in 0..130 {
            p.frame(&mut vm, pc, 0.016, false, &mut |_, _| {});
        }
        assert!(p.ahead.is_none());
    }

    /// Pages of every sort, tapped once a second: each is closed in the end, by one press.
    #[test]
    fn tapping_gets_through_any_page() {
        for seed in 0..300u32 {
            let (mut vm, pc, s) = map(&format!("any{seed}"));
            let mut n = seed.wrapping_mul(2654435761) | 1;
            let mut rnd = |to: u32| {
                n ^= n << 13;
                n ^= n >> 17;
                n ^= n << 5;
                n % to
            };
            // How long it writes, how long each errand takes, and what it does once done: rests, shows
            // its message, or goes on changing with or without a delay in between.
            let (busy, each, then) = (rnd(40) as f32 * 0.5, 0.2 + rnd(40) as f32 * 0.1, rnd(4));
            let own = move |vm: &mut Vm, s: ObjId, dt: f32| {
                let t = vm.get_prop(s, "Clock").unwrap().as_float() + dt;
                vm.set_prop(s, "Clock", Value::Float(t));
                let writing = t < busy;
                if writing || then >= 2 {
                    vm.set_prop(s, "RevealErrand", Value::Int((t / each.min(if writing { 9.0 } else { 0.2 })) as i32));
                }
                vm.set_prop(s, "bDelayedGoto", Value::Bool(writing || then == 3 && t % 1.3 < 0.6));
                vm.set_prop(s, "bShowMsg", Value::Bool(!writing && then == 1));
            };
            let mut p = Pages::default();
            let dt = 1.0 / 60.0;
            let closed = (0..60 * 60).find(|f| {
                own(&mut vm, s, dt);
                let key = p.frame(&mut vm, pc, dt, f % 61 == 60, &mut |vm, s| own(vm, s, STEP));
                assert!(key.is_none() || !on(&vm, s, "bDelayedGoto"), "{seed}: pressed while it was on its way");
                key.is_some()
            });
            assert!(closed.is_some_and(|f| f < 60 * 20), "{seed}: {busy} {each} {then} {closed:?}");
        }
    }
}
