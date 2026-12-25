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
//! cheat  <CHEAT shown 0|1>
//! maxfps <most frames a second, 60 or 120>
//! gyro   <off|touch|always> <how far the view turns for a turn of the phone>
//! swap   <stick right, FIRE left 0|1>
//! fade   <strength of all the controls, 0.2 to 1>
//! button <action> <x> <y> <size> <opacity> <visible 0|1>
//! ```
//! `x`/`y` are the centre (0..1 of the width/height), `size` the diameter as a fraction of the
//! screen's short side, `opacity` 0 to 1. The button lines are there once MOVE & SIZE was used.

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
/// The game's icons in the top row, which have no round of their own, and how far apart they are.
const ICON_R: f32 = 24.0;
const ICON_STEP: f32 = 56.0;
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
/// GYRO's steps (a hold goes to the next one): at 1 the view turns as far as the phone.
const GYRO_STEPS: [f32; 4] = [1.0, 1.5, 2.0, 3.0];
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
    /// The controls' strength, and moving and sizing them.
    Buttons,
    /// The tray's switch: CHEAT shown or not.
    Cheats,
    /// CHEAT itself.
    Cheat,
    Gyro,
    Swap,
    Camera,
}

impl Action {
    pub const ALL: [Action; 27] = [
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
        Action::Buttons,
        Action::Cheats,
        Action::Cheat,
        Action::Gyro,
        Action::Swap,
        Action::Camera,
    ];

    /// MENU's tray, left to right (the last one is under MENU).
    pub const TRAY: [Action; 7] = [Action::Buttons, Action::Cheats, Action::Fps, Action::Gyro, Action::Look, Action::Run, Action::Swap];

    /// FIRE and what is around it: the hand SWAP moves to the other side.
    pub const CLUSTER: [Action; 7] = [Action::Fire, Action::AltFire, Action::Jump, Action::Crouch, Action::Kick, Action::Zipper, Action::Holster];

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
            Action::Buttons => "buttons",
            Action::Cheats => "cheats",
            Action::Cheat => "cheat",
            Action::Gyro => "gyro",
            Action::Swap => "swap",
            Action::Camera => "camera",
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
            Action::Buttons => "BUTTONS",
            Action::Cheats | Action::Cheat => "CHEAT",
            Action::Gyro => "GYRO",
            Action::Swap => "SWAP",
            Action::Camera => "CAMERA",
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
            Action::Pause | Action::Cheats | Action::Cheat | Action::Buttons | Action::Fps | Action::Run | Action::Look | Action::Gyro | Action::Swap | Action::Camera => &[],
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

    /// Acts when the finger lifts, so a drag that starts on it can look round instead.
    pub fn acts_on_lift(self) -> bool {
        Action::ICONS.contains(&self) || self == Action::Map
    }

    /// Seconds to hold it for its second use: the weapon and item icons (`held`), SAVE and
    /// LOAD's quick save and load (a tap opens the game's own page), MENU's tray, LOOK's normal speed,
    /// 60 or 120 FPS, GYRO's speed, the main cheat and CAMERA's selfie.
    pub fn hold_secs(self) -> Option<f32> {
        match self {
            Action::QuickSave | Action::QuickLoad | Action::NextWeapon | Action::UseItem => Some(0.3),
            Action::Pause | Action::Look | Action::Fps | Action::Gyro | Action::Buttons => Some(0.45),
            Action::Cheat | Action::Camera => Some(0.5),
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
        self.top + MARGIN + ICON_R
    }

    /// Left edge of the column of icons the game draws at the right (weapon, item, health): at
    /// 0.783 of the width on a 956 x 440 screen, which is also where a 4:3 picture would end.
    pub fn icons_left(&self) -> f32 {
        (self.w * 0.783).min(self.w * 0.5 + self.h * 2.0 / 3.0 - 27.0)
    }

    /// Where the game draws its `i`-th icon (`Action::ICONS`): centre and radius, as measured on a
    /// 956 x 440 screen; they grow with the height.
    fn game_icon(&self, i: usize) -> (f32, f32, f32) {
        let k = self.h / 440.0;
        (self.icons_left() + 30.0 * k, [55.0, 117.0, 188.0][i] * k, 28.0 * k)
    }

    /// Which of its icons something the game drew in this box belongs to: the icon, the blood
    /// behind it or the number under it.
    pub fn icon_of(&self, (x, y, w, h): (f32, f32, f32, f32)) -> Option<usize> {
        let k = self.h / 440.0;
        let (cx, cy) = (x + w * 0.5, y + h * 0.5);
        let near = (cx - self.game_icon(0).0).abs() <= 40.0 * k && w <= 100.0 * k && h <= 100.0 * k;
        let i = [24.0, 101.0, 168.0, 245.0].iter().rposition(|top| cy >= top * k)?;
        if !near || w <= 0.0 || h <= 0.0 || i > 2 {
            return None;
        }
        // Something small is its number, 31 below its middle, or not the icon's at all.
        (!self.is_small(h) || (cy - self.game_icon(i).1 - 31.0 * k).abs() <= 10.0 * k).then_some(i)
    }

    /// Whether something of this height can be a letter of a line of text.
    fn is_small(&self, h: f32) -> bool {
        h < 22.0 * self.h / 440.0
    }

    /// `icon_of` for everything drawn. A line of text that runs through the icons isn't theirs.
    pub fn icons_of(&self, boxes: &[(f32, f32, f32, f32)]) -> Vec<Option<usize>> {
        let k = self.h / 440.0;
        let icons: Vec<_> = boxes.iter().map(|b| self.icon_of(*b)).collect();
        let line = |b: &(f32, f32, f32, f32)| {
            boxes.iter().zip(&icons).any(|(o, i)| i.is_none() && self.is_small(o.3) && (o.1 + o.3 * 0.5 - b.1 - b.3 * 0.5).abs() <= 4.0 * k && (o.0 - b.0).abs() <= 100.0 * k)
        };
        boxes.iter().zip(&icons).map(|(b, i)| i.filter(|_| !self.is_small(b.3) || !line(b))).collect()
    }

    /// Bottom of the top row, the icons' numbers included: the game's text at the top goes under it.
    pub fn row_bottom(&self) -> f32 {
        self.top + MARGIN + ICON_R * 2.45 + GAP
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

impl Button {
    /// For one of the game's icons: how to move what the game drew of it here. A point p goes to
    /// `scale` * p + (dx, dy).
    pub fn icon_move(&self, s: &Screen) -> Option<(f32, f32, f32)> {
        let i = Action::ICONS.iter().position(|a| *a == self.action)?;
        let (x, y, r) = s.game_icon(i);
        let k = self.size * s.min_side() * 0.5 / r;
        Some((k, self.x * s.w - x * k, self.y * s.h - y * k))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    /// Multiplies the look drag.
    pub look_sensitivity: f32,
    /// The stick always runs (no run marker).
    pub always_run: bool,
    /// The frame rate is shown.
    pub fps: bool,
    /// CHEAT is shown.
    pub cheat: bool,
    /// How strong all the controls are drawn.
    pub fade: f32,
    /// Most frames a second: 60 or 120.
    pub max_fps: u32,
    pub gyro: Gyro,
    /// How far the view turns for a turn of the phone.
    pub gyro_speed: f32,
    /// The stick is on the right, FIRE and what is around it on the left.
    pub swap: bool,
    pub buttons: Vec<Button>,
}

fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

/// When turning the phone aims.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gyro {
    Off,
    /// While a finger is on the stick, looks round or holds a button that looks.
    Touch,
    Always,
}

impl Gyro {
    const ALL: [(Gyro, &'static str); 3] = [(Gyro::Off, "off"), (Gyro::Touch, "touch"), (Gyro::Always, "always")];

    pub fn name(self) -> &'static str {
        Gyro::ALL.iter().find(|g| g.0 == self).map_or("off", |g| g.1)
    }
}

impl Default for Layout {
    /// For a 6.1" iPhone in landscape; the game uses `standard` with the real screen.
    fn default() -> Self {
        Layout::standard(&Screen { w: 852.0, h: 393.0, left: 59.0, right: 59.0, top: 0.0, bottom: 21.0 })
    }
}

/// First line of the file. Files of another version are ignored (their layout was a different one),
/// but for the settings of v5 to v7, which are the same.
pub const LAYOUT_HEADER: &str = "# Postal 2 touch layout v8";
const OLD_HEADERS: [&str; 3] = ["# Postal 2 touch layout v5", "# Postal 2 touch layout v6", "# Postal 2 touch layout v7"];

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
            (Action::AltFire, arc(180.0, OUTER_ARC_R), OUTER_BUTTON_R),
            (Action::Zipper, arc(158.0, OUTER_ARC_R), OUTER_BUTTON_R),
            (Action::Holster, arc(136.0, OUTER_ARC_R), OUTER_BUTTON_R),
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
        let mid = s.w * 0.5;
        // From the left: MAP and the game's icons (weapon, item, heart). CAMERA in the middle, CHEAT
        // beside it. On the right: SAVE, LOAD, MENU.
        let from_right = |i: f32| (right - TOP_R - i * TOP_STEP, row);
        let icon = |i: usize| (left + TOP_R + ICON_STEP * (i + 1) as f32, s.top + MARGIN + ICON_R);
        let camera = mid.max(icon(2).0 + ICON_STEP);
        let top = [
            (Action::Map, (left + TOP_R, row), true),
            (Action::Camera, (camera, row), true),
            (Action::QuickSave, from_right(2.0), true),
            (Action::QuickLoad, from_right(1.0), true),
            (Action::Pause, from_right(0.0), true),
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
        buttons.extend(Action::ICONS.iter().enumerate().map(|(i, &a)| button(a, icon(i), ICON_R, true)));
        buttons.push(button(Action::Cheat, (camera + ICON_STEP, icon(0).1), ICON_R, true));
        buttons.extend(top.iter().map(|&(a, c, v)| button(a, c, TOP_R, v)));
        Layout { look_sensitivity: 1.0, always_run: false, fps: false, cheat: true, fade: 1.0, max_fps: 60, gyro: Gyro::Off, gyro_speed: 1.5, swap: false, buttons }
    }

    /// The normal layout on this screen for these settings: mirrored with SWAP on.
    pub fn normal(&self, s: &Screen) -> Layout {
        let mut l = Layout::standard(s);
        if self.swap {
            l.mirror();
        }
        l
    }

    /// Turns SWAP round: FIRE and what is around it go to the other side, as they were placed.
    pub fn next_swap(&mut self) {
        self.swap = !self.swap;
        self.mirror();
    }

    fn mirror(&mut self) {
        for b in self.buttons.iter_mut().filter(|b| Action::CLUSTER.contains(&b.action)) {
            b.x = 1.0 - b.x;
        }
    }

    /// Whether a finger that lands there is for the stick.
    pub fn in_stick_zone(&self, x: f32, s: &Screen) -> bool {
        if self.swap { x > s.w * (1.0 - STICK_ZONE) } else { x < s.w * STICK_ZONE }
    }

    /// The next GYRO mode, round to off.
    pub fn next_gyro(&mut self) {
        self.gyro = match self.gyro {
            Gyro::Off => Gyro::Touch,
            Gyro::Touch => Gyro::Always,
            Gyro::Always => Gyro::Off,
        };
    }

    pub fn next_gyro_speed(&mut self) {
        let now = self.gyro_speed;
        self.gyro_speed = GYRO_STEPS.iter().copied().find(|s| *s > now + 0.01).unwrap_or(GYRO_STEPS[0]);
    }

    pub fn button(&self, action: Action) -> Option<&Button> {
        self.buttons.iter().find(|b| b.action == action)
    }

    pub fn button_mut(&mut self, action: Action) -> Option<&mut Button> {
        self.buttons.iter_mut().find(|b| b.action == action)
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

    /// What the settings say about single buttons; MENU always shows: it is the way back here.
    pub fn tidy(&mut self) {
        let cheat = self.cheat;
        self.set_visible(Action::Cheat, cheat);
        self.set_visible(Action::Pause, true);
    }

    /// A button's size as a share of its normal one (None: of the visible ones, on average).
    pub fn size_of(&self, action: Option<Action>, s: &Screen) -> f32 {
        let normal = self.normal(s);
        let of = |b: &Button| normal.button(b.action).map_or(1.0, |n| b.size / n.size);
        let all: Vec<f32> = self.buttons.iter().filter(|b| action.map_or(b.visible, |a| a == b.action)).map(of).collect();
        if all.is_empty() { 1.0 } else { all.iter().sum::<f32>() / all.len() as f32 }
    }

    /// Makes a button (None: every visible one) this share of its normal size.
    pub fn set_size(&mut self, action: Option<Action>, share: f32, s: &Screen) {
        let normal = self.normal(s);
        for b in self.buttons.iter_mut().filter(|b| action.map_or(b.visible, |a| a == b.action)) {
            if let Some(n) = normal.button(b.action) {
                b.size = n.size * share;
            }
        }
    }

    /// Whether a finger that went down on a button is still on it: a little further out than it
    /// takes to land there.
    pub fn still_on(&self, action: Action, px: f32, py: f32, s: &Screen) -> bool {
        self.button(action).is_some_and(|b| (px - b.x * s.w).hypot(py - b.y * s.h) <= b.size * s.min_side() * 0.5 + 2.0 * TOUCH_SLOP)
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

    /// The file's text, with the buttons once their layout was changed.
    pub fn to_text(&self, buttons: bool) -> String {
        let mut out = format!("{LAYOUT_HEADER}\n");
        let _ = writeln!(out, "look {:.3}", self.look_sensitivity);
        let _ = writeln!(out, "run {}", self.always_run as u8);
        let _ = writeln!(out, "fps {}", self.fps as u8);
        let _ = writeln!(out, "cheat {}", self.cheat as u8);
        let _ = writeln!(out, "fade {:.2}", self.fade);
        let _ = writeln!(out, "maxfps {}", self.max_fps);
        let _ = writeln!(out, "gyro {} {:.2}", self.gyro.name(), self.gyro_speed);
        let _ = writeln!(out, "swap {}", self.swap as u8);
        for b in self.buttons.iter().filter(|_| buttons) {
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

    /// Reads the file over `base`: what it doesn't name stays as there. A bad line is left out, and
    /// comes back with its number.
    pub fn from_text(text: &str, base: Layout) -> (Layout, Vec<String>) {
        let mut layout = base;
        let mut bad = Vec::new();
        for (n, raw) in text.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Err(e) = layout.read_line(line) {
                bad.push(format!("line {}: {e}", n + 1));
            }
        }
        layout.tidy();
        (layout, bad)
    }

    fn read_line(&mut self, line: &str) -> Result<(), &'static str> {
        let parts: Vec<&str> = line.split_whitespace().collect();
        let num = |i: usize| -> Result<f32, &'static str> {
            let v = parts.get(i).ok_or("missing value")?.parse::<f32>().map_err(|_| "not a number")?;
            if v.is_finite() { Ok(v) } else { Err("not a number") }
        };
        let flag = |i: usize| match parts.get(i).copied() {
            Some("1") => Ok(true),
            Some("0") => Ok(false),
            _ => Err("expected 0 or 1"),
        };
        match parts[0] {
            "look" => self.look_sensitivity = num(1)?.clamp(0.1, 5.0),
            "run" => self.always_run = flag(1)?,
            "fps" => self.fps = flag(1)?,
            "cheat" => self.cheat = flag(1)?,
            "fade" => self.fade = num(1)?.clamp(0.2, 1.0),
            "maxfps" => self.max_fps = if num(1)? > 60.0 { 120 } else { 60 },
            "gyro" => {
                let name = parts.get(1).copied().ok_or("missing value")?;
                self.gyro = Gyro::ALL.iter().find(|g| g.1 == name).ok_or("expected off, touch or always")?.0;
                self.gyro_speed = num(2)?.clamp(0.2, 6.0);
            }
            // (its line is above the buttons', which are as they were placed)
            "swap" if flag(1)? != self.swap => self.next_swap(),
            "swap" => {}
            "button" => {
                let action = parts.get(1).and_then(|p| Action::parse(p)).ok_or("unknown action")?;
                let new = Button { action, x: clamp01(num(2)?), y: clamp01(num(3)?), size: num(4)?.clamp(0.04, 0.5), opacity: num(5)?.clamp(0.2, 1.0), visible: flag(6)? };
                *self.button_mut(action).ok_or("not a button that moves")? = new;
            }
            _ => return Err("unknown entry"),
        }
        Ok(())
    }
}

// --- The cheat menu ----------------------------------------------------------------------------

/// A slider that moves in steps of 5 %: the left end of its track, its height and length.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Slider {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub lo: f32,
    pub hi: f32,
}

impl Slider {
    /// What a finger there sets it to.
    pub fn value(&self, x: f32) -> f32 {
        let v = self.lo + (self.hi - self.lo) * ((x - self.x) / self.w).clamp(0.0, 1.0);
        (v * 20.0).round() / 20.0
    }

    /// Where its knob is for a value.
    pub fn at(&self, value: f32) -> f32 {
        self.x + self.w * ((value - self.lo) / (self.hi - self.lo)).clamp(0.0, 1.0)
    }

    pub fn covers(&self, x: f32, y: f32) -> bool {
        (self.x - 14.0..=self.x + self.w + 14.0).contains(&x) && (y - self.y).abs() <= 21.0
    }
}

/// The panel of the tray's BUTTONS, under the tray.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ButtonsPanel {
    pub x: f32,
    pub y: f32,
}

impl ButtonsPanel {
    pub const W: f32 = 300.0;
    pub const H: f32 = 100.0;

    pub fn new(s: &Screen) -> ButtonsPanel {
        let (x, y) = s.tray(0);
        ButtonsPanel { x: (x - TOP_R - 6.0).min(s.w - s.right - MARGIN - Self::W).max(s.left + MARGIN), y: y + TOP_R + 12.0 }
    }

    pub fn opacity(&self) -> Slider {
        Slider { x: self.x + 92.0, y: self.y + 28.0, w: 142.0, lo: 0.2, hi: 1.0 }
    }

    /// MOVE & SIZE: left, top, width, height.
    pub fn move_size(&self) -> (f32, f32, f32, f32) {
        (self.x + 10.0, self.y + 52.0, Self::W - 20.0, 38.0)
    }

    pub fn covers(&self, x: f32, y: f32) -> bool {
        (self.x - 4.0..=self.x + Self::W + 4.0).contains(&x) && (self.y - 2.0..=self.y + Self::H + 4.0).contains(&y)
    }
}

/// The editor's bar, under the top row: what is picked, its size on a slider, and round buttons.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct EditBar {
    pub x: f32,
    /// Its middle.
    pub y: f32,
}

impl EditBar {
    pub const W: f32 = 476.0;
    pub const H: f32 = 56.0;
    pub const BUTTONS: usize = 4;

    pub fn new(s: &Screen) -> EditBar {
        EditBar { x: ((s.left + s.w - s.right - Self::W) * 0.5).max(0.0), y: s.top_row() + TOP_R + 12.0 + Self::H * 0.5 }
    }

    pub fn size(&self) -> Slider {
        Slider { x: self.x + 92.0, y: self.y, w: 130.0, lo: 0.7, hi: 1.5 }
    }

    pub fn button(&self, i: usize) -> (f32, f32) {
        (self.x + 302.0 + 48.0 * i as f32, self.y)
    }

    pub fn covers(&self, x: f32, y: f32) -> bool {
        (self.x..=self.x + Self::W).contains(&x) && (y - self.y).abs() <= Self::H * 0.5
    }

    /// The bar as circles, to keep buttons clear of it.
    pub fn circles(&self) -> Vec<(f32, f32, f32)> {
        let (r, n) = (Self::H * 0.5, 16);
        (0..n).map(|i| (self.x + r + (Self::W - 2.0 * r) * i as f32 / (n - 1) as f32, self.y, r)).collect()
    }
}

/// CHEAT's menu: a panel under the button, its switches in two columns.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CheatMenu {
    /// Left, top, width, height.
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// The switches, two in a line. Under them come `GIFTS` smaller boxes in one line, then two more.
    pub rows: usize,
}

impl CheatMenu {
    pub const TITLE: f32 = 32.0;
    pub const ROW: f32 = 46.0;
    const PAD: f32 = 8.0;
    /// The things to take, in one line.
    pub const GIFTS: usize = 4;

    /// All the boxes there are.
    pub fn boxes(&self) -> usize {
        self.rows + CheatMenu::GIFTS + 2
    }

    pub fn new(rows: usize, button: Option<&Button>, s: &Screen) -> CheatMenu {
        let (l, r) = (s.left + MARGIN, s.w - s.right - MARGIN);
        let w = 460.0f32.min(r - l);
        let h = CheatMenu::TITLE + (rows.div_ceil(2) + 2) as f32 * CheatMenu::ROW + CheatMenu::PAD;
        let (bx, bottom) = button.map_or((s.w * 0.5, s.row_bottom()), |b| (b.x * s.w, b.y * s.h + b.size * s.min_side() * 0.5));
        let lowest = (s.h - s.bottom - MARGIN - h).max(s.top + MARGIN);
        CheatMenu { x: (bx - w * 0.5).clamp(l, r - w), y: (bottom + 8.0).min(lowest), w, h, rows }
    }

    /// Box `i`: left, top, width, height.
    pub fn row(&self, i: usize) -> (f32, f32, f32, f32) {
        let under = self.rows.div_ceil(2);
        let (column, line, across) = match i.checked_sub(self.rows) {
            None => (i % 2, i / 2, 2),
            Some(g) if g < CheatMenu::GIFTS => (g, under, CheatMenu::GIFTS),
            Some(l) => (l - CheatMenu::GIFTS, under + 1, 2),
        };
        let w = (self.w - (across + 1) as f32 * CheatMenu::PAD) / across as f32;
        (self.x + CheatMenu::PAD + column as f32 * (w + CheatMenu::PAD), self.y + CheatMenu::TITLE + line as f32 * CheatMenu::ROW, w, CheatMenu::ROW - 6.0)
    }

    pub fn covers(&self, x: f32, y: f32) -> bool {
        (self.x..=self.x + self.w).contains(&x) && (self.y..=self.y + self.h).contains(&y)
    }

    pub fn row_at(&self, x: f32, y: f32) -> Option<usize> {
        (0..self.boxes()).find(|&i| {
            let r = self.row(i);
            (r.0 - 4.0..=r.0 + r.2 + 4.0).contains(&x) && (r.1 - 3.0..r.1 + r.3 + 3.0).contains(&y)
        })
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
            s(736.0, 414.0, 0.0, 0.0),    // 8 Plus
            s(844.0, 390.0, 47.0, 21.0),  // 14
            s(896.0, 414.0, 48.0, 21.0),  // 11
            s(926.0, 428.0, 47.0, 21.0),  // 14 Plus
            s(912.0, 420.0, 68.0, 21.0),  // Air
            s(1133.0, 744.0, 0.0, 20.0),  // iPad mini
            s(1080.0, 810.0, 0.0, 0.0),   // iPad with a home button
            s(1180.0, 820.0, 0.0, 20.0),  // iPad
            s(1376.0, 1032.0, 0.0, 20.0), // iPad Pro 13
            Screen { w: 1210.0, h: 834.0, left: 0.0, right: 0.0, top: 32.0, bottom: 20.0 },
        ]
    }

    #[test]
    fn standard_is_clear_everywhere() {
        for s in screens() {
            let l = Layout::standard(&s);
            let c: Vec<_> = l.buttons.iter().filter(|b| b.visible).map(|b| (b.action, b.x * s.w, b.y * s.h, b.size * s.min_side() * 0.5)).collect();
            for (i, a) in c.iter().enumerate() {
                assert!(s.fits(a.1, a.2, a.3), "{:?} off the safe area on {s:?}", a.0);
                assert!(a.0 == Action::Pause || a.1 - a.3 > s.w * STICK_ZONE || a.2 < s.top + 60.0, "{:?} in the stick's zone on {s:?}", a.0);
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
        l.fade = 0.8;
        l.next_gyro();
        l.next_gyro_speed();
        l.max_fps = 120;
        l.set_position(Action::Fire, 0.5, 0.25);
        l.set_visible(Action::Zipper, false);
        let r = Layout::from_text(&l.to_text(true), Layout::default()).0;
        assert_eq!((r.fade, r.gyro, r.gyro_speed, r.max_fps), (0.8, Gyro::Touch, 2.0, 120));
        assert_eq!(Layout::from_text(&l.to_text(false), Layout::default()).0.buttons, Layout::default().buttons);
        assert!(r.always_run && r.look_sensitivity == 1.25);
        let f = r.button(Action::Fire).unwrap();
        assert!((f.x - 0.5).abs() < 1e-3 && (f.y - 0.25).abs() < 1e-3);
        assert!(!r.button(Action::Zipper).unwrap().visible);
    }

    #[test]
    fn bad_lines_are_left_out() {
        let text = "button fire 0.5 0.5 0.1 0.5 1\nbutton nope 0 0 0.1 1 1\nbutton pause 0.9 0.1 0.1 1 0\ncheat 0\nlook NaN\nbutton jump 0.3";
        let (l, bad) = Layout::from_text(text, Layout::default());
        assert_eq!(bad.iter().map(|b| &b[..6]).collect::<Vec<_>>(), ["line 2", "line 5", "line 6"], "{bad:?}");
        assert!(l.button(Action::Fire).unwrap().x == 0.5 && l.look_sensitivity == 1.0);
        assert!(l.button(Action::Pause).unwrap().visible, "MENU can't go");
        assert!(!l.button(Action::Cheat).unwrap().visible);
    }

    #[test]
    fn sizes_go_by_the_normal_ones() {
        let s = screens()[2];
        let mut l = Layout::standard(&s);
        l.set_size(Some(Action::Fire), 1.5, &s);
        assert!((l.size_of(Some(Action::Fire), &s) - 1.5).abs() < 1e-4 && (l.size_of(Some(Action::Jump), &s) - 1.0).abs() < 1e-4);
        l.set_visible(Action::Zipper, false);
        l.set_size(None, 0.7, &s);
        assert!((l.size_of(None, &s) - 0.7).abs() < 1e-4);
        assert!((l.size_of(Some(Action::Zipper), &s) - 1.0).abs() < 1e-4, "hidden ones stay");
    }

    #[test]
    fn sliders_and_their_panels_are_on_the_screen() {
        for s in screens() {
            let (p, e) = (ButtonsPanel::new(&s), EditBar::new(&s));
            assert!(p.x >= s.left && p.x + ButtonsPanel::W <= s.w - s.right && p.y > s.tray(0).1 + TOP_R && p.y + ButtonsPanel::H < s.h - s.bottom, "{p:?} on {s:?}");
            assert!(e.x >= s.left && e.x + EditBar::W <= s.w - s.right && e.y - EditBar::H * 0.5 > s.top_row() + TOP_R, "{e:?} on {s:?}");
            let last = e.button(EditBar::BUTTONS - 1);
            assert!(e.covers(last.0 + TOP_R, last.1) && !e.size().covers(e.button(0).0 - TOP_R, e.y));
            for l in [p.opacity(), e.size()] {
                assert_eq!((l.value(0.0), l.value(s.w)), (l.lo, l.hi));
                assert_eq!(l.value(l.at(0.85)), 0.85);
                assert!(l.covers(l.at(l.lo), l.y) && l.covers(l.at(l.hi), l.y));
            }
        }
    }

    #[test]
    fn swap_mirrors_the_fire_hand() {
        for s in screens() {
            let mut l = Layout::standard(&s);
            l.next_swap();
            assert_eq!(l.buttons, l.normal(&s).buttons);
            for (i, a) in l.buttons.iter().enumerate().filter(|b| b.1.visible) {
                let r = |b: &Button| b.size * s.min_side() * 0.5;
                if Action::CLUSTER.contains(&a.action) {
                    assert!(s.fits(a.x * s.w, a.y * s.h, r(a)) && !l.in_stick_zone(a.x * s.w + r(a), &s), "{:?} on {s:?}", a.action);
                }
                for b in l.buttons[i + 1..].iter().filter(|b| b.visible) {
                    assert!(((a.x - b.x) * s.w).hypot((a.y - b.y) * s.h) >= r(a) + r(b), "{:?} {:?} on {s:?}", a.action, b.action);
                }
            }
            for placed in [false, true] {
                let back = Layout::from_text(&l.to_text(placed), Layout::standard(&s)).0;
                assert!(back.swap && back.buttons.iter().zip(&l.buttons).all(|(a, b)| (a.x - b.x).abs() < 0.001));
            }
        }
    }

    #[test]
    fn text_through_the_icons_is_not_theirs() {
        let s = screens()[3];
        let (x, y, _) = s.game_icon(0);
        let k = s.h / 440.0;
        let icon = (x - 28.0 * k, y - 28.0 * k, 56.0 * k, 56.0 * k);
        let digit = |i: f32| (x + (i * 9.0 - 9.0) * k, y + 24.0 * k, 9.0 * k, 14.0 * k);
        assert_eq!(s.icons_of(&[icon, digit(0.0), digit(1.0)]), [Some(0); 3]);
        for row in [y + 24.0 * k, y - 20.0 * k] {
            let line: Vec<_> = (0..40).map(|i| (x + (i as f32 * 9.0 - 300.0) * k, row, 9.0 * k, 14.0 * k)).collect();
            assert!(s.icons_of(&line).iter().all(|i| i.is_none()), "{row}");
        }
    }

    #[test]
    fn the_cheat_menu_is_on_the_screen() {
        for s in screens() {
            let l = Layout::standard(&s);
            let m = CheatMenu::new(6, l.button(Action::Cheat), &s);
            assert!(m.x >= s.left && m.x + m.w <= s.w - s.right && m.y > s.top_row() + TOP_R && m.y + m.h <= s.h - s.bottom, "{m:?} on {s:?}");
            assert_eq!((m.boxes(), m.row(9).1), (12, m.row(6).1));
            assert!(m.row(10).1 > m.row(6).1 && m.row(11).2 == m.row(0).2);
            for i in 0..m.boxes() {
                let r = m.row(i);
                assert_eq!(m.row_at(r.0 + r.2 * 0.5, r.1 + r.3 * 0.5), Some(i));
                assert!(m.covers(r.0, r.1) && m.covers(r.0 + r.2, r.1 + r.3));
            }
        }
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
    fn the_games_icons_move_into_the_top_row() {
        // Measured on a 956 x 440 iPhone: x 748 to 801, down to 229, the hint's text right above.
        let s = screens()[4];
        assert!((s.icons_left() - 748.0).abs() < 6.0);
        assert_eq!(s.icon_of((730.0, 12.0, 14.0, 16.0)), None, "the hint");
        assert_eq!(s.icon_of((0.0, 0.0, 956.0, 440.0)), None, "a full-screen effect");
        assert_eq!(s.icon_of((760.0, 300.0, 40.0, 40.0)), None, "below them");
        for s in screens() {
            let (l, k) = (Layout::standard(&s), s.h / 440.0);
            for (i, a) in Action::ICONS.into_iter().enumerate() {
                let (x, y, r) = s.game_icon(i);
                let b = l.button(a).unwrap();
                let (m, dx, dy) = b.icon_move(&s).unwrap();
                assert_eq!(s.icon_of((x - r, y - r, 2.0 * r, 2.0 * r)), Some(i));
                assert_eq!(s.icon_of((x - 8.0 * k, y + 23.0 * k, 9.0 * k, 16.0 * k)), Some(i), "a digit of its number");
                let c = (x * m + dx, y * m + dy);
                assert!((c.0 - b.x * s.w).abs() < 0.1 && (c.1 - s.top_row()).abs() < 2.1 && r * m < 25.0, "{a:?} on {s:?}");
                assert!((y + 39.0 * k) * m + dy <= s.row_bottom(), "its number on {s:?}");
                assert_eq!(l.hit(c.0, c.1, s.w, s.h), Some(a));
            }
            let holster = l.button(Action::Holster).unwrap();
            assert!(holster.y * s.h > s.row_bottom() + 40.0 && holster.x > 0.5);
        }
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
        let l = Layout::from_text(&t, Layout::default()).0;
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
