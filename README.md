# POSTAL 2 for iPhone and iPad

Play **POSTAL 2** on iPhone and iPad, with touch controls. It's an unofficial native port: the game rebuilt in Rust with [Bevy](https://bevyengine.org), drawn with Metal, made by [erdogan-k](https://github.com/erdogan-k/Postal-2-iOS). It reads the game files from your own copy of POSTAL 2. The app is called **Postal 2**.

<a href="docs/screenshots/01-paradise-street.jpg"><img src="https://raw.githubusercontent.com/sithewok13-dev/Postal-2-iOS/refs/heads/claude/relaxed-ride-h5e19v/docs/screenshots/01-paradise-street.jpg" width="100%" alt="A street in Paradise at sunset: people in Santa hats run past a parked car as the Dude holds his pistol"></a>
<a href="docs/screenshots/02-corner-store.jpg"><img src="https://raw.githubusercontent.com/sithewok13-dev/Postal-2-iOS/refs/heads/claude/relaxed-ride-h5e19v/docs/screenshots/02-corner-store.jpg" width="49%" alt="Inside a corner store: customers wait at the caged counter, shelves of snacks behind them"></a>
<a href="docs/screenshots/04-paradise-mall.jpg"><img src="https://raw.githubusercontent.com/sithewok13-dev/Postal-2-iOS/refs/heads/claude/relaxed-ride-h5e19v/docs/screenshots/04-paradise-mall.jpg" width="49%" alt="The Paradise Mall atrium, with fountains, palm trees and a bookstore"></a>

More screenshots: [docs/screenshots](docs/screenshots/).

**You need your own copy of the game. Game data is not included.** Buy POSTAL 2 on [Steam](https://store.steampowered.com/app/223470/) or [GOG](https://www.gog.com/game/postal_2), then copy its files from your PC to your iPhone or iPad.

## Download and install

**[Download the app (Postal2-iOS-unsigned.ipa)](https://github.com/sithewok13-dev/Postal-2-iOS/releases/latest)**: the newest build, rebuilt on every change.

You need an iPhone or iPad with iOS 16 or newer. The app isn't on the App Store, so you install it yourself ("sideloading"). Pick one way:

- **SideStore or AltStore (easiest).** On your iPhone, tap **[Add to SideStore](https://sithewok13-dev.github.io/postal-2/#add-sidestore)** or **[Add to AltStore](https://sithewok13-dev.github.io/postal-2/#add-altstore)**, then install Postal 2 from there. Updates come the same way.
- **Feather, Sideloadly or another signing tool.** Download `Postal2-iOS-unsigned.ipa` from the [releases page](https://github.com/sithewok13-dev/Postal-2-iOS/releases/latest) and sign it with your tool.
- **The source by hand.** In SideStore, AltStore or Feather, go to *Sources*, tap **+**, and paste this address:

  ```
  https://raw.githubusercontent.com/sithewok13-dev/Postal-2-iOS/refs/heads/claude/relaxed-ride-h5e19v/packaging/ios/altstore-source.json
  ```

AltStore here means AltStore Classic; AltStore PAL can't install it.

Then add your game files:

1. Open the app once. In Files, open **On My iPhone / Postal 2 / Postal2**.
2. Copy the game data from your own POSTAL 2 PC installation into that folder. Keep the original `System`, `Maps`, `Textures`, `Sounds`, `StaticMeshes`, `Animations`, `Music` and `KarmaData` directories.
3. Open the app again.

## Sorry about the bugs

This port is new, so please expect bugs. Sorry about them! Back up your saves (the `Save` folder in the app's folder in Files) before you update or reinstall.

Found a bug? Please [report it here](https://github.com/sithewok13-dev/Postal-2-iOS/issues) and say what you were doing. Include `game_log.txt` from the app's folder in Files if you can.

## Thanks

This port stands on the work of many people. Thank you!

- **[erdogan-k](https://github.com/erdogan-k)**, who made this iOS port ([erdogan-k/Postal-2-iOS](https://github.com/erdogan-k/Postal-2-iOS)): POSTAL 2 rebuilt natively for iPhone and iPad, with its own script interpreter, physics, sound and renderer.
- **Running With Scissors** (Vince Desi and the whole team), for making POSTAL 2.
- **[Bevy](https://bevyengine.org)** and its contributors, the engine the app is built on, with [wgpu](https://wgpu.rs) (Metal) and [winit](https://github.com/rust-windowing/winit).
- **The Rust community**, and the crates the code uses: [rodio](https://github.com/RustAudio/rodio) and [lewton](https://github.com/RustAudio/lewton) for sound and music, [glam](https://github.com/bitshifter/glam-rs), [rayon](https://github.com/rayon-rs/rayon), [mimalloc](https://github.com/microsoft/mimalloc), [png](https://github.com/image-rs/image-png), [foldhash](https://github.com/orlp/foldhash) and [thiserror](https://github.com/dtolnay/thiserror).
- **[XcodeGen](https://github.com/yonaskolb/XcodeGen)**, which makes the Xcode project.

## Controls

- **Move:** the stick appears where your left thumb lands (the right one with SWAP on). It walks; push it up onto the arrows above it to run.
- **Look:** drag anywhere else. A drag that starts on FIRE or a button around it looks too.
- **The game's icons at the top left are buttons:** weapon (tap for the next; slide from it for the weapon wheel and lift on a weapon, or hold it and tap one), item (tap to use it, hold for the next one) and heart (tap to heal).
- **CHEAT (the smiley pin right of the camera, its eyes glow while cheats are on):** hold for god mode, all weapons and endless ammo; hold again to end them. Tap for more: noclip, ignored, slow motion, low gravity, freeze people and third person. These end with the level. All weapons, ammo, medkits and body armor can also be had one at a time. GO TO A DAY OR LEVEL lists the days and the installed maps. CONSOLE is the game's console, for typing codes.
- **CAMERA (top middle):** tap for a photo without controls or HUD, hold for a selfie, slide sideways and hold for a burst, slide down to stop the world and fly round it (X goes back). Pictures go to Photos.
- **Scenes and screens:** tap to skip the ones the game lets you skip. On the map, a tap finishes the writing and the next one closes it.
- **SAVE / LOAD:** tap for the game's own save or load page. Hold for a moment (a ring fills) to quick save or quick load. Slide off to cancel.
- **MENU:** tap for the game menu. Hold for the tray:
  - BUTTONS: a panel with OPACITY, a slider for how strong the controls are drawn, and MOVE & SIZE. Hold for full opacity and every button back in its place and size.
  - CHEAT: show that button and turn the cheats on, or hide it and turn them all off.
  - FPS: show the frame rate; hold for 60 or 120.
  - GYRO: aim by turning the phone, off, while touching or always; hold for its speed.
  - LOOK: look speed; hold for normal.
  - RUN: always run.
  - SWAP: stick on the right, FIRE on the left.
- **MOVE & SIZE (in BUTTONS):** the game holds still. Drag a button to move it. Tap one and use the SIZE slider (70% to 150%) or HIDE; tap beside the buttons, or ALL, to size them all. Tap one twice to put it back, hold RESET to put them all back.

- **CONTINUE (main menu and the logos before it):** loads the newest save. Leaving the app while playing saves too.
- **Controllers:** left stick walks and runs, right stick looks, RT fires, LT is ALT, A jumps, B crouches, Y is the next weapon (hold for the wheel), Menu opens the game menu. The touch controls hide until the next touch.

## Build

Run the **ios** workflow under GitHub Actions. It builds an unsigned ARM64 IPA on macOS and uploads it as the `postal2-ios-ipa` artifact. Every push to the build branch (`claude/relaxed-ride-h5e19v`) also publishes the IPA on the [ios-latest release](https://github.com/sithewok13-dev/Postal-2-iOS/releases/latest) and adds it to the SideStore / AltStore source (`packaging/ios/altstore-source.json`). The build fails if any game data ended up in the app.

## Repository layout

- `ios/` — iOS app, XcodeGen configuration, app icon and touch assets
- `crates/p2ios/` — iOS entry point
- `crates/` — shared Rust game and engine modules
- `.github/workflows/ios.yml` — iOS build and publish workflow
- `packaging/ios/` — the SideStore / AltStore source and the script that adds each build to it

## Troubleshooting

For crashes, include `game_log.txt` from the app's Files folder when [reporting an issue](https://github.com/sithewok13-dev/Postal-2-iOS/issues).
Changes made in the tray are kept in `touch_layout.txt` in the same folder. Delete it and reopen the app to go back to the normal controls.

POSTAL 2 is a trademark of Running With Scissors. You must provide your own legally obtained game data.
