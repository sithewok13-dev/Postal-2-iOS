//! The list of days and levels in CHEAT's menu: the days of the week first, then every installed map.
//! The world holds still while it is up. `touchctl` hands it the fingers.
//!
//! A day starts anew on its first map, as `?SetDay=` does: with nothing carried along, since errand
//! items and the state of another day would be wrong there. A map is gone to the way the level's own
//! exits do it, so the day, the errands and what the Dude carries stay.

use bevy::input::touch::Touches;
use bevy::prelude::*;
use p2game::boot::{split_url, url_option};
use p2touch::Screen;
use uscript::vm::{ClassId, ObjId, Value, Vm};

use crate::perflog::report;
use crate::touchctl::TouchCtl;
use crate::window::Sim;

/// The usual week, and the one that goes on through the weekend.
const WEEK: &str = "GameTypes.GameSinglePlayer";
const LONG_WEEK: &str = "GameTypes.AWPGameInfo";
/// Where a day starts when the game doesn't say.
const DAY_MAP: &str = "suburbs-3";
/// Maps for several players, by the start of their names.
const VERSUS: [&str; 4] = ["dm-", "tdm-", "ctf-", "gb-"];

const TITLE: f32 = 44.0;
const ROW: f32 = 52.0;
const PAD: f32 = 8.0;
const GAP: f32 = 6.0;
/// A finger that moves this far scrolls, and no longer picks.
const DRAG: f32 = 10.0;
/// The list rolls on after a flick: its speed is down to a third after this long (s), and it stands
/// still below this many points a second. A touch on a list faster than that only stops it.
const ROLL_SECS: f32 = 0.33;
const ROLL_MIN: f32 = 25.0;
/// Seconds the game has to start the trip by itself.
const TRIP_SECS: f32 = 8.0;

#[derive(Clone, Debug, PartialEq)]
enum Go {
    Day(String),
    Map(String),
}

#[derive(Clone, Debug, PartialEq)]
struct Row {
    name: String,
    about: String,
    go: Go,
    /// Where the player is.
    here: bool,
}

/// The panel, in points: two columns of rows that scroll under a title.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Panel {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Panel {
    fn new(s: &Screen) -> Panel {
        let (l, r) = (s.left + PAD, s.w - s.right - PAD);
        let w = 520.0f32.min(r - l);
        let y = s.top + PAD;
        Panel { x: (l + r - w) * 0.5, y, w, h: (s.h - s.bottom - PAD - y).min(620.0) }
    }

    fn covers(&self, p: Vec2) -> bool {
        (self.x..=self.x + self.w).contains(&p.x) && (self.y..=self.y + self.h).contains(&p.y)
    }

    fn on_close(&self, p: Vec2) -> bool {
        p.x >= self.x + self.w - 56.0 && p.y < self.y + TITLE
    }

    /// Height of the window the rows scroll in.
    fn window(&self) -> f32 {
        self.h - TITLE - PAD
    }

    fn most(&self, rows: usize) -> f32 {
        (rows.div_ceil(2) as f32 * ROW - GAP - self.window()).max(0.0)
    }

    /// Row `i`'s box in the list: left, top, width, height.
    fn row(&self, i: usize) -> (f32, f32, f32, f32) {
        let w = (self.w - 2.0 * PAD - GAP) * 0.5;
        ((i % 2) as f32 * (w + GAP), (i / 2) as f32 * ROW, w, ROW - GAP)
    }

    fn row_at(&self, p: Vec2, scroll: f32, rows: usize) -> Option<usize> {
        let at = p - Vec2::new(self.x + PAD, self.y + TITLE);
        if !(0.0..self.window()).contains(&at.y) || !(0.0..self.w - 2.0 * PAD).contains(&at.x) {
            return None;
        }
        let i = ((at.y + scroll) / ROW) as usize * 2 + (at.x > (self.w - 2.0 * PAD) * 0.5) as usize;
        (i < rows).then_some(i)
    }
}

struct Grip {
    id: u64,
    start: Vec2,
    last: Vec2,
    /// The row it is on, until it scrolls.
    row: Option<usize>,
    scrolls: bool,
}

struct Open {
    rows: Vec<Row>,
    panel: Panel,
    scroll: f32,
    /// Points a second.
    speed: f32,
    grip: Option<Grip>,
    serial: u32,
}

/// A trip the game was asked to make: where, from which level, and how long it may still take.
struct Trip {
    map: String,
    serial: u64,
    left: f32,
}

#[derive(Default)]
pub(crate) struct Levels {
    /// Asked for; it opens within the frame, once the maps are known.
    asked: bool,
    open: Option<Open>,
    opened: u32,
    picked: Option<Row>,
    trip: Option<Trip>,
}

impl Levels {
    pub(crate) fn ask(&mut self) {
        self.asked = true;
    }

    pub(crate) fn is_open(&self) -> bool {
        self.asked || self.open.is_some()
    }

    pub(crate) fn close(&mut self) {
        self.asked = false;
        self.open = None;
    }

    fn show(&mut self, rows: Vec<Row>, s: &Screen) {
        self.asked = false;
        self.opened += 1;
        self.open = Some(Open { rows, panel: Panel::new(s), scroll: 0.0, speed: 0.0, grip: None, serial: self.opened });
    }

    /// The fingers on it. A touch beside it closes it, and counts for nothing.
    pub(crate) fn touch(&mut self, touches: &Touches, dt: f32) {
        let Some(o) = self.open.as_mut() else {
            // (not open yet)
            if touches.any_just_pressed() {
                self.close();
            }
            return;
        };
        let most = o.panel.most(o.rows.len());
        let dt = dt.max(0.001);
        // The lifted ones first: iOS gives their ids to new ones at once.
        if let Some(g) = o.grip.take_if(|g| touches.just_released(g.id)) {
            let end = touches.get_released(g.id).map_or(g.last, |t| t.position());
            if let Some(row) = g.row.filter(|&r| !g.scrolls && end.distance(g.start) <= DRAG && o.panel.row_at(end, o.scroll, o.rows.len()) == Some(r)) {
                self.picked = o.rows.get(row).cloned();
                self.close();
                return;
            }
        } else if o.grip.as_ref().is_some_and(|g| touches.get_pressed(g.id).is_none()) {
            o.grip = None;
        }
        for t in touches.iter_just_pressed() {
            let p = t.position();
            if !o.panel.covers(p) || o.panel.on_close(p) {
                self.close();
                return;
            }
            if o.grip.is_none() {
                let row = if o.speed.abs() > ROLL_MIN { None } else { o.panel.row_at(p, o.scroll, o.rows.len()) };
                o.grip = Some(Grip { id: t.id(), start: p, last: p, row, scrolls: false });
                o.speed = 0.0;
            }
        }
        if let Some(g) = o.grip.as_mut() {
            let Some(p) = touches.get_pressed(g.id).map(|t| t.position()) else { return };
            if !g.scrolls && p.distance(g.start) > DRAG {
                (g.scrolls, g.row) = (true, None);
            }
            let d = if g.scrolls { g.last.y - p.y } else { 0.0 };
            if g.scrolls || p.distance(g.start) <= DRAG {
                g.last = p;
            }
            o.scroll = (o.scroll + d).clamp(0.0, most);
            o.speed = o.speed * 0.6 + d / dt * 0.4;
        } else if o.speed != 0.0 {
            let to = o.scroll + o.speed * dt;
            o.scroll = to.clamp(0.0, most);
            o.speed *= (-dt / ROLL_SECS).exp();
            if o.speed.abs() < ROLL_MIN || o.scroll != to {
                o.speed = 0.0;
            }
        }
    }
}

/// Once a frame after the touches: opens the list that was asked for, and goes where one was picked.
pub(crate) fn frame(touch: &mut TouchCtl, sim: &mut Sim, dt: f32) {
    if touch.levels.asked {
        let screen = touch.screen;
        touch.levels.show(rows(sim), &screen);
    }
    if let Some(row) = touch.levels.picked.take() {
        touch.say(format!("Going to {}", row.name));
        touch.levels.trip = go(sim, &row.go);
    }
    let held = touch.menu || touch.holds_game();
    let Some(t) = touch.levels.trip.as_mut() else { return };
    if t.serial != sim.game.level_serial || sim.game.host.pending_travel.borrow().is_some() {
        touch.levels.trip = None;
    } else if !held {
        t.left -= dt;
        if t.left <= 0.0 {
            report(&format!("levels: the game didn't go to {}: going there directly", t.map));
            directly(sim, &t.map);
            touch.levels.trip = None;
        }
    }
}

fn go(sim: &mut Sim, to: &Go) -> Option<Trip> {
    let map = match to {
        Go::Day(url) => {
            report(&format!("levels: {url}"));
            p2game::travel::set_carry_items(false);
            sim.request_travel(url);
            return None;
        }
        Go::Map(map) => map,
    };
    report(&format!("levels: {map}"));
    let game = &mut sim.game;
    let vm = &mut game.world.vm;
    let live = |vm: &Vm, o: ObjId| vm.objects.get(o).is_some_and(|x| !x.deleted);
    let pc = game.player_controller.filter(|&pc| live(vm, pc));
    let alive = pc.and_then(|pc| vm.get_prop(pc, "Pawn")).and_then(|v| v.as_obj()).filter(|&p| live(vm, p)).and_then(|p| vm.get_prop(p, "Health")).is_some_and(|h| h.as_float() > 0.0);
    // What a level's exit runs: it packs up the day's state and has the player travel.
    const EXIT: &str = "SendPlayerTo";
    if let (Some(pc), Some(g), true) = (pc, game.game_info.filter(|&g| live(vm, g)), alive) {
        if vm.find_function(vm.objects[g].class, EXIT).is_some() {
            match vm.call_event(g, EXIT, vec![Value::Object(Some(pc)), Value::Str(map.clone())]) {
                Ok(_) => return Some(Trip { map: map.clone(), serial: game.level_serial, left: TRIP_SECS }),
                Err(e) => vm.record_error(EXIT, &e),
            }
        }
        report(&format!("levels: {EXIT} is missing or failed in {}", game.game_class));
    }
    directly(sim, map);
    None
}

/// Without the game's help: the same day, anew.
fn directly(sim: &Sim, map: &str) {
    let vm = &sim.game.world.vm;
    let day = sim.game.game_info.and_then(|g| vm.get_prop(g, "TheGameState")).and_then(|v| v.as_obj()).and_then(|s| vm.get_prop(s, "CurrentDay")).map_or(0, |d| d.as_int());
    let game = if days(vm, sim.game.game_info.map(|g| vm.objects[g].class)).is_empty() { WEEK } else { &sim.game.game_class };
    sim.request_travel(&day_url(map, day.max(0) as usize, game));
}

// --- What there is to go to --------------------------------------------------------------------

fn rows(sim: &mut Sim) -> Vec<Row> {
    let running = sim.game.game_class.clone();
    let game = &mut sim.game;
    let here = game.host.map_name.borrow().clone();
    let vm = &mut game.world.vm;
    let mut class = |path: &str| path.split_once('.').and_then(|(p, c)| vm.find_class(p, c).ok());
    let games = [running.as_str(), WEEK, LONG_WEEK].map(|n| (n, class(n)));
    let weeks: Vec<(&str, Vec<String>)> = games.into_iter().map(|(n, c)| (n, days(vm, c))).collect();
    let files = &game.world.files;
    let installed = |map: &str| files.path(&stem(map)).is_some();
    let mut rows = Vec::new();
    for (i, name) in p2save::DAY_NAMES.into_iter().enumerate() {
        // The game that is running, if its week has the day (a weekend's own first day is no Monday).
        let start = weeks.iter().filter(|w| w.1.len() >= 5).find_map(|(g, d)| d.get(i).filter(|m| installed(m)).map(|m| (*g, m.as_str())));
        let start = start.or_else(|| (i < 5 && installed(DAY_MAP)).then_some((WEEK, DAY_MAP)));
        if let Some((g, map)) = start {
            rows.push(Row { name: name.into(), about: "From its start, with nothing".into(), go: Go::Day(day_url(map, i, g)), here: false });
        }
    }
    if weeks.iter().all(|w| w.1.len() < 5) {
        let found: Vec<String> = weeks.iter().map(|(g, d)| format!("{g}: {}", d.join(" "))).collect();
        report(&format!("levels: no week of days in this game; please send this line back: {}", found.join(", ")));
    }
    let cfg = &game.world.cfg;
    let no_level = [stem(&cfg.startup_map), stem(&cfg.entry_map)];
    let is_map = |p: &&std::path::PathBuf| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(&cfg.map_ext));
    let mut maps: Vec<String> = files.files.values().filter(is_map).filter_map(|p| p.file_stem()?.to_str().map(str::to_string)).collect();
    maps.retain(|m| !no_level.contains(&stem(m)) && !VERSUS.iter().any(|v| m.to_ascii_lowercase().starts_with(v)));
    maps.sort_by_key(|m| sort_key(m));
    rows.extend(maps.into_iter().map(|m| Row { name: readable(&m), here: stem(&here) == stem(&m), about: m.clone(), go: Go::Map(m) }));
    rows
}

/// "suburbs-3" of "Suburbs-3.fuk#pod1a?SetDay=2".
fn stem(map: &str) -> String {
    let (map, _) = split_url(map);
    let map = map.split('#').next().unwrap_or_default();
    std::path::Path::new(map).file_stem().and_then(|s| s.to_str()).unwrap_or(map).to_ascii_lowercase()
}

/// Where each of a GameInfo's days starts.
fn days(vm: &Vm, class: Option<ClassId>) -> Vec<String> {
    let Some(class) = class else { return Vec::new() };
    let Some(Value::Array(days)) = vm.default_value(class, "Days") else { return Vec::new() };
    let text = |v: Option<&Value>| v.and_then(|v| if let Value::Str(s) = v { Some(s.trim().to_string()) } else { None }).filter(|s| !s.is_empty());
    let start = |i: usize, day: &Value| {
        let own = day.as_obj().filter(|&d| d < vm.objects.len()).and_then(|d| text(vm.get_prop(d, "StartDayURL")));
        own.or_else(|| text(vm.default_value(class, if i == 0 { "StartFirstDayURL" } else { "StartNextDayURL" }))).unwrap_or_else(|| DAY_MAP.into())
    };
    days.iter().enumerate().map(|(i, d)| start(i, d)).collect()
}

/// `start` with the game it is for and the day (from 0), which counts from 1 there.
fn day_url(start: &str, day: usize, game: &str) -> String {
    let (map, options) = split_url(start);
    let keep = options.split('?').filter(|o| !o.is_empty() && !o.to_ascii_lowercase().starts_with("setday=")).map(|o| format!("?{o}")).collect::<String>();
    let game = if url_option(&options, "Game").is_some() { String::new() } else { format!("?Game={game}") };
    format!("{map}{keep}{game}?SetDay={}", day + 1)
}

/// "Suburbs 3" of "suburbs-3", "Home At Night" of "HomeAtNight".
fn readable(map: &str) -> String {
    let mut out = String::new();
    let mut last = ' ';
    for c in map.chars() {
        let c = if matches!(c, '-' | '_' | ' ') { ' ' } else { c };
        let new_word = last.is_lowercase() && c.is_uppercase() || last.is_alphabetic() && c.is_ascii_digit();
        if c == ' ' && last == ' ' {
            continue;
        }
        if new_word {
            out.push(' ');
        }
        if new_word || last == ' ' { out.extend(c.to_uppercase()) } else { out.push(c) }
        last = c;
    }
    out.trim_end().to_string()
}

/// By name, but with numbers in their order.
fn sort_key(map: &str) -> Vec<(u64, String)> {
    let mut key: Vec<(u64, String)> = vec![(0, String::new())];
    for c in map.to_lowercase().chars() {
        let digit = c.to_digit(10).map(u64::from);
        match (digit, key.last_mut()) {
            // (a number starts a part of its own, and what follows it is that part's text)
            (Some(d), Some((n, t))) if t.is_empty() && *n > 0 => *n = n.saturating_mul(10).saturating_add(d),
            (Some(d), _) => key.push((d + 1, String::new())),
            (None, Some((_, t))) => t.push(c),
            _ => {}
        }
    }
    key
}

// --- Drawing -----------------------------------------------------------------------------------

#[derive(Component)]
pub(crate) struct LevelsRoot;
/// The rows, moved as they scroll.
#[derive(Component)]
pub(crate) struct LevelsList;
/// The bar at the side that shows where in the list this is.
#[derive(Component)]
pub(crate) struct LevelsBar;
#[derive(Component)]
pub(crate) struct LevelsRow(usize);

const PANEL: Color = Color::srgba(0.07, 0.03, 0.03, 0.94);
const EDGE: Color = Color::srgb(0.58, 0.12, 0.09);
const RED: Color = Color::srgb(0.93, 0.33, 0.16);
const GOLD: Color = Color::srgb(1.0, 0.85, 0.3);
const GREY: Color = Color::srgb(0.68, 0.64, 0.62);

pub(crate) fn levels_system(
    mut commands: Commands,
    ctl: Res<TouchCtl>,
    roots: Query<Entity, With<LevelsRoot>>,
    mut lists: Query<&mut Node, (With<LevelsList>, Without<LevelsBar>)>,
    mut bars: Query<&mut Node, (With<LevelsBar>, Without<LevelsList>)>,
    mut boxes: Query<(&LevelsRow, &mut BackgroundColor)>,
    mut drawn: Local<Option<(u32, Screen)>>,
) {
    let open = ctl.levels.open.as_ref();
    let now = open.map(|o| (o.serial, ctl.screen));
    let s = &ctl.screen;
    let vmin = |pt: f32| Val::VMin(pt / s.min_side() * 100.0);
    // The bar's top and height.
    let bar = |o: &Open| {
        let (window, most) = (o.panel.window(), o.panel.most(o.rows.len()));
        let h = window * window / (window + most);
        (if most > 0.0 { o.scroll / most * (window - h) } else { 0.0 }, h)
    };
    if *drawn == now && roots.is_empty() == now.is_none() {
        let Some(o) = open else { return };
        for mut n in &mut lists {
            let top = vmin(-o.scroll);
            if n.top != top {
                n.top = top;
            }
        }
        for mut n in &mut bars {
            let top = vmin(bar(o).0);
            if n.top != top {
                n.top = top;
            }
        }
        let on = o.grip.as_ref().and_then(|g| g.row);
        for (row, mut fill) in &mut boxes {
            fill.set_if_neq(BackgroundColor(fill_of(on == Some(row.0), o.rows.get(row.0).is_some_and(|r| r.here))));
        }
        return;
    }
    for e in &roots {
        commands.entity(e).despawn();
    }
    *drawn = now;
    let Some(o) = open else { return };
    let m = o.panel;
    let at = |x: f32, y: f32, w: f32, h: f32, r: f32| Node {
        position_type: PositionType::Absolute,
        left: vmin(x),
        top: vmin(y),
        width: vmin(w),
        height: vmin(h),
        align_items: AlignItems::Center,
        border_radius: BorderRadius::all(vmin(r)),
        ..default()
    };
    let text = |t: &str, size: f32, colour: Color| (Text::new(t), TextFont { font_size: bevy::text::FontSize::Px(size), ..default() }, TextColor(colour));
    let root = Node { position_type: PositionType::Absolute, width: Val::Percent(100.0), height: Val::Percent(100.0), ..default() };
    commands.spawn((LevelsRoot, GlobalZIndex(1500), root, BackgroundColor(Color::BLACK.with_alpha(0.35)))).with_children(|p| {
        let mut back = at(m.x, m.y, m.w, m.h, 14.0);
        back.border = UiRect::all(Val::Px(1.5));
        p.spawn((back, BackgroundColor(PANEL), BorderColor::all(EDGE)));
        let mut title = at(m.x, m.y, m.w, TITLE, 0.0);
        title.justify_content = JustifyContent::Center;
        p.spawn(title).with_child(text("GO TO A DAY OR LEVEL", 14.0, RED));
        let mut close = at(m.x + m.w - 46.0, m.y + 4.0, 36.0, 36.0, 18.0);
        close.justify_content = JustifyContent::Center;
        p.spawn((close, BackgroundColor(Color::WHITE.with_alpha(0.1)))).with_child(text("X", 15.0, Color::WHITE));
        let mut window = at(m.x + PAD, m.y + TITLE, m.w - 2.0 * PAD, m.window(), 0.0);
        window.overflow = Overflow::clip();
        p.spawn(window).with_children(|p| {
            p.spawn((LevelsList, at(0.0, -o.scroll, m.w - 2.0 * PAD, o.rows.len().div_ceil(2) as f32 * ROW, 0.0))).with_children(|p| {
                for (i, r) in o.rows.iter().enumerate() {
                    let (x, y, w, h) = m.row(i);
                    let mut row = at(x, y, w, h, 9.0);
                    row.flex_direction = FlexDirection::Column;
                    row.align_items = AlignItems::FlexStart;
                    row.justify_content = JustifyContent::Center;
                    row.padding = UiRect::horizontal(vmin(10.0));
                    row.overflow = Overflow::clip();
                    p.spawn((LevelsRow(i), row, BackgroundColor(fill_of(false, r.here)))).with_children(|p| {
                        let day = matches!(r.go, Go::Day(_));
                        p.spawn(text(&r.name, 13.0, if day || r.here { GOLD } else { Color::WHITE }));
                        p.spawn(text(if r.here { "You are here" } else { &r.about }, 7.5, GREY));
                    });
                }
            });
        });
        if m.most(o.rows.len()) > 0.0 {
            let (top, h) = bar(o);
            p.spawn(at(m.x + m.w - 5.5, m.y + TITLE, 3.0, m.window(), 0.0)).with_children(|p| {
                p.spawn((LevelsBar, at(0.0, top, 3.0, h, 1.5), BackgroundColor(Color::WHITE.with_alpha(0.35))));
            });
        }
    });
}

fn fill_of(finger: bool, here: bool) -> Color {
    match (finger, here) {
        (true, _) => GOLD.with_alpha(0.35),
        (_, true) => GOLD.with_alpha(0.2),
        _ => Color::WHITE.with_alpha(0.07),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::touch::TouchPhase::{self, Ended, Moved, Started};
    use bevy::input::touch::{TouchInput, touch_screen_input_system};

    const SMALL: Screen = Screen { w: 667.0, h: 375.0, left: 0.0, right: 0.0, top: 0.0, bottom: 0.0 };

    struct Rig {
        app: App,
        levels: Levels,
    }

    impl Rig {
        fn new(rows: usize) -> Rig {
            let mut app = App::new();
            app.init_resource::<Touches>().add_message::<TouchInput>().add_systems(Update, touch_screen_input_system);
            let mut levels = Levels::default();
            let row = |i: usize| Row { name: format!("Row {i}"), about: String::new(), go: Go::Map(format!("m{i}")), here: false };
            levels.show((0..rows).map(row).collect(), &SMALL);
            Rig { app, levels }
        }

        fn step(&mut self, touches: &[(TouchPhase, Vec2)]) {
            for &(phase, position) in touches {
                self.app.world_mut().write_message(TouchInput { phase, position, window: Entity::PLACEHOLDER, force: None, id: 1 });
            }
            self.app.update();
            self.levels.touch(self.app.world().resource::<Touches>(), 1.0 / 60.0);
        }

        fn scroll(&self) -> f32 {
            self.levels.open.as_ref().unwrap().scroll
        }

        /// The middle of a row as it is scrolled now.
        fn at(&self, i: usize) -> Vec2 {
            let o = self.levels.open.as_ref().unwrap();
            let (x, y, w, h) = o.panel.row(i);
            Vec2::new(o.panel.x + PAD + x + w * 0.5, o.panel.y + TITLE + y - o.scroll + h * 0.5)
        }
    }

    #[test]
    fn the_list_is_on_the_screen() {
        for s in [SMALL, Screen { w: 852.0, h: 393.0, left: 59.0, right: 59.0, top: 0.0, bottom: 21.0 }, Screen { w: 1180.0, h: 820.0, left: 0.0, right: 0.0, top: 0.0, bottom: 20.0 }] {
            let m = Panel::new(&s);
            assert!(m.x >= s.left && m.x + m.w <= s.w - s.right && m.y >= s.top && m.y + m.h <= s.h - s.bottom, "{m:?} on {s:?}");
            assert!(m.window() > 5.0 * ROW);
            for i in 0..8 {
                let r = m.row(i);
                assert_eq!(m.row_at(Vec2::new(m.x + PAD + r.0 + r.2 * 0.5, m.y + TITLE + r.1 + r.3 * 0.5), 0.0, 8), Some(i));
            }
            // The last row can be scrolled to whole.
            let last = m.row(40);
            assert!(last.1 + last.3 - m.most(41) <= m.window() + 0.01);
            assert_eq!(m.most(3), 0.0);
        }
    }

    #[test]
    fn a_tap_picks_and_a_drag_scrolls() {
        let mut r = Rig::new(60);
        let p = r.at(8);
        r.step(&[(Started, p)]);
        r.step(&[(Moved, p - Vec2::Y * 60.0)]);
        r.step(&[(Moved, p - Vec2::Y * 120.0)]);
        assert_eq!(r.scroll(), 120.0);
        // Held still, then lifted: it stays there.
        for _ in 0..30 {
            r.step(&[]);
        }
        r.step(&[(Ended, p - Vec2::Y * 120.0)]);
        for _ in 0..30 {
            r.step(&[]);
        }
        assert!((r.scroll() - 120.0).abs() < 1.0 && r.levels.picked.is_none(), "{}", r.scroll());
        let p = r.at(9);
        r.step(&[(Started, p)]);
        assert!(r.levels.is_open(), "acts on lifting");
        r.step(&[(Ended, p + Vec2::X * 3.0)]);
        assert_eq!(r.levels.picked.take().unwrap().name, "Row 9");
        assert!(!r.levels.is_open());
    }

    #[test]
    fn a_flick_rolls_on_and_a_touch_stops_it() {
        let mut r = Rig::new(100);
        let p = r.at(8);
        r.step(&[(Started, p)]);
        for i in 1..5 {
            r.step(&[(Moved, p - Vec2::Y * 30.0 * i as f32)]);
        }
        r.step(&[(Ended, p - Vec2::Y * 120.0)]);
        let from = r.scroll();
        for _ in 0..5 {
            r.step(&[]);
        }
        assert!(r.scroll() > from + 50.0);
        r.step(&[(Started, p)]);
        let at = r.scroll();
        r.step(&[(Ended, p)]);
        r.step(&[]);
        assert!(r.scroll() == at && r.levels.is_open() && r.levels.picked.is_none(), "stopping it picks nothing");
        // It ends at the end.
        for _ in 0..40 {
            r.step(&[(Started, p)]);
            r.step(&[(Moved, p - Vec2::Y * 150.0)]);
            r.step(&[(Ended, p - Vec2::Y * 150.0)]);
        }
        assert_eq!(r.scroll(), r.levels.open.as_ref().unwrap().panel.most(100));
    }

    #[test]
    fn x_and_a_touch_beside_it_close_it() {
        for x_button in [true, false] {
            let mut r = Rig::new(10);
            let m = r.levels.open.as_ref().unwrap().panel;
            let p = if x_button { Vec2::new(m.x + m.w - 20.0, m.y + 20.0) } else { Vec2::new(m.x - 10.0, 200.0) };
            r.step(&[(Started, p)]);
            assert!(!r.levels.is_open() && r.levels.picked.is_none());
        }
    }

    #[test]
    fn a_day_goes_by_the_games_own_number() {
        assert_eq!(day_url("suburbs-3", 0, WEEK), "suburbs-3?Game=GameTypes.GameSinglePlayer?SetDay=1");
        assert_eq!(day_url("Suburbs-3#start?Game=A.B?SetDay=9?X", 4, WEEK), "Suburbs-3#start?Game=A.B?X?SetDay=5");
        assert_eq!(stem("Suburbs-3.fuk#pod1a?SetDay=2"), "suburbs-3");
    }

    #[test]
    fn maps_have_readable_names_in_order() {
        for (map, name) in [("suburbs-3", "Suburbs 3"), ("Greenbelt1", "Greenbelt 1"), ("HomeAtNight", "Home At Night"), ("police", "Police"), ("AW_tora-bora", "AW Tora Bora")] {
            assert_eq!(readable(map), name);
        }
        let mut v = ["suburbs-10", "Suburbs-2", "suburbs", "Mall", "suburbs-2b"];
        v.sort_by_key(|m| sort_key(m));
        assert_eq!(v, ["Mall", "suburbs", "Suburbs-2", "suburbs-2b", "suburbs-10"]);
    }
}
