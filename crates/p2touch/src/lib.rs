//! Touch controls layout for Postal 2, without Bevy, so it can be tested with `cargo test -p p2touch`.
//!
//! Follows the touch standard of the Half-Life, DOOM 3 and Jedi Knight iOS ports: the move stick
//! appears where the left thumb lands and walks, or runs once pushed onto the run marker above it;
//! a drag anywhere else looks; FIRE sits bottom right with an arc of buttons round it; small
//! buttons in a row along the top; MENU held opens a tray. Distances are in points.
//!
//! Layout file (one entry per line, `#` for comments), written once something is changed:
//! ```text
//! look   <sensitivity>
//! run    <always run 0|1>
//! fps    <frame rate shown 0|1>
//! button <action> <x> <y> <size> <opacity> <visible 0|1>
//! ```
//! `x`/`y` are the centre (0..1 of the width/height), `size` the diameter as a fraction of the
//! screen's short side, `opacity` 0 to 1.

use std::fmt::Write as _;

/// The stick shows up for a thumb landing in this left part of the screen.
pub const STICK_ZONE: f32 = 0.42;
pub const STICK_RADIUS: f32 = 60.0;
pub const STICK_KNOB: f32 = 24.0;
pub const STICK_DEADZONE: f32 = 0.30;
/// The run marker: its radius, how far above the stick's centre it is, and how far up (and within
/// how many degrees of straight up) the thumb must be to start and to keep running.
pub const RUN_R: f32 = 15.0;
pub const RUN_DIST: f32 = 100.0;
pub const RUN_MIN_DIST: f32 = 76.0;
const RUN_ON: f32 = 70.0;
const RUN_OFF: f32 = 60.0;
const RUN_CONE: f32 = 30.0;
const RUN_CONE_OFF: f32 = 40.0;
/// A button takes touches this far outside its edge.
pub const TOUCH_SLOP: f32 = 6.0;
/// Untouched buttons are this strong.
pub const IDLE_ALPHA: f32 = 0.65;
pub const TOP_R: f32 = 22.0;
const TOP_STEP: f32 = 50.0;
const MARGIN: f32 = 8.0;
const FIRE_R: f32 = 42.0;
const FIRE_X: f32 = 76.0;
const FIRE_Y: f32 = 58.0;
const FIRE_EDGE: f32 = 16.0;
const ARC_R: f32 = 115.0;
const ARC_BUTTON_R: f32 = 30.0;
const OUTER_ARC_R: f32 = 180.0;
const OUTER_BUTTON_R: f32 = 28.0;
/// Half height of the screen's middle band, where the Dynamic Island is.
const ISLAND_BAND: f32 = 70.0;
/// Least gap between two buttons after a drop in the editor.
const GAP: f32 = 4.0;
/// LOOK's steps (a tap goes to the next one).
const LOOK_STEPS: [f32; 8] = [0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 2.5, 3.0];

/// What a button does. The names are the ones in the layout file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Fire,
    AltFire,
    Reload,
    Jump,
    Crouch,
    Use,
    Pause,
    Holster,
    Kick,
    NextWeapon,
    PrevWeapon,
    Map,
    QuickSave,
    QuickLoad,
    InvNext,
    UseItem,
    Zipper,
    QuickHealth,
    Run,
    Look,
    Fps,
    Edit,
    Cheats,
}

impl Action {
    pub const ALL: [Action; 23] = [
        Action::Fire,
        Action::AltFire,
        Action::Reload,
        Action::Jump,
        Action::Crouch,
        Action::Use,
        Action::Pause,
        Action::Holster,
        Action::Kick,
        Action::NextWeapon,
        Action::PrevWeapon,
        Action::Map,
        Action::QuickSave,
        Action::QuickLoad,
        Action::InvNext,
        Action::UseItem,
        Action::Zipper,
        Action::QuickHealth,
        Action::Run,
        Action::Look,
        Action::Fps,
        Action::Edit,
        Action::Cheats,
    ];

    /// MENU's tray, left to right (the last one is under MENU).
    pub const TRAY: [Action; 5] = [Action::Cheats, Action::Edit, Action::Fps, Action::Look, Action::Run];

    /// The buttons that are the game's own icons (weapon, item, health), top to bottom.
    pub const ICONS: [Action; 3] = [Action::NextWeapon, Action::UseItem, Action::QuickHealth];

    /// What holding it does, where that is another action (the weapon icon's opens the wheel).
    pub fn held(self) -> Action {
        match self {
            Action::UseItem => Action::InvNext,
            a => a,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Action::Fire => "fire",
            Action::AltFire => "alt_fire",
            Action::Reload => "reload",
            Action::Jump => "jump",
            Action::Crouch => "crouch",
            Action::Use => "use",
            Action::Pause => "pause",
            Action::Holster => "holster",
            Action::Kick => "kick",
            Action::NextWeapon => "next_weapon",
            Action::PrevWeapon => "prev_weapon",
            Action::Map => "map",
            Action::QuickSave => "quick_save",
            Action::QuickLoad => "quick_load",
            Action::InvNext => "inv_next",
            Action::UseItem => "use_item",
            Action::Zipper => "zipper",
            Action::QuickHealth => "quick_health",
            Action::Run => "run",
            Action::Look => "look",
            Action::Fps => "fps",
            Action::Edit => "edit",
            Action::Cheats => "cheats",
        }
    }

    /// The text on the button.
    pub fn label(self) -> &'static str {
        match self {
            Action::Fire => "FIRE",
            Action::AltFire => "ALT",
            Action::Reload => "RELOAD",
            Action::Jump => "JUMP",
            Action::Crouch => "CROUCH",
            Action::Use => "USE",
            Action::Pause => "MENU",
            Action::Holster => "HOLSTER",
            Action::Kick => "KICK",
            Action::NextWeapon => "WEAPON",
            Action::PrevWeapon => "PREV\nWPN",
            Action::Map => "MAP",
            Action::QuickSave => "SAVE",
            Action::QuickLoad => "LOAD",
            Action::InvNext => "NEXT\nITEM",
            Action::UseItem => "ITEM",
            Action::Zipper => "ZIPPER",
            Action::QuickHealth => "HEAL",
            Action::Run => "RUN",
            Action::Look => "LOOK",
            Action::Fps => "FPS",
            Action::Edit => "EDIT",
            Action::Cheats => "CHEAT",
        }
    }

    /// The game's own `exec` names (the first one bound to a key wins; if none is, the first one is
    /// run directly). None for the overlay's own buttons.
    pub fn commands(self) -> &'static [&'static str] {
        match self {
            Action::Fire => &["Fire"],
            Action::AltFire => &["AltFire"],
            Action::Reload => &["Reload"],
            Action::Jump => &["Jump"],
            Action::Crouch => &["Duck"],
            Action::Use => &["Use"],
            Action::Pause | Action::Cheats | Action::Edit | Action::Fps | Action::Run | Action::Look => &[],
            Action::Holster => &["ToggleToHands", "SwitchToHands"],
            Action::Kick => &["DoKick", "Kick"],
            Action::NextWeapon => &["NextWeapon"],
            Action::PrevWeapon => &["PrevWeapon"],
            Action::Map => &["QuickUseMap", "UseMap"],
            Action::QuickSave => &["QuickSave"],
            Action::QuickLoad => &["QuickLoad"],
            Action::InvNext => &["InventoryNext", "NextItem"],
            Action::UseItem => &["InventoryActivate", "ActivateInventoryItem"],
            Action::Zipper => &["UseZipper"],
            Action::QuickHealth => &["QuickHealth"],
        }
    }

    /// Held for as long as the finger is down (the rest are single taps).
    pub fn is_hold(self) -> bool {
        matches!(self, Action::Fire | Action::AltFire | Action::Crouch | Action::Jump)
    }

    /// A drag that starts on it also looks round, so aiming goes on while firing.
    pub fn looks(self) -> bool {
        matches!(self, Action::Fire | Action::AltFire | Action::Crouch | Action::Jump | Action::Kick | Action::Reload | Action::Zipper)
    }

    /// Seconds to hold it for its second use: the weapon and item icons (`held`), SAVE and LOAD's quick save and load (a tap opens the
    /// game's own page), and MENU's tray.
    pub fn hold_secs(self) -> Option<f32> {
        match self {
            Action::QuickSave | Action::QuickLoad | Action::NextWeapon | Action::UseItem => Some(0.3),
            Action::Pause => Some(0.45),
            _ => None,
        }
    }

    /// What to call the control for a game command in the game's own hints ("press ... to ...").
    pub fn label_for(command: &str) -> Option<String> {
        let a = Action::ALL.iter().find(|a| a.commands().iter().any(|c| c.eq_ignore_ascii_case(command.trim())))?;
        Some(match a {
            Action::NextWeapon | Action::PrevWeapon => "WEAPON ICON".into(),
            Action::UseItem => "ITEM ICON".into(),
            Action::InvNext => "ITEM ICON (HOLD)".into(),
            Action::QuickHealth => "HEART".into(),
            _ => a.label().replace('\n', " "),
        })
    }

    pub fn parse(s: &str) -> Option<Action> {
        Action::ALL.iter().copied().find(|a| a.name() == s)
    }
}

/// The screen in points, and its safe area's insets.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Screen {
    pub w: f32,
    pub h: f32,
    pub left: f32,
    pub right: f32,
    pub top: f32,
    pub bottom: f32,
}

impl Screen {
    pub fn min_side(&self) -> f32 {
        self.w.min(self.h).max(1.0)
    }

    /// Height of the top row's centre.
    pub fn top_row(&self) -> f32 {
        self.top + MARGIN + TOP_R
    }

    /// Left edge of the column of icons the game draws at the right (weapon, item, health): at
    /// 0.783 of the width on a 956 x 440 screen, which is also where a 4:3 picture would end.
    pub fn icons_left(&self) -> f32 {
        (self.w * 0.783).min(self.w * 0.5 + self.h * 2.0 / 3.0 - 27.0)
    }

    /// Centre and radius of the ring round one of the icons the game draws (`Action::ICONS`), as
    /// measured on a 956 x 440 screen; they grow with the height.
    pub fn icon(&self, a: Action) -> Option<(f32, f32, f32)> {
        let i = Action::ICONS.iter().position(|i| *i == a)?;
        let k = self.h / 440.0;
        Some((self.icons_left() + 30.0 * k, [55.0, 117.0, 188.0][i] * k, 28.0 * k))
    }

    /// Whether the button is still round its icon, which then says what it is.
    pub fn on_icon(&self, b: &Button) -> bool {
        self.icon(b.action).is_some_and(|(x, y, r)| (b.x * self.w - x).hypot(b.y * self.h - y) < r * 0.5)
    }

    /// Bottom of the top row's buttons: the game's text at the top goes under it.
    pub fn row_bottom(&self) -> f32 {
        self.top_row() + TOP_R + GAP
    }

    /// Centre of the `i`-th button of MENU's tray (radius `TOP_R`).
    pub fn tray(&self, i: usize) -> (f32, f32) {
        let back = (Action::TRAY.len() - 1 - i) as f32;
        (self.w - self.right - MARGIN - TOP_R - back * TOP_STEP, self.top_row() + TOP_STEP + 6.0)
    }

    pub fn tray_hit(&self, x: f32, y: f32) -> Option<Action> {
        // The buttons' touch areas meet, so the whole backing belongs to its nearest button.
        let (i, d) = (0..Action::TRAY.len())
            .map(|i| {
                let c = self.tray(i);
                (i, (x - c.0).hypot(y - c.1))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        (d <= TOP_R + TOUCH_SLOP).then_some(Action::TRAY[i])
    }

    /// Whether a button there is clear of the screen's edges, corners, island and home bar.
    fn fits(&self, x: f32, y: f32, r: f32) -> bool {
        let top = self.top + MARGIN;
        if y - r < top - 0.5 || y + r > self.h - self.bottom - MARGIN + 0.5 {
            return false;
        }
        let (l, rt) = if (y - self.h * 0.5).abs() < ISLAND_BAND + r {
            (self.left, self.right)
        } else if y - r < top + 30.0 {
            (self.left + MARGIN, self.right + MARGIN)
        } else {
            (FIRE_EDGE, FIRE_EDGE)
        };
        x - r >= l - 0.5 && x + r <= self.w - rt + 0.5
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Button {
    pub action: Action,
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub opacity: f32,
    pub visible: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    /// Multiplies the look drag.
    pub look_sensitivity: f32,
    /// The stick always runs (no run marker).
    pub always_run: bool,
    /// The frame rate is shown.
    pub fps: bool,
    pub buttons: Vec<Button>,
}

fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

impl Default for Layout {
    /// For a 6.1" iPhone in landscape; the game uses `standard` with the real screen.
    fn default() -> Self {
        Layout::standard(&Screen { w: 852.0, h: 393.0, left: 59.0, right: 59.0, top: 0.0, bottom: 21.0 })
    }
}

/// First line of the file. Files of another version are ignored (their layout was a different one),
/// but for the settings of v5 and v6, which are the same.
pub const LAYOUT_HEADER: &str = "# Postal 2 touch layout v7";
const OLD_HEADERS: [&str; 2] = ["# Postal 2 touch layout v5", "# Postal 2 touch layout v6"];

impl Layout {
    /// The normal layout on this screen.
    pub fn standard(s: &Screen) -> Layout {
        let left = s.left + MARGIN;
        let right = s.w - s.right - MARGIN;
        let bottom = s.h - s.bottom - MARGIN;
        let (fx, fy) = (right - FIRE_X + MARGIN, bottom - FIRE_Y + MARGIN);
        let arc = |deg: f32, dist: f32| (fx + dist * deg.to_radians().cos(), fy - dist * deg.to_radians().sin());
        let mut cluster = [
            (Action::Fire, (fx, fy), FIRE_R),
            (Action::Crouch, arc(180.0, ARC_R), ARC_BUTTON_R),
            (Action::Kick, arc(135.0, ARC_R), ARC_BUTTON_R),
            (Action::Jump, arc(90.0, ARC_R), ARC_BUTTON_R),
            // (not above KICK: the game's own weapon, item and health icons are there)
            (Action::AltFire, arc(180.0, OUTER_ARC_R), OUTER_BUTTON_R),
            (Action::Zipper, arc(158.0, OUTER_ARC_R), OUTER_BUTTON_R),
        ];
        // The whole cluster as far right as it goes: FIRE near the edge, but nothing level with
        // the Dynamic Island outside the safe area.
        let mut dx = s.w - FIRE_EDGE - FIRE_R - fx;
        for (_, c, r) in &cluster {
            if (c.1 - s.h * 0.5).abs() < ISLAND_BAND + r {
                dx = dx.min(s.w - s.right - (c.0 + r));
            }
        }
        for (_, c, _) in &mut cluster {
            c.0 += dx.max(0.0);
        }
        let row = s.top_row();
        let from_left = |i: f32| (left + TOP_R + i * TOP_STEP, row);
        let mid = s.w * 0.5;
        // SAVE and LOAD left of the game's icon column, MENU right of it.
        let icons = s.icons_left() - GAP - TOP_R;
        let top = [
            (Action::Map, from_left(0.0), true),
            (Action::Holster, from_left(1.0), true),
            (Action::QuickSave, (icons - TOP_STEP, row), true),
            (Action::QuickLoad, (icons, row), true),
            (Action::Pause, (right - TOP_R, row), true),
            // Not needed in Postal 2 as shipped; the editor can show them.
            (Action::Reload, (mid - 25.0, bottom - TOP_R), false),
            (Action::Use, (mid + 25.0, bottom - TOP_R), false),
            // The weapon wheel and the item icon, held, do for these.
            (Action::PrevWeapon, (mid - 75.0, bottom - TOP_R), false),
            (Action::InvNext, (mid + 75.0, bottom - TOP_R), false),
        ];
        let button = |action, c: (f32, f32), r: f32, visible| Button {
            action,
            x: c.0 / s.w.max(1.0),
            y: c.1 / s.h.max(1.0),
            size: 2.0 * r / s.min_side(),
            opacity: 1.0,
            visible,
        };
        let mut buttons: Vec<Button> = cluster.iter().map(|&(a, c, r)| button(a, c, r, true)).collect();
        // The icons can't move, so on a small screen their rings shrink to stay off the cluster.
        buttons.extend(Action::ICONS.iter().filter_map(|&a| {
            let (x, y, r) = s.icon(a)?;
            let room = cluster.iter().map(|(_, c, cr)| (c.0 - x).hypot(c.1 - y) - cr - GAP - 0.1).fold(r, f32::min);
            Some(button(a, (x, y), room, true))
        }));
        buttons.extend(top.iter().map(|&(a, c, v)| button(a, c, TOP_R, v)));
        Layout { look_sensitivity: 1.0, always_run: false, fps: false, buttons }
    }

    pub fn button(&self, action: Action) -> Option<&Button> {
        self.buttons.iter().find(|b| b.action == action)
    }

    pub fn button_mut(&mut self, action: Action) -> Option<&mut Button> {
        self.buttons.iter_mut().find(|b| b.action == action)
    }

    pub fn scale_button(&mut self, action: Action, factor: f32) {
        if let Some(b) = self.button_mut(action) {
            b.size = (b.size * factor).clamp(0.04, 0.5);
        }
    }

    pub fn set_position(&mut self, action: Action, x: f32, y: f32) {
        if let Some(b) = self.button_mut(action) {
            b.x = clamp01(x);
            b.y = clamp01(y);
        }
    }

    pub fn set_visible(&mut self, action: Action, visible: bool) {
        if let Some(b) = self.button_mut(action) {
            b.visible = visible;
        }
    }

    /// The next LOOK step after the current one, round to the first.
    pub fn next_look(&mut self) {
        let now = self.look_sensitivity;
        self.look_sensitivity = LOOK_STEPS.iter().copied().find(|s| *s > now + 0.01).unwrap_or(LOOK_STEPS[0]);
    }

    /// Visible button under a touch (points); the nearest one if several.
    pub fn hit(&self, px: f32, py: f32, w: f32, h: f32) -> Option<Action> {
        self.hit_where(px, py, w, h, |b| b.visible)
    }

    /// The same, hidden buttons too (the editor).
    pub fn hit_any(&self, px: f32, py: f32, w: f32, h: f32) -> Option<Action> {
        self.hit_where(px, py, w, h, |_| true)
    }

    fn hit_where(&self, px: f32, py: f32, w: f32, h: f32, take: impl Fn(&Button) -> bool) -> Option<Action> {
        self.buttons
            .iter()
            .filter(|b| take(b))
            .map(|b| (b, (px - b.x * w).hypot(py - b.y * h)))
            .filter(|(b, d)| *d <= b.size * w.min(h) * 0.5 + TOUCH_SLOP)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(b, _)| b.action)
    }

    /// Moves a dropped (or resized) button the least it takes to be clear of the screen's edges, the
    /// other visible buttons and `avoid` (circles: x, y, radius). Left alone if there is no room.
    pub fn settle(&mut self, action: Action, s: &Screen, avoid: &[(f32, f32, f32)]) {
        let m = s.min_side();
        let Some(b) = self.button(action) else { return };
        let (x0, y0, r) = (b.x * s.w, b.y * s.h, b.size * m * 0.5);
        let mut others: Vec<(f32, f32, f32)> =
            self.buttons.iter().filter(|b| b.visible && b.action != action).map(|b| (b.x * s.w, b.y * s.h, b.size * m * 0.5)).collect();
        others.extend_from_slice(avoid);
        let clear = |x: f32, y: f32| s.fits(x, y, r) && others.iter().all(|o| (x - o.0).hypot(y - o.1) >= r + o.2 + GAP - 0.5);
        for ring in 0..240 {
            let rad = ring as f32 * 2.0;
            let steps = if ring == 0 { 1 } else { (std::f32::consts::PI * rad).ceil() as usize };
            for k in 0..steps {
                let a = std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * k as f32 / steps as f32;
                let (x, y) = (x0 + rad * a.cos(), y0 + rad * a.sin());
                if clear(x, y) {
                    self.set_position(action, x / s.w, y / s.h);
                    return;
                }
            }
        }
    }

    pub fn to_text(&self) -> String {
        let mut out = format!("{LAYOUT_HEADER}\n");
        let _ = writeln!(out, "look {:.3}", self.look_sensitivity);
        let _ = writeln!(out, "run {}", self.always_run as u8);
        let _ = writeln!(out, "fps {}", self.fps as u8);
        for b in &self.buttons {
            let _ = writeln!(out, "button {} {:.4} {:.4} {:.4} {:.2} {}", b.action.name(), b.x, b.y, b.size, b.opacity, b.visible as u8);
        }
        out
    }

    /// The file's text as `from_text` wants it: None for a version it doesn't know.
    pub fn current_text(text: &str) -> Option<String> {
        if text.starts_with(LAYOUT_HEADER) {
            return Some(text.to_string());
        }
        OLD_HEADERS.iter().any(|h| text.starts_with(h)).then(|| text.lines().filter(|l| !l.trim_start().starts_with("button")).collect::<Vec<_>>().join("\n"))
    }

    /// Reads the file over `base`: what it doesn't name stays as there. A bad line is an error with
    /// its line number.
    pub fn from_text(text: &str, base: Layout) -> Result<Layout, String> {
        let mut layout = base;
        for (n, raw) in text.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let at = |msg: &str| format!("line {}: {}", n + 1, msg);
            let parts: Vec<&str> = line.split_whitespace().collect();
            let num = |i: usize| -> Result<f32, String> {
                let v = parts.get(i).ok_or_else(|| at("missing value"))?.parse::<f32>().map_err(|_| at("not a number"))?;
                if v.is_finite() { Ok(v) } else { Err(at("not a number")) }
            };
            let flag = |i: usize| -> Result<bool, String> {
                match parts.get(i).copied() {
                    Some("1") => Ok(true),
                    Some("0") => Ok(false),
                    _ => Err(at("expected 0 or 1")),
                }
            };
            match parts[0] {
                "look" => layout.look_sensitivity = num(1)?.clamp(0.1, 5.0),
                "run" => layout.always_run = flag(1)?,
                "fps" => layout.fps = flag(1)?,
                "button" => {
                    let action = parts.get(1).and_then(|p| Action::parse(p)).ok_or_else(|| at("unknown action"))?;
                    let existing = layout.button_mut(action).ok_or_else(|| at("not a button that moves"))?;
                    *existing = Button {
                        action,
                        x: clamp01(num(2)?),
                        y: clamp01(num(3)?),
                        size: num(4)?.clamp(0.04, 0.5),
                        opacity: num(5)?.clamp(0.2, 1.0),
                        visible: flag(6)?,
                    };
                }
                _ => return Err(at("unknown entry")),
            }
        }
        Ok(layout)
    }
}

// --- The weapon wheel --------------------------------------------------------------------------

/// Its largest radius, the middle's share of it, and how far the slice pointed at pops out.
const WHEEL_R1: f32 = 168.0;
const WHEEL_R0_FRAC: f32 = 0.37;
pub const WHEEL_POP: f32 = 10.0;
/// A slice is this many degrees at most; the gap at the bottom, which cancels, this many at least.
const WHEEL_SLICE_MAX: f32 = 32.0;
const WHEEL_GAP_MIN: f32 = 40.0;
/// A slice stays picked until the thumb points this many degrees past its edge.
const WHEEL_HYST: f32 = 4.0;
/// The wheel takes touches this far outside it.
const WHEEL_SLOP: f32 = 14.0;
/// Sliding this far from the weapon icon opens it; picking starts this far from where the thumb went
/// down, a point that trails at most this far behind it.
pub const WHEEL_OPEN_SLIDE: f32 = 10.0;
pub const WHEEL_DEAD: f32 = 14.0;
pub const WHEEL_LEASH: f32 = 60.0;

/// What a finger on the wheel points at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aim {
    None,
    /// The gap at the bottom, or off the wheel.
    Cancel,
    Slice(usize),
}

/// The wheel of `n` slices in the middle of the screen, clockwise from the bottom left. Angles are
/// in degrees, clockwise from straight up.
#[derive(Debug, Clone, PartialEq)]
pub struct Wheel {
    pub n: usize,
    pub centre: (f32, f32),
    pub r0: f32,
    pub r1: f32,
    /// Each slice's width.
    pub slice: f32,
}

impl Wheel {
    pub fn new(n: usize, s: &Screen) -> Wheel {
        let r1 = WHEEL_R1.min(s.h * 0.5 - WHEEL_POP - MARGIN);
        Wheel { n, centre: (s.w * 0.5, s.h * 0.5), r0: r1 * WHEEL_R0_FRAC, r1, slice: WHEEL_SLICE_MAX.min((360.0 - WHEEL_GAP_MIN) / n.max(1) as f32) }
    }

    /// Where the first slice starts.
    pub fn first_edge(&self) -> f32 {
        180.0 + (360.0 - self.slice * self.n as f32) * 0.5
    }

    /// Middle of slice `i`.
    pub fn angle(&self, i: usize) -> f32 {
        self.first_edge() + self.slice * (i as f32 + 0.5)
    }

    /// The slice at an angle; the one pointed at so far keeps a little beyond its edge.
    pub fn aim(&self, deg: f32, now: Aim) -> Aim {
        let off = |mid: f32| ((deg - mid + 180.0).rem_euclid(360.0) - 180.0).abs();
        let (mid, half) = match now {
            Aim::Slice(i) => (self.angle(i), self.slice * 0.5),
            Aim::Cancel => (180.0, (360.0 - self.slice * self.n as f32) * 0.5),
            Aim::None => (0.0, -1000.0),
        };
        if off(mid) <= half + WHEEL_HYST {
            return now;
        }
        let i = ((deg - self.first_edge()).rem_euclid(360.0) / self.slice) as usize;
        if i < self.n { Aim::Slice(i) } else { Aim::Cancel }
    }

    /// What a finger there is on: nothing in the middle.
    pub fn at(&self, x: f32, y: f32, now: Aim) -> Aim {
        let (dx, dy) = (x - self.centre.0, y - self.centre.1);
        let r = dx.hypot(dy);
        if r < self.r0 {
            Aim::None
        } else if !self.covers(x, y) {
            Aim::Cancel
        } else {
            self.aim(dx.atan2(-dy).to_degrees(), now)
        }
    }

    pub fn covers(&self, x: f32, y: f32) -> bool {
        (x - self.centre.0).hypot(y - self.centre.1) <= self.r1 + WHEEL_POP + WHEEL_SLOP
    }

    /// Centre and size of slice `i`'s picture. Where slices are narrow, every other one is further
    /// in, so they can be larger.
    pub fn icon(&self, i: usize) -> (f32, f32, f32) {
        let chord = |r: f32, slices: f32| 2.0 * r * (self.slice * slices * 0.5).min(90.0).to_radians().sin();
        let thick = self.r1 - self.r0;
        let mid = (self.r0 + self.r1) * 0.5;
        let one = (chord(mid, 1.0) * 0.8).min(thick * 0.5);
        let (r, size) = if one >= 34.0 {
            (mid, one)
        } else {
            let size = (chord(self.r0 + thick * 0.27, 2.0) * 0.8).min(thick * 0.38);
            (if i % 2 == 0 { self.r1 - size * 0.62 } else { self.r0 + size * 0.62 }, size)
        };
        let a = self.angle(i).to_radians();
        (self.centre.0 + r * a.sin(), self.centre.1 - r * a.cos(), size)
    }
}

/// The game's text at the top of the screen, which the top row would cover: which of the boxes drawn
/// (x, y, width, height) belong to it, and how far down to move them. Its later lines come along;
/// what is right of `right` (the icons), or taller than the row, stays.
pub fn text_under_row(boxes: &[(f32, f32, f32, f32)], row_bottom: f32, right: f32) -> (Vec<bool>, f32) {
    let mut moved = vec![false; boxes.len()];
    let can = |b: &(f32, f32, f32, f32)| b.2 > 0.0 && b.3 > 0.0 && b.3 <= row_bottom && b.0 + b.2 * 0.5 < right;
    let mut end = f32::MIN;
    for (m, b) in moved.iter_mut().zip(boxes) {
        if can(b) && b.1 + b.3 * 0.5 < row_bottom {
            *m = true;
            end = end.max(b.1 + b.3);
        }
    }
    loop {
        let before = end;
        for (m, b) in moved.iter_mut().zip(boxes) {
            if !*m && can(b) && b.1 <= before && b.1 + b.3 <= row_bottom * 4.0 {
                *m = true;
                end = end.max(b.1 + b.3);
            }
        }
        if end <= before {
            break;
        }
    }
    let top = moved.iter().zip(boxes).filter(|(m, _)| **m).map(|(_, b)| b.1).fold(f32::MAX, f32::min);
    let dy = if top < row_bottom { row_bottom - top } else { 0.0 };
    (moved, dy)
}

/// How far above a stick started at height `y` the run marker goes, clear of the top row; None if
/// there is no room for it.
pub fn run_marker(y: f32, s: &Screen) -> Option<f32> {
    let room = y - (s.top_row() + TOP_R + RUN_R + 4.0);
    (room >= RUN_MIN_DIST).then(|| room.min(RUN_DIST))
}

/// Whether the thumb, (dx, dy) from the stick's centre (+y down), is on the run marker. Once on, it
/// stays on a little further back and round.
pub fn on_run_marker(dx: f32, dy: f32, running: bool) -> bool {
    let (dist, cone) = if running { (RUN_OFF, RUN_CONE_OFF) } else { (RUN_ON, RUN_CONE) };
    dx.hypot(dy) >= dist && dx.atan2(-dy).to_degrees().abs() <= cone
}

/// The stick's eight ways: (forward, right), each -1, 0 or 1. Within 22.5 degrees of an axis, that
/// axis alone.
pub fn stick_ways(dx: f32, dy: f32) -> (i8, i8) {
    const K: f32 = 0.3827; // sin(22.5)
    let d = dx.hypot(dy);
    if d < STICK_DEADZONE * STICK_RADIUS {
        return (0, 0);
    }
    let way = |v: f32| if v > K * d { 1 } else if v < -K * d { -1 } else { 0 };
    (way(-dy), way(dx))
}

/// Relación de aspecto para la proyección de la cámara (ultrawide sin estirar).
///
/// Se usa la relación real de la pantalla acotada a [4:3, 21:9]: el juego amplía el campo horizontal
/// en vez de deformar la imagen. Por encima de 21:9 se recorta para no exagerar la periferia.
pub fn projection_aspect(screen_w: f32, screen_h: f32) -> f32 {
    if screen_h <= 0.0 || screen_w <= 0.0 {
        return 16.0 / 9.0;
    }
    (screen_w / screen_h).clamp(4.0 / 3.0, 21.0 / 9.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screens() -> Vec<Screen> {
        let s = |w, h, side, bottom| Screen { w, h, left: side, right: side, top: 0.0, bottom };
        vec![
            s(667.0, 375.0, 0.0, 0.0),    // iPhone SE
            s(812.0, 375.0, 50.0, 21.0),  // 13 mini
            s(852.0, 393.0, 59.0, 21.0),  // 15
            s(874.0, 402.0, 62.0, 21.0),  // 16 Pro
            s(956.0, 440.0, 62.0, 21.0),  // 16 Pro Max
            s(1180.0, 820.0, 0.0, 20.0),  // iPad
        ]
    }

    #[test]
    fn standard_is_clear_everywhere() {
        for s in screens() {
            let l = Layout::standard(&s);
            let c: Vec<_> = l.buttons.iter().filter(|b| b.visible).map(|b| (b.action, b.x * s.w, b.y * s.h, b.size * s.min_side() * 0.5)).collect();
            for (i, a) in c.iter().enumerate() {
                assert!(s.fits(a.1, a.2, a.3), "{:?} off the safe area on {s:?}", a.0);
                assert!(a.0 == Action::Pause || a.1 - a.3 > s.w * STICK_ZONE || a.2 < 60.0, "{:?} in the stick's zone on {s:?}", a.0);
                for b in &c[i + 1..] {
                    assert!((a.1 - b.1).hypot(a.2 - b.2) >= a.3 + b.3 + GAP, "{:?} over {:?} on {s:?}", a.0, b.0);
                }
            }
        }
    }

    #[test]
    fn round_trips_through_text() {
        let mut l = Layout::default();
        l.always_run = true;
        l.next_look();
        l.set_position(Action::Fire, 0.5, 0.25);
        l.set_visible(Action::Zipper, false);
        let r = Layout::from_text(&l.to_text(), Layout::default()).expect("parse");
        assert!(r.always_run && r.look_sensitivity == 1.25);
        let f = r.button(Action::Fire).unwrap();
        assert!((f.x - 0.5).abs() < 1e-3 && (f.y - 0.25).abs() < 1e-3);
        assert!(!r.button(Action::Zipper).unwrap().visible);
    }

    #[test]
    fn bad_line_reports_line_number() {
        let err = Layout::from_text("button fire 0.5 0.5 0.1 0.5 1\nbutton nope 0 0 0.1 1 1", Layout::default()).unwrap_err();
        assert!(err.contains("line 2"), "{err}");
        assert!(Layout::from_text("look NaN", Layout::default()).is_err());
    }

    #[test]
    fn hit_finds_visible_buttons_only() {
        let mut l = Layout::default();
        let (w, h) = (852.0, 393.0);
        let f = l.button(Action::Fire).unwrap().clone();
        assert_eq!(l.hit(f.x * w, f.y * h, w, h), Some(Action::Fire));
        assert_eq!(l.hit(f.x * w - FIRE_R - 5.0, f.y * h, w, h), Some(Action::Fire));
        l.set_visible(Action::Fire, false);
        assert_eq!(l.hit(f.x * w, f.y * h, w, h), None);
        assert_eq!(l.hit_any(f.x * w, f.y * h, w, h), Some(Action::Fire));
    }

    #[test]
    fn stick_goes_eight_ways() {
        assert_eq!(stick_ways(10.0, 0.0), (0, 0));
        assert_eq!(stick_ways(0.0, -60.0), (1, 0));
        assert_eq!(stick_ways(10.0, -50.0), (1, 0));
        assert_eq!(stick_ways(40.0, -40.0), (1, 1));
        assert_eq!(stick_ways(-40.0, 40.0), (-1, -1));
        assert_eq!(stick_ways(-60.0, 0.0), (0, -1));
    }

    #[test]
    fn running_starts_on_the_marker_and_sticks() {
        assert!(!on_run_marker(0.0, -65.0, false));
        assert!(on_run_marker(0.0, -72.0, false));
        assert!(on_run_marker(0.0, -65.0, true));
        assert!(!on_run_marker(0.0, -55.0, true));
        assert!(!on_run_marker(0.0, 100.0, false) && !on_run_marker(80.0, 0.0, false));
        let s = screens()[2];
        assert_eq!(run_marker(300.0, &s), Some(RUN_DIST));
        assert_eq!(run_marker(100.0, &s), None);
    }

    #[test]
    fn settle_moves_a_button_off_another() {
        for s in screens() {
            let mut l = Layout::standard(&s);
            let (fx, fy) = { let f = l.button(Action::Fire).unwrap(); (f.x, f.y) };
            l.set_position(Action::Map, fx, fy);
            l.settle(Action::Map, &s, &[]);
            let m = l.button(Action::Map).unwrap();
            let r = m.size * s.min_side() * 0.5;
            assert!(((m.x - fx) * s.w).hypot((m.y - fy) * s.h) >= FIRE_R + r);
            assert!(s.fits(m.x * s.w, m.y * s.h, r));
        }
    }

    #[test]
    fn nothing_covers_the_games_icons() {
        // Measured on a 956 x 440 iPhone: x 748 to 801, down to 229.
        let s = screens()[4];
        assert!((s.icons_left() - 748.0).abs() < 6.0);
        for b in Layout::standard(&s).buttons.iter().filter(|b| b.visible && !s.on_icon(b)) {
            let (x, y, r) = (b.x * s.w, b.y * s.h, b.size * s.min_side() * 0.5);
            let d = (x - x.clamp(748.0, 801.0)).hypot(y - y.clamp(33.0, 229.0));
            assert!(d >= r, "{:?} covers them", b.action);
        }
    }

    #[test]
    fn the_icons_are_buttons() {
        for s in screens() {
            let l = Layout::standard(&s);
            for a in Action::ICONS {
                let (x, y, _) = s.icon(a).unwrap();
                assert_eq!(l.hit(x, y, s.w, s.h), Some(a));
                let b = l.button(a).unwrap();
                assert!(s.on_icon(b) && b.size * s.min_side() >= 40.0, "{a:?} on {s:?}");
            }
            assert!(!s.on_icon(l.button(Action::Map).unwrap()));
        }
        assert_eq!(Action::label_for("PrevWeapon").as_deref(), Some("WEAPON ICON"));
    }

    #[test]
    fn top_text_moves_under_the_row() {
        let boxes = [
            (290.0, 25.0, 380.0, 35.0), // first line
            (290.0, 60.0, 200.0, 35.0), // second, touching the first
            (290.0, 95.0, 200.0, 35.0), // third
            (1570.0, 70.0, 100.0, 60.0), // an icon
            (0.0, 0.0, 2000.0, 921.0),  // a fade over the screen
            (980.0, 440.0, 40.0, 40.0), // the crosshair
        ];
        let (m, dy) = text_under_row(&boxes, 112.0, 1520.0);
        assert_eq!(m, [true, true, true, false, false, false]);
        assert_eq!(dy, 87.0);
        assert_eq!(text_under_row(&boxes[3..], 112.0, 1520.0), (vec![false; 3], 0.0));
    }

    #[test]
    fn older_files_keep_their_settings_only() {
        let t = Layout::current_text("# Postal 2 touch layout v5\nlook 1.5\nrun 1\nbutton fire 0.1 0.1 0.1 1 1").unwrap();
        let l = Layout::from_text(&t, Layout::default()).unwrap();
        assert!(l.always_run && l.look_sensitivity == 1.5 && l.buttons == Layout::default().buttons);
        assert!(Layout::current_text("# Postal 2 touch layout v6\nfps 1").is_some_and(|t| t.contains("fps 1")));
        assert!(Layout::current_text("# Postal 2 touch layout v4").is_none());
        assert_eq!(Action::label_for("toggletohands").as_deref(), Some("HOLSTER"));
    }

    #[test]
    fn wheel_slices_are_where_they_are_drawn() {
        for s in screens() {
            for n in 1..=32 {
                let w = Wheel::new(n, &s);
                assert!(w.centre.1 - w.r1 - WHEEL_POP >= s.top && w.r1 > 150.0);
                let icons: Vec<_> = (0..n).map(|i| w.icon(i)).collect();
                for (i, a) in icons.iter().enumerate() {
                    assert_eq!(w.at(a.0, a.1, Aim::None), Aim::Slice(i), "{n} on {s:?}");
                    let r = (a.0 - w.centre.0).hypot(a.1 - w.centre.1);
                    assert!(r - a.2 * 0.5 >= w.r0 && r + a.2 * 0.5 <= w.r1 && a.2 >= 20.0, "{n} on {s:?}: {a:?}");
                    for b in &icons[i + 1..] {
                        assert!((a.0 - b.0).hypot(a.1 - b.1) >= a.2.min(b.2) * 0.9, "{n} on {s:?}");
                    }
                }
                assert_eq!(w.at(w.centre.0, w.centre.1 + w.r1 - 5.0, Aim::None), Aim::Cancel);
                assert_eq!(w.at(w.centre.0, w.centre.1, Aim::None), Aim::None);
                assert_eq!(w.at(0.0, 0.0, Aim::Slice(0)), Aim::Cancel);
            }
        }
        let w = Wheel::new(10, &screens()[4]);
        assert_eq!(w.aim(w.angle(3) + 19.0, Aim::Slice(3)), Aim::Slice(3));
        assert_eq!(w.aim(w.angle(3) + 19.0, Aim::None), Aim::Slice(4));
        assert!((w.angle(0) - 216.0).abs() < 0.01, "bottom left first");
    }

    #[test]
    fn tray_is_on_the_screen() {
        for s in screens() {
            for (i, a) in Action::TRAY.iter().enumerate() {
                let c = s.tray(i);
                assert!(c.0 - TOP_R >= s.left && c.0 + TOP_R <= s.w - s.right && c.1 - TOP_R > s.top_row() + TOP_R, "{a:?} on {s:?}");
                assert_eq!(s.tray_hit(c.0, c.1), Some(*a));
            }
        }
    }

    #[test]
    fn ultrawide_is_clamped() {
        assert!((projection_aspect(3440.0, 1440.0) - 21.0 / 9.0).abs() < 1e-3);
        assert!((projection_aspect(1600.0, 1200.0) - 4.0 / 3.0).abs() < 1e-3);
    }
}
