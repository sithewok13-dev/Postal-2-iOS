//! The weapon wheel, as in the Half-Life, DOOM 3 and Jedi Knight iOS ports: every weapon the player
//! carries in its slice, with the game's own icon and its ammo. `touchctl` opens it from the weapon
//! icon and follows the fingers (the geometry is in `p2touch`); here are the game's side of it, the
//! weapons and switching to one, and its drawing.

use bevy::prelude::*;
use p2canvas::render::{CanvasAssets, RenderCache};
use p2touch::Aim;
use uscript::vm::{ObjId, Value, Vm};

use crate::touchctl::TouchCtl;

/// One slice.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Weapon {
    pub id: ObjId,
    pub name: String,
    /// None for what needs none (hands, melee).
    pub ammo: Option<i32>,
    /// Can be switched to: has ammo, if it needs any.
    pub usable: bool,
    /// Path of its icon's texture.
    pub picture: Option<String>,
}

fn obj(vm: &Vm, o: ObjId, name: &str) -> Option<ObjId> {
    vm.get_prop(o, name).and_then(|v| v.as_obj()).filter(|&o| vm.objects.get(o).is_some_and(|x| !x.deleted))
}

fn flag(vm: &Vm, o: ObjId, name: &str) -> Option<bool> {
    vm.get_prop(o, name).map(|v| v.as_bool())
}

fn class_name(vm: &Vm, o: ObjId) -> String {
    vm.classes[vm.objects[o].class].name.clone()
}

/// The pawn's weapons in the game's order (group, then place in it), and the one in hand or coming
/// up. Without the kicking foot and the zipper, which have their own buttons.
pub(crate) fn weapons(vm: &mut Vm, pc: ObjId) -> (Vec<Weapon>, Option<ObjId>) {
    let Some(pawn) = obj(vm, pc, "Pawn") else { return (Vec::new(), None) };
    let current = obj(vm, pawn, "PendingWeapon").or_else(|| obj(vm, pawn, "Weapon"));
    let apart = [obj(vm, pawn, "MyFoot"), obj(vm, pawn, "MyUrethra")];
    let mut found: Vec<(i32, i32, ObjId)> = Vec::new();
    let mut next = obj(vm, pawn, "Inventory");
    let mut seen = 0;
    while let Some(i) = next.filter(|_| seen < 300) {
        seen += 1;
        next = obj(vm, i, "Inventory");
        let c = vm.objects[i].class;
        if vm.class_is_a(c, "Weapon") && !apart.contains(&Some(i)) && !vm.class_is_a(c, "FootWeapon") && !vm.class_is_a(c, "UrethraWeapon") {
            let n = |p: &str| vm.get_prop(i, p).map(|v| v.as_int()).unwrap_or(0);
            found.push((n("InventoryGroup"), n("GroupOffset"), i));
        }
    }
    found.sort();
    let list = found.into_iter().map(|(_, _, i)| slice(vm, i, current == Some(i))).collect();
    (list, current)
}

fn slice(vm: &mut Vm, w: ObjId, in_hand: bool) -> Weapon {
    let class = class_name(vm, w);
    let hands = vm.class_is_a(vm.objects[w].class, "HandsWeapon");
    let empty = matches!(vm.call_event(w, "HasAmmo", vec![]), Ok(Some(v)) if !v.as_bool());
    let ammo_obj = obj(vm, w, "AmmoType");
    let counted = !hands && ammo_obj.is_some_and(|a| flag(vm, a, "bInfinite") != Some(true) && flag(vm, a, "bShowAmmoOnHud") != Some(false));
    let ammo = ammo_obj.filter(|_| counted).and_then(|a| vm.get_prop(a, "AmmoAmount")).map(|v| v.as_int());
    let picture = |o: Option<ObjId>, prop: &str| {
        let path = vm.get_prop(o?, prop)?.as_resource()?.to_string();
        // (S_...: the level editor's icons, what an actor without one of its own has)
        (!path.rsplit('.').next().unwrap_or("").to_ascii_lowercase().starts_with("s_")).then_some(path)
    };
    let picture = picture(Some(w), "OverrideHUDIcon").or_else(|| picture(ammo_obj, "Texture")).or_else(|| picture(Some(w), "Icon"));
    let name = vm.get_prop(w, "ItemName").map(|v| v.as_str()).filter(|n| !n.trim().is_empty());
    Weapon { id: w, name: name.unwrap_or_else(|| plain_name(&class)), ammo, usable: hands || in_hand || !empty, picture }
}

/// "ShotgunWeapon" is "Shotgun", "GasCanWeapon" "Gas Can".
fn plain_name(class: &str) -> String {
    let mut out = String::new();
    for c in class.strip_suffix("Weapon").filter(|c| !c.is_empty()).unwrap_or(class).chars() {
        if c.is_uppercase() && out.chars().last().is_some_and(|l| l.is_lowercase()) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// Switches to a weapon the player carries, by the game's own function for that if it has it, else
/// as its weapon keys do: named as the next one, and the one in hand put down.
pub(crate) fn select(vm: &mut Vm, pc: ObjId, w: ObjId) {
    let Some(pawn) = obj(vm, pc, "Pawn") else { return };
    if vm.objects.get(w).is_none_or(|o| o.deleted) {
        return;
    }
    let coming = |vm: &Vm| obj(vm, pawn, "PendingWeapon").or_else(|| obj(vm, pawn, "Weapon")) == Some(w);
    let n = |p: &str| vm.get_prop(w, p).map(|v| v.as_int()).unwrap_or(0);
    let place = format!("{} {}", n("InventoryGroup"), n("GroupOffset"));
    let mut how = "game";
    if vm.find_function(vm.objects[pc].class, "SwitchToThisWeapon").is_some() {
        let args = vm.exec_args(pc, "SwitchToThisWeapon", &place).unwrap_or_default();
        if let Err(e) = vm.call_event(pc, "SwitchToThisWeapon", args) {
            vm.record_error("SwitchToThisWeapon", &e);
        }
    }
    if !coming(vm) {
        how = "direct";
        let before = obj(vm, pawn, "PendingWeapon");
        vm.set_prop(pawn, "PendingWeapon", Value::Object(Some(w)));
        let r = match obj(vm, pawn, "Weapon") {
            Some(held) => vm.call_event(held, "PutDown", vec![]),
            None => vm.call_event(pawn, "ChangedWeapon", vec![]),
        };
        let refused = match r {
            Ok(v) => v.is_some_and(|v| matches!(v, Value::Bool(false))),
            Err(e) => {
                vm.record_error("wheel PutDown", &e);
                true
            }
        };
        if refused {
            vm.set_prop(pawn, "PendingWeapon", Value::Object(before));
        }
    }
    crate::perflog::report(&format!("wheel: {} ({place}) {how} -> {}", class_name(vm, w), if coming(vm) { "ok" } else { "refused" }));
}

// --- Drawing -----------------------------------------------------------------------------------

#[derive(Component)]
pub(crate) struct WheelRoot;

/// What the wheel on the screen was drawn for.
#[derive(PartialEq)]
pub(crate) struct Drawn(u32, Aim, bool, p2touch::Screen);

const DARK: Color = Color::srgb(0.05, 0.03, 0.03);
const SLICE: Color = Color::srgba(0.33, 0.07, 0.06, 0.92);
const EMPTY: Color = Color::srgba(0.13, 0.11, 0.11, 0.92);
const IN_HAND: Color = Color::srgba(0.58, 0.16, 0.12, 0.95);
const HOT: Color = Color::srgb(0.93, 0.33, 0.16);
const GREY: Color = Color::srgb(0.65, 0.62, 0.6);

/// Draws the wheel anew whenever what it shows changes, over the controls.
pub(crate) fn wheel_system(
    mut commands: Commands,
    ctl: Res<TouchCtl>,
    roots: Query<Entity, With<WheelRoot>>,
    assets: Option<Res<CanvasAssets>>,
    cache: Option<ResMut<RenderCache>>,
    mut images: ResMut<Assets<Image>>,
    mut drawn: Local<Option<Drawn>>,
) {
    let now = ctl.wheel.as_ref().map(|w| Drawn(w.serial, w.hot(), w.tap_mode, ctl.screen));
    if *drawn == now && roots.is_empty() == now.is_none() {
        return;
    }
    for e in &roots {
        commands.entity(e).despawn();
    }
    *drawn = now;
    let (Some(wheel), Some(assets), Some(mut cache)) = (ctl.wheel.as_ref(), assets, cache) else { return };
    let (s, g, hot) = (&ctl.screen, &wheel.geo, wheel.hot());
    let min = s.min_side();
    let vmin = |pt: f32| Val::VMin(pt / min * 100.0);
    // A box round a point, both in points (as the other controls': see `overlay_system`).
    let at = |x: f32, y: f32, w: f32, h: f32| Node {
        position_type: PositionType::Absolute,
        left: Val::Percent(x / s.w.max(1.0) * 100.0),
        top: Val::Percent(y / s.h.max(1.0) * 100.0),
        width: vmin(w),
        height: vmin(h),
        margin: UiRect { left: vmin(-w * 0.5), top: vmin(-h * 0.5), ..default() },
        justify_content: JustifyContent::Center,
        align_items: AlignItems::Center,
        border_radius: BorderRadius::MAX,
        ..default()
    };
    // Pie slices: colours by angle, clockwise from the end of the gap at the bottom.
    let pie = |colour: &dyn Fn(usize) -> Color| {
        let mut stops = Vec::new();
        for i in 0..wheel.weapons.len() {
            let (a, b) = ((g.slice * i as f32 + 0.7).to_radians(), (g.slice * (i + 1) as f32 - 0.7).to_radians());
            let c = colour(i);
            let clear = c.with_alpha(0.0);
            stops.extend([AngularColorStop::new(clear, a), AngularColorStop::new(c, a), AngularColorStop::new(c, b), AngularColorStop::new(clear, b)]);
        }
        BackgroundGradient::from(ConicGradient::new(UiPosition::CENTER, stops).with_start(g.first_edge().to_radians()))
    };
    let text = |t: String, size: f32, colour: Color| (Text::new(t), TextFont { font_size: bevy::text::FontSize::Px(size), ..default() }, TextLayout { justify: Justify::Center, ..default() }, TextColor(colour));
    let (cx, cy) = g.centre;
    let pop = match hot {
        Aim::Slice(i) if wheel.weapons[i].usable => Some(i),
        _ => None,
    };
    let current = wheel.current;
    let root = Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() };
    commands.spawn((WheelRoot, GlobalZIndex(1500), root, BackgroundColor(Color::BLACK.with_alpha(0.45)))).with_children(|p| {
        p.spawn((
            at(cx, cy, 2.0 * g.r1, 2.0 * g.r1),
            pie(&|i| {
                if !wheel.weapons[i].usable {
                    EMPTY
                } else if current == Some(i) {
                    IN_HAND
                } else {
                    SLICE
                }
            }),
        ));
        if let Some(hot) = pop {
            let r = g.r1 + p2touch::WHEEL_POP;
            p.spawn((at(cx, cy, 2.0 * r, 2.0 * r), pie(&|i| if i == hot { HOT } else { Color::NONE })));
        }
        let mut hub = at(cx, cy, 2.0 * g.r0, 2.0 * g.r0);
        hub.border = UiRect::all(Val::Px(2.0));
        p.spawn((hub, BackgroundColor(DARK), BorderColor::all(SLICE)));
        for (i, w) in wheel.weapons.iter().enumerate() {
            let (x, y, size) = g.icon(i);
            let alpha = if w.usable { 1.0 } else { 0.4 };
            let picture = w.picture.as_ref().and_then(|path| cache.picture(&mut images, &assets.db, path));
            if let Some((image, (iw, ih))) = picture {
                let k = size / (iw.max(ih).max(1) as f32);
                let mut n = at(x, y, iw as f32 * k, ih as f32 * k);
                n.border_radius = BorderRadius::ZERO;
                p.spawn((n, ImageNode { image, color: Color::WHITE.with_alpha(alpha), ..default() }));
            } else {
                let longest = w.name.split_whitespace().map(|t| t.len()).max().unwrap_or(1) as f32;
                p.spawn(at(x, y, size * 1.2, size)).with_child(text(w.name.replace(' ', "\n"), (size * 1.2 / (0.62 * longest)).clamp(6.0, 11.0), Color::WHITE.with_alpha(alpha)));
            }
            if let Some(ammo) = w.ammo {
                let mut n = at(x, y + size * 0.5, 30.0, 12.0);
                n.align_items = AlignItems::Center;
                p.spawn((n, BackgroundColor(Color::BLACK.with_alpha(0.55 * alpha)))).with_child(text(ammo.to_string(), 9.0, Color::WHITE.with_alpha(alpha.max(0.6))));
            }
        }
        // The middle: what lifting takes, or what to do; "cancel" in the gap.
        let (title, hint, colour) = match hot {
            Aim::Slice(i) => (wheel.weapons[i].name.clone(), if wheel.weapons[i].usable { if wheel.pad { crate::pad::wheel_hint(!wheel.tap_mode, true) } else { "lift to take" } } else { "no ammo" }, if wheel.weapons[i].usable { HOT } else { GREY }),
            Aim::Cancel => ("CANCEL".into(), if wheel.pad { crate::pad::wheel_hint(!wheel.tap_mode, false) } else { "lift to cancel" }, GREY),
            Aim::None => (current.map(|i| wheel.weapons[i].name.clone()).unwrap_or("WEAPONS".into()), if wheel.pad { "point a stick" } else if wheel.tap_mode { "tap a weapon" } else { "slide to a weapon" }, Color::WHITE),
        };
        let title = title.to_uppercase();
        let longest = title.split_whitespace().map(|t| t.chars().count()).max().unwrap_or(1).max(1) as f32;
        let room = 2.0 * g.r0 - 16.0;
        let mut n = at(cx, cy - 8.0, room, g.r0);
        n.border_radius = BorderRadius::ZERO;
        p.spawn(n).with_child(text(title, (room / (0.62 * longest)).clamp(8.0, 14.0), colour));
        p.spawn(at(cx, cy + g.r0 * 0.55, room, 14.0)).with_child(text(hint.into(), 9.0, GREY));
        p.spawn(at(cx, cy + g.r1 - 14.0, 60.0, 14.0)).with_child(text("CANCEL".into(), 10.0, if hot == Aim::Cancel { Color::WHITE } else { GREY }));
    });
}
