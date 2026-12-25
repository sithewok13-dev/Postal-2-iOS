# POSTAL 2 for iOS

An unofficial native iPhone and iPad port of POSTAL 2, built with Rust, Bevy and Metal.
This repository contains the port source code. Game data is not included.

[Download the latest iOS release](https://github.com/erdogan-k/Postal-2-iOS/releases/latest)

## Install

1. Download the unsigned IPA from Releases and install it using your preferred iOS sideloading method.
2. Open the app once. In Files, open **On My iPhone / Postal 2 / Postal2**.
3. Copy the game data from your own POSTAL 2 PC installation into that folder. Keep the original `System`, `Maps`, `Textures`, `Sounds`, `StaticMeshes`, `Animations`, `Music` and `KarmaData` directories.
4. Open the app again.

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

Run the **ios** workflow under GitHub Actions. It builds an unsigned ARM64 IPA on macOS and uploads it as the `postal2-ios-ipa` artifact.

## Repository layout

- `ios/` — iOS app, XcodeGen configuration, app icon and touch assets
- `crates/p2ios/` — iOS entry point
- `crates/` — shared Rust game and engine modules
- `.github/workflows/ios.yml` — iOS build workflow

## Troubleshooting

For crashes, include `game_log.txt` from the app's Files folder when reporting an issue.
Changes made in the tray are kept in `touch_layout.txt` in the same folder. Delete it and reopen the app to go back to the normal controls.

POSTAL 2 is a trademark of Running With Scissors. You must provide your own legally obtained game data.
