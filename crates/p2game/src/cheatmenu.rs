//! CHEAT's menu on the screen: a panel under the button with switches, things to
//! take, and the ways to the levels and the console. `touchctl` follows
//! the fingers, the rows' places are in `p2touch`, what the switches do in `cheats`.

use bevy::prelude::*;

use crate::cheats::{Gift, Switch};
use crate::touchctl::TouchCtl;

#[derive(Component)]
pub(crate) struct MenuRoot;

/// What the menu on the screen was drawn for.
#[derive(PartialEq)]
pub(crate) struct Drawn(p2touch::CheatMenu, Option<usize>, Vec<Switch>, p2touch::Screen, Option<String>);

const PANEL: Color = Color::srgba(0.07, 0.03, 0.03, 0.92);
const EDGE: Color = Color::srgb(0.58, 0.12, 0.09);
const RED: Color = Color::srgb(0.93, 0.33, 0.16);
const GOLD: Color = Color::srgb(1.0, 0.85, 0.3);
const GREY: Color = Color::srgb(0.68, 0.64, 0.62);

/// Draws the menu anew whenever what it shows changes, over the controls.
pub(crate) fn cheat_menu_system(mut commands: Commands, ctl: Res<TouchCtl>, roots: Query<Entity, With<MenuRoot>>, mut drawn: Local<Option<Drawn>>) {
    let now = ctl.cheat_menu.as_ref().map(|m| Drawn(m.geo, m.finger.map(|f| f.1), ctl.switches.clone(), ctl.screen, m.said.clone()));
    if *drawn == now && roots.is_empty() == now.is_none() {
        return;
    }
    for e in &roots {
        commands.entity(e).despawn();
    }
    *drawn = now;
    let Some(Drawn(m, finger, on, s, said)) = drawn.as_ref() else { return };
    let min = s.min_side();
    let vmin = |pt: f32| Val::VMin(pt / min * 100.0);
    // A box by its top left corner, in points.
    let at = |x: f32, y: f32, w: f32, h: f32, r: f32| Node {
        position_type: PositionType::Absolute,
        left: Val::Percent(x / s.w.max(1.0) * 100.0),
        top: Val::Percent(y / s.h.max(1.0) * 100.0),
        width: vmin(w),
        height: vmin(h),
        align_items: AlignItems::Center,
        border: UiRect::all(Val::Px(1.5)),
        border_radius: BorderRadius::all(vmin(r)),
        ..default()
    };
    let text = |t: &str, size: f32, colour: Color| (Text::new(t), TextFont { font_size: bevy::text::FontSize::Px(size), ..default() }, TextColor(colour));
    let root = Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() };
    commands.spawn((MenuRoot, GlobalZIndex(1500), root, BackgroundColor(Color::BLACK.with_alpha(0.35)))).with_children(|p| {
        p.spawn((at(m.x, m.y, m.w, m.h, 14.0), BackgroundColor(PANEL), BorderColor::all(EDGE)));
        let mut title = at(m.x, m.y + 2.0, m.w, p2touch::CheatMenu::TITLE - 2.0, 0.0);
        title.justify_content = JustifyContent::Center;
        p.spawn(title).with_child(text(said.as_deref().unwrap_or("CHEATS"), 14.0, if said.is_some() { GOLD } else { RED }));
        for (i, switch) in Switch::ALL.into_iter().enumerate() {
            let (x, y, w, h) = m.row(i);
            let lit = on.contains(&switch);
            let fill = match (lit, *finger == Some(i)) {
                (_, true) => GOLD.with_alpha(0.35),
                (true, _) => GOLD.with_alpha(0.2),
                _ => Color::WHITE.with_alpha(0.07),
            };
            let mut row = at(x, y, w, h, 9.0);
            row.justify_content = JustifyContent::SpaceBetween;
            row.padding = UiRect::horizontal(vmin(10.0));
            p.spawn((row, BackgroundColor(fill), BorderColor::all(if lit { GOLD.with_alpha(0.7) } else { Color::NONE }))).with_children(|p| {
                p.spawn(Node { flex_direction: FlexDirection::Column, ..default() }).with_children(|p| {
                    p.spawn(text(switch.name(), 13.0, if lit { GOLD } else { Color::WHITE }));
                    p.spawn(text(switch.about(), 7.5, GREY));
                });
                p.spawn(text(if lit { "ON" } else { "OFF" }, 13.0, if lit { GOLD } else { GREY }));
            });
        }
        let gifts = Gift::ALL.into_iter().map(|g| (g.name(), 12.0));
        for (i, (name, size)) in gifts.chain([("GO TO A DAY OR LEVEL", 13.0), ("CONSOLE", 13.0)]).enumerate() {
            let i = m.rows + i;
            let (x, y, w, h) = m.row(i);
            let mut row = at(x, y, w, h, 9.0);
            row.justify_content = JustifyContent::Center;
            let fill = if *finger == Some(i) { GOLD.with_alpha(0.35) } else { Color::WHITE.with_alpha(0.07) };
            p.spawn((row, BackgroundColor(fill), BorderColor::all(Color::NONE))).with_child(text(name, size, Color::WHITE));
        }
    });
}
