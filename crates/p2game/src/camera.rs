//! CAMERA: photos, selfies, bursts and a frozen world to fly round in, as in the DOOM 3 port. A tap
//! is a photo of the game as it is drawn, without the HUD and the controls; held, the Dude filmed from
//! in front; slid sideways a burst for as long as it is held; slid down Action Freeze: the world holds
//! still, and the stick, drags, JUMP and CROUCH fly the camera. `touchctl` follows the fingers and
//! `ios/src/photos.m` puts the pictures in Photos. Nothing here is set in the game's script: only the
//! drawing changes, so the player's own view is back as it was the moment this lets go of it.

use std::cell::Cell;
use std::sync::atomic::{AtomicU32, Ordering};

use bevy::camera::visibility::VisibilitySystems;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use p2canvas::HudCanvas;
use p2input::Key;
use uscript::vm::{ObjId, Vm};

use crate::touchctl::{OverlayPart, TouchCtl, TouchFrame, buzz};
use crate::window::{FlyCam, Sim};

/// Sliding down this far (points) starts or ends Action Freeze.
const FREEZE_SLIDE: f32 = 40.0;
/// A burst: seconds from one photo to the next, and how many at most.
const BURST_GAP: f32 = 0.25;
const BURST_MAX: u32 = 20;
/// The view is turned round this long before the selfie, so what it shows is loaded.
const SELFIE_SECS: f32 = 0.15;
const SELFIE_FRAMES: u32 = 4;
/// The selfie's camera, in the Dude's collision heights (72: half of him): how far in front, how far
/// above his eyes, and how far below them it looks.
const SELFIE_RANGE: f32 = 1.5;
const SELFIE_UP: f32 = 0.05;
const SELFIE_AIM: f32 = 0.2;
const SELFIE_FOV: f32 = 50.0;
/// The free camera's speed (m/s) with the stick right out: about the Dude's run.
const FLY_SPEED: f32 = 9.0;
/// The Dude is drawn once the free camera is this far (m) from where it started, his eyes.
const OUT_OF_HEAD: f32 = 0.8;
/// Degrees turned for a drag of a point.
const LOOK_DEG: f32 = 0.49;
/// The white flash: how strong, how strong in a burst (it comes four times a second), and seconds.
const FLASH: f32 = 0.8;
const BURST_FLASH: f32 = 0.25;
const FLASH_SECS: f32 = 0.35;
/// Pictures being compressed, and pictures on their way to Photos in all: no more are taken then.
const MAX_ENCODING: u32 = 2;
const MAX_WAITING: u32 = 4;
/// A photo or selfie there is no room for that long (s) is dropped.
const WAIT_SECS: f32 = 1.5;
/// A picture the renderer hasn't given back by then (s) isn't coming.
const SHOT_SECS: f32 = 3.0;

thread_local! {
    /// The camera is outside the Dude's head: his body is drawn, and no script moves the view.
    static OUTSIDE: Cell<bool> = const { Cell::new(false) };
}

/// Pictures being compressed now.
static ENCODING: AtomicU32 = AtomicU32::new(0);

pub(crate) fn outside() -> bool {
    OUTSIDE.with(|o| o.get())
}

/// What a slide on CAMERA did.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Slid {
    None,
    Burst,
    /// Action Freeze went on or off: every finger lets go.
    Freeze,
}

struct Burst {
    taken: u32,
    next: f32,
}

#[derive(Default)]
struct Selfie {
    age: f32,
    frames: u32,
    /// Which way the camera is from the Dude (radians).
    side: Option<f32>,
    taken: bool,
}

/// The free camera (Bevy's space); yaw turns right, pitch up, in radians.
#[derive(Clone, Copy, PartialEq, Debug)]
struct View {
    at: Vec3,
    yaw: f32,
    pitch: f32,
}

impl View {
    fn of(tf: &Transform) -> Self {
        let f = tf.forward();
        View { at: tf.translation, yaw: f.z.atan2(f.x), pitch: f.y.clamp(-1.0, 1.0).asin() }
    }

    fn forward(&self) -> Vec3 {
        let (sp, cp) = self.pitch.sin_cos();
        let (sy, cy) = self.yaw.sin_cos();
        Vec3::new(cp * cy, sp, cp * sy)
    }

    /// `turn` in degrees (right, up), `go` in metres (right, forward) and `up`.
    fn fly(&mut self, turn: Vec2, go: Vec2, up: f32) {
        self.yaw += turn.x.to_radians();
        self.pitch = (self.pitch + turn.y.to_radians()).clamp(-1.55, 1.55);
        let right = Vec3::new(-self.yaw.sin(), 0.0, self.yaw.cos());
        self.at += self.forward() * go.y + right * go.x + Vec3::Y * up;
    }
}

/// Action Freeze: where it started and the view now, once the frame's own view is known.
#[derive(Default)]
struct Freeze {
    told: bool,
    view: Option<(Vec3, View)>,
}

#[derive(Default)]
pub(crate) struct Camera {
    /// A photo asked for, and how long ago.
    ask: Option<f32>,
    burst: Option<Burst>,
    selfie: Option<Selfie>,
    freeze: Option<Freeze>,
    /// This frame is a picture: only the game is drawn.
    clean: bool,
    /// What was hidden for it.
    covered: Vec<(Entity, Visibility)>,
    /// The picture the renderer is working on, and for how long.
    shot: Option<(Entity, f32)>,
    /// Pictures taken that Photos hasn't answered for.
    waiting: u32,
    saved: u32,
    failed: Option<&'static str>,
    /// The flash's strength, and that of the next one.
    flash: f32,
    next_flash: f32,
}

impl Camera {
    pub(crate) fn frozen(&self) -> bool {
        self.freeze.is_some()
    }

    pub(crate) fn tapped(&mut self) {
        self.ask = Some(0.0);
    }

    /// Held still: the selfie; with the world frozen, a photo of what the free camera sees.
    pub(crate) fn held(&mut self) {
        if self.frozen() {
            self.ask = Some(0.0);
        } else if self.selfie.is_none() {
            self.selfie = Some(Selfie::default());
        }
    }

    /// The finger on CAMERA is `d` from where it went down.
    pub(crate) fn slid(&mut self, d: Vec2) -> Slid {
        if d.y >= FREEZE_SLIDE && d.y > d.x.abs() {
            if self.frozen() {
                self.stop();
            } else {
                self.stop();
                self.freeze = Some(Freeze::default());
            }
            Slid::Freeze
        } else if !self.frozen() && d.length() >= p2touch::WHEEL_OPEN_SLIDE && d.x.abs() > d.y.abs() {
            // The first one at once, however short the slide.
            self.ask = Some(0.0);
            self.burst = Some(Burst { taken: 1, next: BURST_GAP });
            Slid::Burst
        } else {
            Slid::None
        }
    }

    /// Back to the player's view, nothing more taken: menus, scenes, travel, death, leaving the app.
    pub(crate) fn stop(&mut self) {
        self.ask = None;
        self.burst = None;
        self.selfie = None;
        self.freeze = None;
        OUTSIDE.with(|o| o.set(false));
    }

    /// Whether to take a picture this frame. `held`: a finger is on CAMERA; `free`: there is room for
    /// one. Without room a photo waits a little, and a burst leaves one out.
    fn due(&mut self, dt: f32, held: bool, free: bool) -> bool {
        self.burst.take_if(|_| !held);
        if let Some(b) = self.burst.as_mut() {
            b.next -= dt;
            if b.next <= 0.0 {
                b.next = (b.next + BURST_GAP).max(0.0);
                if free && b.taken < BURST_MAX {
                    b.taken += 1;
                    self.ask = Some(0.0);
                }
            }
        }
        if let Some(s) = self.selfie.as_mut() {
            s.age += dt;
            s.frames += 1;
            s.taken = free && s.age >= SELFIE_SECS && s.frames >= SELFIE_FRAMES;
            let (taken, late) = (s.taken, s.age > WAIT_SECS);
            if late && !taken {
                self.stop();
            }
            return taken;
        }
        if let Some(ago) = self.ask.as_mut() {
            *ago += dt;
        }
        self.ask.take_if(|ago| free || *ago > WAIT_SECS).is_some() && free
    }

    /// One picture is through, or lost.
    fn answered(&mut self, failed: Option<&'static str>) {
        self.waiting = self.waiting.saturating_sub(1);
        match failed {
            Some(_) => self.failed = failed,
            None => self.saved += 1,
        }
    }

    /// What became of the pictures, once all of them are through.
    fn news(&mut self) -> Option<String> {
        if self.waiting > 0 || self.burst.is_some() {
            return None;
        }
        let saved = std::mem::take(&mut self.saved);
        match (self.failed.take(), saved) {
            (Some(why), _) => Some(why.into()),
            (None, 0) => None,
            (None, 1) => Some("Saved to Photos".into()),
            (None, n) => Some(format!("{n} photos saved to Photos")),
        }
    }
}

/// The names of the buttons that do something else while the world is frozen (or not any more).
pub(crate) fn button_name(a: p2touch::Action, frozen: bool) -> Option<&'static str> {
    use p2touch::Action;
    match a {
        Action::Pause if frozen => Some("X"),
        Action::Jump if frozen => Some("UP"),
        Action::Crouch if frozen => Some("DOWN"),
        Action::Pause | Action::Jump | Action::Crouch => Some(a.label()),
        _ => None,
    }
}

/// The buttons there are while the world is frozen; MENU's place is the way back.
pub(crate) fn works_frozen(a: p2touch::Action) -> bool {
    use p2touch::Action;
    matches!(a, Action::Camera | Action::Jump | Action::Crouch | Action::Pause)
}

// --- Photos ------------------------------------------------------------------------------------

const REFUSED: &str = "Allow Photos in Settings to save";
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
const NO_ROOM: &str = "Not enough memory for a photo";
const NO_PHOTO: &str = "The photo could not be saved";

#[cfg(target_os = "ios")]
unsafe extern "C" {
    /// Whether a picture of so many bytes can be taken: 0 yes, 1 Photos refused, 2 no memory.
    fn p2_ios_photo_ready(bytes: u64) -> i32;
    /// Compresses a picture of 4 bytes a pixel before it returns (never on the main thread), then
    /// saves it on its own time.
    fn p2_ios_photo_save(pixels: *const u8, width: u32, height: u32, bgra: i32);
    /// What became of one: 0 nothing new, 1 saved, 2 refused, 3 failed.
    fn p2_ios_photo_result() -> i32;
}

fn ready(_bytes: u64) -> Result<(), &'static str> {
    #[cfg(target_os = "ios")]
    match unsafe { p2_ios_photo_ready(_bytes) } {
        1 => return Err(REFUSED),
        2 => return Err(NO_ROOM),
        _ => {}
    }
    Ok(())
}

fn save(_pixels: &[u8], _width: u32, _height: u32, _bgra: bool) {
    #[cfg(target_os = "ios")]
    unsafe {
        p2_ios_photo_save(_pixels.as_ptr(), _width, _height, _bgra as i32);
    }
}

fn result() -> i32 {
    #[cfg(target_os = "ios")]
    {
        unsafe { p2_ios_photo_result() }
    }
    #[cfg(not(target_os = "ios"))]
    {
        3
    }
}

/// The renderer gave the picture back: off to be compressed, on a thread of its own.
fn caught(mut ev: On<ScreenshotCaptured>, mut ctl: ResMut<TouchCtl>) {
    let cam = &mut ctl.camera;
    let id = ev.entity;
    if cam.shot.take_if(|s| s.0 == id).is_none() {
        return; // given up on
    }
    // (taken out, not copied: it is megabytes)
    let image = &mut ev.event_mut().image;
    let (w, h, format) = (image.width(), image.height(), image.texture_descriptor.format);
    let bgra = matches!(format, TextureFormat::Bgra8Unorm | TextureFormat::Bgra8UnormSrgb);
    let known = bgra || matches!(format, TextureFormat::Rgba8Unorm | TextureFormat::Rgba8UnormSrgb);
    let Some(pixels) = image.data.take().filter(|p| known && w > 0 && p.len() == w as usize * h as usize * 4) else {
        crate::perflog::report(&format!("camera: no picture from {w}x{h} {format:?}, please send this line"));
        cam.answered(Some(NO_PHOTO));
        return;
    };
    ENCODING.fetch_add(1, Ordering::Relaxed);
    let work = move || {
        save(&pixels, w, h, bgra);
        ENCODING.fetch_sub(1, Ordering::Relaxed);
    };
    if let Err(e) = std::thread::Builder::new().name("photo".into()).spawn(work) {
        ENCODING.fetch_sub(1, Ordering::Relaxed);
        crate::perflog::report(&format!("camera: {e}"));
        cam.answered(Some(NO_PHOTO));
    }
}

// --- In the frame ------------------------------------------------------------------------------

fn live(vm: &Vm, o: ObjId) -> bool {
    vm.objects.get(o).is_some_and(|x| !x.deleted)
}

/// The player's pawn while he is alive.
fn dude(sim: &Sim) -> Option<ObjId> {
    let vm = &sim.game.world.vm;
    let pc = sim.game.player_controller.filter(|&pc| live(vm, pc))?;
    let pawn = vm.get_prop(pc, "Pawn").and_then(|v| v.as_obj()).filter(|&p| live(vm, p))?;
    vm.get_prop(pawn, "Health").is_none_or(|h| h.as_float() > 0.0).then_some(pawn)
}

/// Right after the touches: the free camera takes the drags, the stick, JUMP and CROUCH.
pub(crate) fn steer(ctl: &mut TouchCtl, sim: &Sim, touched: &mut TouchFrame, dt: f32, scale: f32) {
    // The last frame was the selfie.
    if ctl.camera.selfie.take_if(|s| s.taken).is_some() {
        OUTSIDE.with(|o| o.set(false));
    }
    if ctl.camera.selfie.is_none() && ctl.camera.freeze.is_none() {
        return;
    }
    if dude(sim).is_none() {
        ctl.camera.stop();
        ctl.say("Not now");
        return;
    }
    let (_, stick, up) = ctl.flying();
    let mut out = ctl.camera.selfie.is_some();
    let mut start = false;
    if let Some(f) = ctl.camera.freeze.as_mut() {
        start = !std::mem::replace(&mut f.told, true);
        let mut turn = Vec2::ZERO;
        touched.events.retain(|e| {
            match e.key {
                Key::MOUSE_X => turn.x += e.delta,
                Key::MOUSE_Y => turn.y += e.delta,
                _ => return true,
            }
            false
        });
        if let Some((from, view)) = f.view.as_mut() {
            let far = FLY_SPEED * dt.min(0.1);
            view.fly(turn / crate::touchctl::look_scale(scale) * LOOK_DEG, stick * far, up * far);
            out |= view.at.distance(*from) > OUT_OF_HEAD;
        }
    }
    if start {
        ctl.say("Action Freeze: CAMERA takes photos, X goes back");
    }
    OUTSIDE.with(|o| o.set(out));
}

/// Once the frame's HUD is known: takes it away where it isn't wanted, and the picture if one is due.
pub(crate) fn shoot(ctl: &mut TouchCtl, hud: &mut HudCanvas, commands: &mut Commands, (w, h): (i32, i32), dt: f32) {
    let held = ctl.flying().0;
    let cam = &mut ctl.camera;
    if let Some(s) = cam.shot.as_mut() {
        s.1 += dt;
        if s.1 > SHOT_SECS {
            crate::perflog::report("camera: the renderer gave no picture back, please send this line");
            cam.shot = None;
            cam.answered(Some(NO_PHOTO));
        }
    }
    // (the one being drawn isn't in Photos' hands yet)
    while cam.waiting > cam.shot.is_some() as u32 + ENCODING.load(Ordering::Relaxed) {
        match result() {
            0 => break,
            1 => cam.answered(None),
            2 => cam.answered(Some(REFUSED)),
            _ => cam.answered(Some(NO_PHOTO)),
        }
    }
    let free = cam.shot.is_none() && cam.waiting < MAX_WAITING && ENCODING.load(Ordering::Relaxed) < MAX_ENCODING;
    let bursting = cam.burst.is_some();
    let mut refused = None;
    if cam.due(dt, held, free) {
        match ready(w as u64 * h as u64 * 4) {
            Ok(()) => {
                let id = commands.spawn(Screenshot::primary_window()).observe(caught).id();
                cam.shot = Some((id, 0.0));
                cam.waiting += 1;
                cam.clean = true;
                cam.next_flash = if bursting { BURST_FLASH } else { FLASH };
                buzz(!bursting as i32);
            }
            Err(why) => {
                refused = Some(why);
                cam.burst = None;
            }
        }
    }
    if cam.selfie.is_some() || cam.frozen() {
        // Another camera's view: nothing of the player's own is on it.
        hud.0.items.clear();
    } else if cam.clean || cam.burst.is_some() {
        // What covers the whole view (fades, a scope) is part of it.
        hud.0.items.retain(|i| i.x <= 1.0 && i.y <= 1.0 && i.x + i.w >= w as f32 - 1.0 && i.y + i.h >= h as f32 - 1.0);
    }
    // (a menu would hide it)
    let news = if ctl.menu { None } else { ctl.camera.news() };
    if let Some(text) = refused.map(String::from).or(news) {
        ctl.say(text);
    }
}

/// The view of the selfie or the free camera, over the player's own.
fn place(sim: NonSend<Sim>, mut ctl: ResMut<TouchCtl>, mut cams: Query<(&mut Transform, &mut Projection), With<FlyCam>>) {
    if ctl.camera.selfie.is_none() && ctl.camera.freeze.is_none() {
        return;
    }
    let Ok((mut tf, mut lens)) = cams.single_mut() else { return };
    if let Some(f) = ctl.camera.freeze.as_mut() {
        let (_, view) = *f.view.get_or_insert_with(|| (tf.translation, View::of(&tf)));
        *tf = Transform::from_translation(view.at).looking_to(view.forward(), Vec3::Y);
        return;
    }
    let (Some(pawn), Some(selfie)) = (dude(&sim), ctl.camera.selfie.as_mut()) else { return };
    let vm = &sim.game.world.vm;
    let float = |n: &str| vm.get_prop(pawn, n).map(|v| v.as_float());
    let tall = float("CollisionHeight").unwrap_or(72.0).clamp(50.0, 90.0);
    let eye = Vec3::from(vm.actor_loc(pawn)) + Vec3::Z * float("EyeHeight").or_else(|| float("BaseEyeHeight")).unwrap_or(0.0);
    let facing = vm.actor_rot(pawn)[1] as f32 * std::f32::consts::TAU / 65536.0;
    let range = tall * SELFIE_RANGE;
    let way = |a: f32| Vec3::new(a.cos(), a.sin(), 0.0);
    let from = eye + Vec3::Z * tall * SELFIE_UP;
    // How far the camera can go that way before the wall, a bit off it.
    let room = |a: f32| {
        const GAP: f32 = 12.0;
        let hit = p2game::physics::level_collision().and_then(|w| w.line(from, from + way(a) * (range + GAP)));
        hit.map_or(range, |h| if h.start_solid { 0.0 } else { h.t * (range + GAP) - GAP }).max(0.0)
    };
    // With a wall in front of him, more from the side.
    let side = *selfie.side.get_or_insert_with(|| {
        let turns = [0.0f32, 30.0, -30.0, 60.0, -60.0].map(|d| (d.to_radians(), room(facing + d.to_radians())));
        let clear = turns.iter().find(|t| t.1 >= range * 0.95);
        clear.or_else(|| turns.iter().max_by(|a, b| a.1.total_cmp(&b.1))).map_or(0.0, |t| t.0)
    });
    let at = from + way(facing + side) * room(facing + side).max(30.0);
    let aim = eye - Vec3::Z * tall * SELFIE_AIM;
    let (at, aim) = (p2view::scene::to_bevy(at.to_array()), p2view::scene::to_bevy(aim.to_array()));
    *tf = Transform::from_translation(at).looking_at(aim, Vec3::Y);
    // (the player's may be a scope's; it is set again every frame)
    if let Projection::Perspective(p) = &mut *lens {
        p.fov = SELFIE_FOV.to_radians();
    }
}

type Roots = (With<Node>, Without<ChildOf>, Without<crate::cinema_view::FadeOverlay>);

/// The last thing before drawing: a picture has no controls, messages or panels on it, whoever they
/// belong to, only the game's fade; and the weapon in the player's hands is only in his own view.
fn cover(mut ctl: ResMut<TouchCtl>, mut roots: Query<(Entity, &mut Visibility), Roots>, mut hands: Query<&mut bevy::prelude::Camera, With<crate::weapons::FpCamera>>) {
    if ctl.camera.selfie.is_some() || ctl.camera.frozen() {
        for mut c in &mut hands {
            c.is_active = false;
        }
    }
    if !ctl.camera.clean {
        return;
    }
    for (e, mut v) in &mut roots {
        if *v != Visibility::Hidden {
            ctl.camera.covered.push((e, *v));
            *v = Visibility::Hidden;
        }
    }
}

/// The frame after: all that was hidden is back, and the flash goes off.
fn uncover(time: Res<Time>, mut ctl: ResMut<TouchCtl>, mut nodes: Query<&mut Visibility, With<Node>>) {
    if ctl.camera.flash > 0.0 {
        ctl.camera.flash = (ctl.camera.flash - FLASH / FLASH_SECS * time.delta_secs()).max(0.0);
    }
    if !ctl.camera.clean {
        return;
    }
    ctl.camera.clean = false;
    ctl.camera.flash = ctl.camera.next_flash;
    for (e, was) in std::mem::take(&mut ctl.camera.covered) {
        if let Ok(mut v) = nodes.get_mut(e) {
            *v = was;
        }
    }
}

#[derive(Component)]
struct Flash;

fn flash(mut commands: Commands, ctl: Res<TouchCtl>, mut nodes: Query<(Entity, &mut BackgroundColor), With<Flash>>) {
    let white = Color::WHITE.with_alpha(ctl.camera.flash);
    for (e, mut c) in &mut nodes {
        if ctl.camera.flash > 0.0 {
            c.set_if_neq(BackgroundColor(white));
        } else {
            commands.entity(e).try_despawn();
        }
    }
    if ctl.camera.flash > 0.0 && nodes.is_empty() {
        let all = Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() };
        commands.spawn((Flash, GlobalZIndex(1900), all, BackgroundColor(white)));
    }
}

#[derive(Component)]
struct Icon;

/// The little camera on the button, as strong as the other buttons' names.
fn icon(
    mut commands: Commands,
    ctl: Res<TouchCtl>,
    mut images: ResMut<Assets<Image>>,
    mut picture: Local<Option<Handle<Image>>>,
    parts: Query<(Entity, &OverlayPart)>,
    mut icons: Query<&mut ImageNode, With<Icon>>,
) {
    let button = p2touch::Action::Camera;
    // (a new level can take it away)
    if icons.is_empty() {
        let Some((e, _)) = parts.iter().find(|p| *p.1 == OverlayPart::Button(button)) else { return };
        let image = picture.get_or_insert_with(|| images.add(crate::touchctl::picture(include_bytes!("art/camera.png")))).clone();
        let node = Node { width: Val::Percent(62.0), height: Val::Percent(62.0), ..default() };
        commands.entity(e).with_child((Icon, node, ImageNode { image, color: Color::NONE, ..default() }));
        return;
    }
    let Some(strong) = ctl.name_strength(button) else { return };
    let color = Color::WHITE.with_alpha(strong);
    for mut i in &mut icons {
        if i.color != color {
            i.color = color;
        }
    }
}

pub(crate) fn install(app: &mut App) {
    app.add_systems(First, uncover)
        .add_systems(Update, place.after(crate::cinema_view::apply_cinema_view).before(crate::zone_fog::zone_fog))
        .add_systems(Update, (icon, flash))
        .add_systems(PostUpdate, cover.before(VisibilitySystems::VisibilityPropagate));
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 1.0 / 60.0;

    #[test]
    fn a_burst_goes_on_while_held_and_ends_at_twenty() {
        let mut c = Camera::default();
        assert_eq!(c.slid(Vec2::new(4.0, 3.0)), Slid::None);
        assert_eq!(c.slid(Vec2::new(-11.0, 3.0)), Slid::Burst);
        assert_eq!((0..62).filter(|_| c.due(DT, true, true)).count(), 5, "at once, then four a second");
        assert_eq!((0..60 * 20).filter(|_| c.due(DT, true, true)).count(), 15);
        c.slid(Vec2::new(11.0, 0.0));
        assert!(c.due(DT, true, true));
        assert!(!(0..60).any(|_| c.due(DT, true, false)), "no room: left out");
        assert!(!(0..14).any(|_| c.due(DT, true, true)), "and not made up for");
        assert!(!(0..60).any(|_| c.due(DT, false, true)), "lifted");
        // Over within the frame: one photo.
        c.slid(Vec2::new(30.0, 0.0));
        assert!(c.due(DT, false, true) && !c.due(DT, false, true));
    }

    #[test]
    fn a_photo_waits_for_room_and_a_selfie_for_its_view() {
        let mut c = Camera::default();
        c.tapped();
        assert!(!c.due(DT, false, false) && c.due(DT, false, true) && !c.due(DT, false, true));
        c.held();
        let at = (0..60).position(|_| c.due(DT, true, true)).unwrap();
        assert!((8..=9).contains(&at), "{at}");
        // A slow frame isn't enough.
        c.stop();
        c.held();
        assert!(!c.due(0.2, true, true));
        c.stop();
        assert!(!(0..60).any(|_| c.due(DT, true, true)));
        // Dropped when there is no room for long.
        c.held();
        assert!(!(0..120).any(|_| c.due(DT, true, false)) && c.selfie.is_none());
        c.tapped();
        assert!(!(0..120).any(|_| c.due(DT, true, false)) && !c.due(DT, true, true));
    }

    #[test]
    fn a_slide_down_freezes_and_another_goes_back() {
        let mut c = Camera::default();
        assert_eq!(c.slid(Vec2::new(5.0, 30.0)), Slid::None);
        assert_eq!(c.slid(Vec2::new(5.0, 41.0)), Slid::Freeze);
        assert!(c.frozen());
        assert_eq!(c.slid(Vec2::new(60.0, 5.0)), Slid::None, "no burst of a still world");
        c.held();
        assert!(c.selfie.is_none() && c.due(DT, true, true));
        assert_eq!(c.slid(Vec2::new(0.0, 41.0)), Slid::Freeze);
        assert!(!c.frozen() && !outside());
    }

    #[test]
    fn the_free_camera_starts_from_the_players_view() {
        let tf = Transform::from_xyz(3.0, 2.0, -5.0).looking_to(Vec3::new(1.0, -0.4, 0.7), Vec3::Y);
        let mut v = View::of(&tf);
        assert!(v.forward().distance(*tf.forward()) < 1e-4);
        v.fly(Vec2::ZERO, Vec2::new(2.0, 0.0), 0.0);
        assert!((v.at - tf.translation).distance(*tf.right() * 2.0) < 1e-4, "right is right");
        v.fly(Vec2::new(90.0, 0.0), Vec2::ZERO, 1.0);
        assert!(v.forward().dot(*tf.right()) > 0.9, "a drag to the right turns right");
        v.fly(Vec2::new(0.0, 400.0), Vec2::ZERO, 0.0);
        assert!(v.pitch < 1.56 && v.forward().is_finite());
    }

    #[test]
    fn one_message_for_a_burst() {
        let mut c = Camera { waiting: 3, ..default() };
        c.answered(None);
        assert_eq!(c.news(), None);
        c.answered(None);
        c.answered(None);
        assert_eq!(c.news().as_deref(), Some("3 photos saved to Photos"));
        assert_eq!(c.news(), None);
        c.waiting = 1;
        c.answered(Some(REFUSED));
        assert_eq!(c.news().as_deref(), Some(REFUSED));
        c.waiting = 1;
        c.answered(None);
        assert_eq!(c.news().as_deref(), Some("Saved to Photos"));
    }

    /// Only the game's fade stays on a picture; all the rest is back a frame later, under the flash.
    #[test]
    fn a_picture_has_no_controls_on_it() {
        let mut app = App::new();
        app.init_resource::<Time>().init_resource::<Assets<Image>>().insert_resource(TouchCtl::load());
        app.add_systems(First, uncover).add_systems(Update, (icon, flash)).add_systems(PostUpdate, cover);
        let fade = app.world_mut().spawn((crate::cinema_view::FadeOverlay, Node::default())).id();
        let button = app.world_mut().spawn((OverlayPart::Button(p2touch::Action::Camera), Node::default(), Visibility::Visible)).id();
        let off = app.world_mut().spawn((Node::default(), Visibility::Hidden)).id();
        let hands = app.world_mut().spawn((crate::weapons::FpCamera, bevy::prelude::Camera::default())).id();
        app.update();
        let seen = |app: &App| [fade, button, off].map(|e| *app.world().get::<Visibility>(e).unwrap());
        let normal = seen(&app);
        assert_eq!(app.world().get::<Children>(button).map(|c| c.len()), Some(1), "the picture on the button");
        let mut ctl = app.world_mut().resource_mut::<TouchCtl>();
        (ctl.camera.clean, ctl.camera.next_flash) = (true, FLASH);
        ctl.camera.freeze = Some(Freeze::default());
        // (as `shoot` leaves it, after the frame's `uncover`)
        app.world_mut().run_schedule(PostUpdate);
        assert_eq!(seen(&app), [normal[0], Visibility::Hidden, Visibility::Hidden]);
        assert!(!app.world().get::<bevy::prelude::Camera>(hands).unwrap().is_active);
        app.update();
        assert_eq!(seen(&app), normal);
        assert_eq!(app.world_mut().query::<&Flash>().iter(app.world()).count(), 1);
        app.world_mut().resource_mut::<TouchCtl>().camera.flash = 0.0;
        app.update();
        assert_eq!(app.world_mut().query::<&Flash>().iter(app.world()).count(), 0);
    }

    #[test]
    fn a_picture_that_cannot_be_read_is_told() {
        let mut app = App::new();
        app.insert_resource(TouchCtl::load());
        let shot = app.world_mut().spawn_empty().observe(caught).id();
        let mut ctl = app.world_mut().resource_mut::<TouchCtl>();
        (ctl.camera.shot, ctl.camera.waiting) = (Some((shot, 0.0)), 1);
        let mut image = Image::default();
        image.texture_descriptor.format = TextureFormat::Rgba16Float;
        app.world_mut().trigger(ScreenshotCaptured { entity: shot, image: image.clone() });
        app.world_mut().trigger(ScreenshotCaptured { entity: shot, image });
        let cam = &mut app.world_mut().resource_mut::<TouchCtl>().camera;
        assert!(cam.shot.is_none());
        assert_eq!(cam.news().as_deref(), Some(NO_PHOTO));
    }
}
