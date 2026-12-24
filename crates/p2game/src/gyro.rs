//! Aiming by turning the phone (GYRO in MENU's tray), and the most frames a second (FPS held).
//!
//! `ios/src/gyro.m` hands over the motion sensor's samples; [`Filter`] makes them how far the view
//! turns, as in the Half-Life, DOOM 3 and Jedi Knight iOS ports. That joins the game's look axes as
//! `PlayerController.UpdateRotation` starts: `PlayerInput` has scaled and smoothed the mouse by then,
//! so the view turns exactly as far as asked, and it is still the script that limits the pitch, turns
//! the pawn and its weapon, and leaves the view alone where the player can't look.

use std::cell::RefCell;

use bevy::prelude::*;
use uscript::vm::{ObjId, Value, Vm};

use crate::perflog::report;
use crate::touchctl::TouchCtl;
use crate::window::Sim;

/// A longer gap between two samples (s) is a stall: the turn in it is not known.
const MAX_GAP: f64 = 0.05;
/// After a longer frame (s) the turn since the last one would come all at once.
const MAX_FRAME: f64 = 0.5;
/// The phone is still on its way round this long (s) after the screen turned to the other side.
const TURN_HOLD: f64 = 0.35;
/// Makes up for a phone held rolled a little to one side.
const YAW_RELAX: f64 = 1.41;
/// Slower than this (degrees a second) is smoothed, over so many samples.
const SMOOTH: f64 = 4.0;
const SMOOTH_N: usize = 12;
/// Slower than this fades to nothing, so a phone held still doesn't creep.
const SOFT: f64 = 1.5;
/// Unreal's angles.
const UNITS: f64 = 65536.0 / 360.0;
/// What `UpdateRotation` multiplies `aTurn` and `aLookUp` by, with the frame's time.
const AXIS: f32 = 32.0;

/// Rotation rate x, y, z (rad/s), gravity x, y, z, and the time (s), in the phone's own axes (x right,
/// y up, z out of the screen, held upright).
type Sample = [f64; 7];
const MAX_SAMPLES: usize = 64;

/// Turns samples into degrees of the view.
#[derive(Default)]
struct Filter {
    last: Option<f64>,
    recent: [[f64; 2]; SMOOTH_N],
    next: usize,
}

impl Filter {
    /// How far one sample turns the view left and up (degrees). `side` is 1 or -1 for the two
    /// landscape ways the screen can be turned, or 0.
    fn sample(&mut self, side: i32, &[wx, wy, wz, gx, gy, gz, t]: &Sample) -> [f64; 2] {
        let dt = self.last.map_or(0.0, |l| t - l);
        self.last = Some(t);
        if dt <= 0.0 || dt > MAX_GAP {
            self.recent = Default::default();
            return [0.0; 2];
        }
        let g = (gx * gx + gy * gy + gz * gz).sqrt();
        if side == 0 || g <= 0.1 {
            return [0.0; 2];
        }
        let s = side as f64;
        // The screen's axes as the player sees it (right, up, toward them): how fast the phone turns
        // about each, and how far each points up.
        let (rx, ry, rz) = (s * wy, -s * wx, wz);
        let (ux, uy, uz) = (-s * gy / g, s * gx / g, -gz / g);
        // Not while it is upside down for the way the screen is turned.
        let tilt = ux.hypot(uy);
        if tilt >= 0.5 && uy <= -0.5 * tilt {
            return [0.0; 2];
        }
        let mut yaw = ry;
        if uz >= 0.0 && (tilt < 0.5 || uy > 0.5 * tilt) {
            // Turning is about the way up, however far back the phone is tipped.
            let about_up = uy * ry + uz * rz;
            yaw = (about_up.abs() * YAW_RELAX).min(ry.hypot(rz)).copysign(about_up);
        }
        let mut v = [yaw.to_degrees(), rx.to_degrees()];
        let direct = ((v[0].hypot(v[1]) - SMOOTH * 0.5) / (SMOOTH * 0.5)).clamp(0.0, 1.0);
        self.recent[self.next] = v.map(|x| x * (1.0 - direct));
        self.next = (self.next + 1) % SMOOTH_N;
        for (i, x) in v.iter_mut().enumerate() {
            *x = *x * direct + self.recent.iter().map(|r| r[i]).sum::<f64>() / SMOOTH_N as f64;
        }
        let k = (v[0].hypot(v[1]) / SOFT).min(1.0) * dt;
        v.map(|x| x * k)
    }
}

/// Which frames' turns count.
#[derive(Default)]
struct Gate {
    /// It aimed in the last frame, and when that was.
    last: Option<f64>,
    side: i32,
    turned: Option<f64>,
}

impl Gate {
    /// Whether what the phone turned since the last frame is for the view: it has to aim in both.
    fn open(&mut self, aims: bool, side: i32, now: f64) -> bool {
        if side != 0 {
            if self.side != 0 && side != self.side {
                self.turned = Some(now);
            }
            self.side = side;
        }
        let ok = aims && side != 0 && self.turned.is_none_or(|t| now - t >= TURN_HOLD);
        let last = std::mem::replace(&mut self.last, ok.then_some(now));
        ok && last.is_some_and(|l| now - l <= MAX_FRAME)
    }
}

/// The turn on its way to the script.
#[derive(Default)]
struct Turn {
    /// Yaw to the right and pitch up, in Unreal's angles.
    left: [f64; 2],
    /// The script took what there was.
    taken: bool,
    /// Seconds it asked for nothing.
    missed: f32,
    told_missed: bool,
    /// The yaw before `UpdateRotation`, and how far that should turn it.
    check: Option<(i32, f32)>,
    /// A turn that came out right was logged, and one that didn't.
    told: [bool; 2],
}

impl Turn {
    /// A new frame's turn. What the script did not want of the last one is not made up for, but for
    /// the part of a unit left over.
    fn add(&mut self, turn: [f64; 2]) {
        if !std::mem::take(&mut self.taken) {
            self.left = [0.0; 2];
        }
        for (l, t) in self.left.iter_mut().zip(turn) {
            *l += t;
        }
    }

    /// The whole units there are: rotators have no fractions, and slow turns are mostly that.
    fn take(&mut self) -> [i32; 2] {
        self.taken = true;
        let whole = self.left.map(f64::trunc);
        self.left = [self.left[0] - whole[0], self.left[1] - whole[1]];
        whole.map(|w| w as i32)
    }
}

/// What to add to a look axis to turn by whole units. The script cuts off fractions, so it is a
/// little more than that.
fn axis(units: i32, dt: f32) -> f32 {
    if units == 0 { 0.0 } else { (units as f32 + 0.25 * units.signum() as f32) / (AXIS * dt) }
}

#[derive(Default)]
struct Aim {
    filter: Filter,
    gate: Gate,
    turn: Turn,
    since: Option<std::time::Instant>,
    /// There is no sensor, and the player knows.
    told: bool,
}

thread_local! {
    static AIM: RefCell<Aim> = RefCell::default();
}

#[cfg(target_os = "ios")]
unsafe extern "C" {
    fn p2_ios_gyro_read(run: i32, samples: *mut f64, max: i32, side: *mut i32) -> i32;
    fn p2_ios_display_wait(fps: i32) -> i32;
    fn p2_ios_display_rate(low_power: *mut i32) -> i32;
}

/// Runs or stops the sensor. How many samples it had, or None without one, and the screen's side.
fn read(_run: bool, _samples: &mut [Sample; MAX_SAMPLES]) -> (Option<usize>, i32) {
    #[cfg(target_os = "ios")]
    {
        let mut side = 0;
        let n = unsafe { p2_ios_gyro_read(_run as i32, _samples.as_mut_ptr().cast(), MAX_SAMPLES as i32, &mut side) };
        (usize::try_from(n).ok().map(|n| n.min(MAX_SAMPLES)), side)
    }
    #[cfg(not(target_os = "ios"))]
    (Some(0), 0)
}

pub(crate) fn install(app: &mut App, sim: &mut Sim) {
    p2game::host::register_level_hook(level_hook);
    level_hook(&sim.game.host, &mut sim.game.world.vm);
    if cfg!(target_os = "ios") {
        // Between handing one frame over to be drawn and reading the touches for the next: a wait
        // before that would hold the drawing back, and one after it leaves the touches a frame old.
        let render = app.get_sub_app_mut(bevy::render::pipelined_rendering::RenderExtractApp);
        let Some((render, mut hand_over)) = render.and_then(|r| r.take_extract().map(|f| (r, f))) else {
            return report("video: frames are not paced by the screen");
        };
        render.set_extract(move |main, render| {
            hand_over(main, render);
            pace(main);
        });
    }
}

fn level_hook(_: &p2game::host::GameHost, vm: &mut Vm) {
    vm.watch_calls("UpdateRotation", update_rotation);
}

/// Once a frame, after its touches and before the player's tick, and while a level loads.
pub(crate) fn frame(touch: &mut TouchCtl, sim: &mut Sim, dt: f32) {
    AIM.with(|a| {
        let a = &mut *a.borrow_mut();
        let (runs, aims, speed) = touch.gyro();
        let mut samples = [[0.0; 7]; MAX_SAMPLES];
        let (n, side) = read(runs, &mut samples);
        if n.is_none() && !std::mem::replace(&mut a.told, true) {
            touch.say("The motion sensor can't be used");
            report("gyro: no motion sensor, or iOS refused it");
        }
        let mut turn = [0.0; 2];
        for s in &samples[..n.unwrap_or(0)] {
            let [left, up] = a.filter.sample(side, s);
            turn = [turn[0] - left, turn[1] + up];
        }
        let now = a.since.get_or_insert_with(std::time::Instant::now).elapsed().as_secs_f64();
        let open = a.gate.open(aims, side, now);
        if a.turn.taken || !open {
            a.turn.missed = 0.0;
        } else {
            a.turn.missed += dt;
            if a.turn.missed > 10.0 && !std::mem::replace(&mut a.turn.told_missed, true) {
                missing(sim);
            }
        }
        a.turn.add(if open { turn.map(|t| t * speed as f64 * UNITS) } else { [0.0; 2] });
        if !open {
            a.turn.left = [0.0; 2];
        }
    });
}

/// It has aimed for a while, but the script never asked how far to turn.
fn missing(sim: &mut Sim) {
    let Some(pc) = sim.game.player_controller else { return };
    let vm = &mut sim.game.world.vm;
    let class = vm.objects[pc].class;
    let found = vm.find_function(class, "UpdateRotation").is_some();
    report(&format!("gyro: UpdateRotation was not called for 10 s ({} in state {}, found: {found}); please send this log", vm.classes[class].name, vm.state_name(pc)));
}

/// `PlayerController.UpdateRotation(DeltaTime, maxPitch)`: adds `32 * DeltaTime` times `aTurn` and
/// `aLookUp` to the view.
fn update_rotation(vm: &mut Vm, me: Option<ObjId>, args: &mut [Value], after: bool) {
    let Some(me) = me.filter(|&o| vm.class_is_a(vm.objects[o].class, "PlayerController")) else { return };
    AIM.with(|a| {
        // (busy only if script ran inside `frame`, which it doesn't)
        let Ok(mut a) = a.try_borrow_mut() else { return };
        let turn = &mut a.turn;
        let yaw = |vm: &Vm| vm.get_prop(me, "Rotation").map_or(0, |v| v.as_rot()[1]);
        if after {
            if let Some((before, asked)) = turn.check.take() {
                let got = yaw(vm).wrapping_sub(before) as i16;
                let wrong = (got as f32 - asked).abs() > 0.1 * asked.abs() + 2.0;
                if !std::mem::replace(&mut turn.told[wrong as usize], true) {
                    report(&format!("gyro: turned {got} of {asked:.0} in state {}", vm.state_name(me)));
                }
            }
            return;
        }
        // Called by an override of it: the turn is in the axes already.
        if turn.taken {
            return;
        }
        let dt = args.first().map_or(0.0, |v| v.as_float());
        if dt <= 0.0 || !dt.is_finite() {
            return;
        }
        let [right, up] = turn.take();
        let axes = [("aTurn", right), ("aLookUp", up)].map(|(name, units)| {
            let now = vm.get_prop(me, name).map_or(0.0, |v| v.as_float()) + axis(units, dt);
            if units != 0 {
                vm.set_prop(me, name, Value::Float(now));
            }
            now
        });
        let asked = AXIS * dt * axes[0];
        turn.check = (right != 0 && (30.0..8000.0).contains(&asked.abs())).then(|| (yaw(vm), asked));
    });
}

// --- Frames a second --------------------------------------------------------------------------

/// The most frames a second the player chose, and whether the screen's refreshes start the frames.
static CHOSEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(60);
static PACED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Starts each frame on a refresh of the screen, which is asked for the chosen rate. A sleep of a
/// 60th of a second beside the screen's own 60 would drift across the refresh, and drop or double a
/// frame whenever they meet.
fn pace(main: &mut World) {
    use std::sync::atomic::Ordering::Relaxed;
    let fps = main.resource::<TouchCtl>().max_fps();
    CHOSEN.store(fps, Relaxed);
    #[cfg(target_os = "ios")]
    unsafe {
        PACED.store(p2_ios_display_wait(fps as i32) != 0, Relaxed);
        let mut low_power = 0;
        let rate = p2_ios_display_rate(&mut low_power);
        if rate != 0 {
            report(&format!("video: asked the screen for {fps} Hz, it runs at {rate}{}", if low_power != 0 { " (Low Power Mode)" } else { "" }));
        }
    }
    // The next frame's time is this refresh's, so the game's steps are the screen's. Bevy would take
    // when the last frame was done drawing, which comes sooner or later with how much was in it.
    main.insert_resource(bevy::time::TimeUpdateStrategy::ManualInstant(std::time::Instant::now()));
}

/// The limit `settings::frame_limit` sleeps for, given `FPSLimit`: 0 is none.
pub(crate) fn sleep_limit(own: u32) -> u32 {
    use std::sync::atomic::Ordering::Relaxed;
    if cfg!(target_os = "ios") { limit(own, CHOSEN.load(Relaxed), PACED.load(Relaxed)) } else { own }
}

fn limit(own: u32, chosen: u32, paced: bool) -> u32 {
    match own {
        // Slower than the screen: only a sleep does that.
        1.. if own < chosen => own,
        _ if paced => 0,
        _ => chosen,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Turns the phone for a second at `rate` (degrees a second about its own axes), held with
    /// gravity along `g`, and says how far the view turned left and up.
    fn turn(side: i32, rate: [f64; 3], g: [f64; 3]) -> [f64; 2] {
        let mut f = Filter::default();
        let r = rate.map(f64::to_radians);
        (0..=100).fold([0.0; 2], |a, i| {
            let v = f.sample(side, &[r[0], r[1], r[2], g[0], g[1], g[2], 5.0 + i as f64 * 0.01]);
            [a[0] + v[0], a[1] + v[1]]
        })
    }

    fn near(a: [f64; 2], b: [f64; 2]) {
        assert!((a[0] - b[0]).abs() < 0.01 && (a[1] - b[1]).abs() < 0.01, "{a:?} is not {b:?}");
    }

    #[test]
    fn the_view_turns_as_far_as_the_phone_both_ways_round() {
        for side in [1, -1] {
            let s = side as f64;
            // Upright: the screen's up is the phone's -x or x, so gravity is along x.
            let upright = [s, 0.0, 0.0];
            near(turn(side, [-30.0 * s, 0.0, 0.0], upright), [30.0, 0.0]);
            near(turn(side, [0.0, 30.0 * s, 0.0], upright), [0.0, 30.0]);
            // Flat on its back: turning is about the axis out of the screen.
            near(turn(side, [0.0, 0.0, 30.0], [0.0, 0.0, -1.0]), [30.0, 0.0]);
            // Tipped back halfway: still about the way up.
            let h = std::f64::consts::FRAC_1_SQRT_2;
            near(turn(side, [-30.0 * s * h, 0.0, 30.0 * h], [s * h, 0.0, -h]), [30.0, 0.0]);
        }
    }

    #[test]
    fn upside_down_or_not_landscape_turns_nothing() {
        near(turn(1, [-30.0, 0.0, 0.0], [-1.0, 0.0, 0.0]), [0.0; 2]);
        near(turn(0, [-30.0, 0.0, 0.0], [1.0, 0.0, 0.0]), [0.0; 2]);
    }

    #[test]
    fn slow_drift_fades_and_stalls_are_left_out() {
        let creep = turn(1, [-0.15, 0.0, 0.0], [1.0, 0.0, 0.0])[0];
        assert!(creep > 0.0 && creep < 0.03, "{creep}");
        let slow = turn(1, [-3.0, 0.0, 0.0], [1.0, 0.0, 0.0])[0];
        assert!(slow > 2.7 && slow <= 3.0, "{slow}");
        let mut f = Filter::default();
        let at = |t: f64| [-1.0, 0.0, 0.0, 1.0, 0.0, 0.0, t];
        assert_eq!(f.sample(1, &at(1.0)), [0.0; 2]);
        assert!(f.sample(1, &at(1.01))[0] > 0.0);
        assert_eq!(f.sample(1, &at(1.2)), [0.0; 2]);
        assert_eq!(f.sample(1, &at(1.1)), [0.0; 2], "back in time");
    }

    #[test]
    fn nothing_jumps_when_it_starts_again() {
        let mut g = Gate::default();
        assert!(!g.open(true, 1, 1.0), "the turn so far was before it aimed");
        assert!(g.open(true, 1, 1.02));
        assert!(!g.open(false, 1, 1.04));
        assert!(!g.open(true, 1, 1.06));
        assert!(g.open(true, 1, 1.08));
        assert!(!g.open(true, 1, 2.0), "a stall");
        assert!(g.open(true, 1, 2.02));
        assert!(!g.open(true, -1, 2.04), "the screen turned round");
        assert!(!g.open(true, -1, 2.3));
        assert!(!g.open(true, -1, 2.4));
        assert!(g.open(true, -1, 2.42));
        assert!(!g.open(true, 0, 2.44));
    }

    #[test]
    fn slow_turns_add_up_and_unwanted_ones_are_dropped() {
        let mut t = Turn::default();
        let mut sum = 0;
        for _ in 0..100 {
            t.add([0.4, -0.4]);
            let [r, u] = t.take();
            assert_eq!(r, -u);
            sum += r;
        }
        assert!((39..=40).contains(&sum), "{sum}");
        t.add([500.0, 0.0]);
        t.add([3.0, 0.0]);
        assert_eq!(t.take(), [3, 0]);
    }

    #[test]
    fn the_script_makes_the_axes_whole_units_again() {
        for dt in [1.0 / 120.0, 1.0 / 60.0, 0.0333, 0.2] {
            for units in [-4000, -7, -1, 0, 1, 5, 182, 9000] {
                assert_eq!((AXIS * dt * axis(units, dt)) as i32, units, "{units} in {dt}");
            }
        }
    }

    #[test]
    fn the_screen_paces_unless_it_is_to_be_slower() {
        assert_eq!((limit(0, 60, true), limit(60, 60, true), limit(30, 60, true)), (0, 0, 30));
        assert_eq!((limit(0, 60, false), limit(0, 120, false), limit(90, 120, true)), (60, 120, 90));
    }
}
