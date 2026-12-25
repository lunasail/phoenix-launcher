# Phoenix Launcher

A native Windows game launcher. Tauri 2 for the Windows side, Leptos (Rust, compiled to WebAssembly) for the window. No hand-written JavaScript.

## Build and run

Needs Rust, the `wasm32-unknown-unknown` target, Trunk, and the Visual Studio C++ build tools.

```powershell
cd ui
trunk build --release
cd ..
cargo build --release
.\target\release\phoenix-launcher.exe
```

Build the window first: the app packs `dist` into its exe. Don't run both builds at once.

## Make the installer

`.\installer.ps1` builds everything and leaves `installer\Phoenix Setup <version>.exe`. Raise the version in `setup/Cargo.toml`, `app/Cargo.toml` and `app/tauri.conf.json` first.

It installs for the current user in `%LOCALAPPDATA%\Programs\Phoenix` without admin rights, and running a newer one updates in place. `/S` installs without questions, `/DESKTOP` adds the desktop icon then; `Uninstall.exe /S` removes it, with `/DATA` the library too. `/S /OPEN` opens Phoenix afterwards and `/S /QUIET` starts it in the tray; the updater uses those. Set `PHOENIX_SETUP_TEST` to a folder to try it without touching the real one. Windows doesn't know the maker, as the file has no code-signing certificate.

## Hand out an update

1. Raise the version (see above) and run `.\installer.ps1`.
2. Write what's new in a text file, one line per point.
3. `cargo run -p release -- sign "installer\Phoenix Setup <version>.exe" <version> notes.txt ..\phoenix_tracker\public\phoenix`
4. Push the website. Every Phoenix finds `/phoenix/latest.json` within 12 hours.

Phoenix only installs what carries the maker's signature. The key is `%USERPROFILE%\.phoenix-release\signing.key`, readable only by this Windows account. Without it no update can be made: everyone would have to install one version by hand. `release key` makes it once, its public half is `app/src/update.pub`.

## Tests

Tests: `cargo test -p phoenix-launcher` for the Windows side. To try the Minecraft part without touching real folders, set `PHOENIX_DATA`, `PHOENIX_PACKS`, `PHOENIX_PRISM`, `PHOENIX_MC`, `PHOENIX_DOWNLOADS` and `PHOENIX_LAUNCHER`. `PHOENIX_CURSE` and `PHOENIX_MSA` point CurseForge, and Microsoft with Mojang, at a stand-in on `http://localhost:`. `ui/src/layout.rs` has no dependencies, so `rustc --test ui/src/layout.rs` runs the layout tests.

## Where things are

| Path | What it does |
| --- | --- |
| `shared/` | Types used by both sides |
| `app/src/scan.rs` | Finds Steam, Epic, Xbox, Riot and own-folder games. Only reads |
| `app/src/clock.rs` | Play clock: running game, window in front, idle time, controller |
| `app/src/online.rs` | Art, reviews, prices, news and requirements from Steam's public store |
| `app/src/edge.rs` | The Edge strip's window: when it slides out, tucks away, hides and sleeps |
| `app/src/main.rs` | Saving, sessions, tray, commands for the window |
| `app/src/tracker.rs` | Links this PC to the tracker website and keeps both in step |
| `app/src/album.rs` | Finds the pictures you took in games and makes small copies. Never changes the originals |
| `app/src/deeds.rs` | Steam achievements, read from the files Steam keeps on this PC |
| `app/src/mode.rs` | Game modes: HDR, sound output and programs to close, and putting it all back |
| `app/src/live.rs` | Steam friends (through the website), the weather and the controller's battery |
| `app/src/craft/mod.rs` | Minecraft packs: the list, what is in them, installs, updates |
| `app/src/craft/rinth.rs`, `md.rs` | Asks Modrinth, and turns an author's page into plain blocks |
| `app/src/craft/curse.rs` | Asks CurseForge, with `CURSEFORGE_KEY` from `start.rs` |
| `app/src/craft/sign.rs`, `game.rs` | Signing in with Microsoft and starting the game without the Minecraft Launcher. Needs an own ID approved by Mojang in `MICROSOFT_ID` (`start.rs`) |
| `app/src/craft/prism.rs` | Reads and copies packs from Prism. Never changes them, never opens the accounts file |
| `app/src/craft/points.rs` | Save points and going back |
| `app/src/craft/hand.rs` | Mods downloaded by hand: from Downloads into the pack |
| `app/src/craft/start.rs`, `run.rs` | Loaders, the official Minecraft Launcher's list, and which pack is being played |
| `ui/src/craft.rs` | The Minecraft page |
| `app/src/guide.rs` | The window with a game's map or guide |
| `app/src/update.rs` | Finds, checks and starts updates |
| `release/` | Signs updates. For the maker only |
| `setup/` | The installer and uninstaller |
| `ui/src/cal.rs` | The star calendar: launches, played days, filters, month and week |
| `ui/src/layout.rs` | Where each game sits on the tree |
| `ui/src/anim.rs` | Tweens and the camera spring |
| `ui/src/tree.rs`, `card.rs`, `panels.rs`, `parts.rs` | Tree, game card and study page, search/add/settings, shared controls |
| `ui/src/quest.rs`, `focus.rs`, `atlas.rs` | The Quest Log and Focus themes, and the big screen |
| `ui/src/edge.rs` | The Edge strip's page, a second window of the same program (`index.html#edge`) |
| `ui/src/extras.rs` | Disk size, pictures, achievements and game mode, shared by every theme |
| `ui/src/friends.rs`, `plus.rs` | Friends' faces; performance log, guide, battery and update buttons |
| `ui/src/shelf.rs`, `mood.rs` | Passport and taste map; seasons, sounds, weather and launch scenes |
| `design/` | Source of the approved HTML concept |

## How it behaves

- Data is one file: `%APPDATA%\com.phoenix.launcher\library.json`. Set `PHOENIX_DATA` to use another folder for testing.
- Steam counts its own hours, so the larger of Steam's and Phoenix's count is shown, never the sum.
- A run is saved when the game has been gone for 8 seconds, and every minute while it runs in case of a crash.
- Closing to the tray frees the window. Only the clock stays in memory.
- Syncing compares three things per game: this PC, the website, and what both agreed on last time. A change on one side wins; notes changed on both sides are joined. Hours only go up.
- It syncs at start, when the window comes to the front, a few seconds after an edit and after a game closes. It never polls. Failed syncs are retried from 2 minutes up to an hour apart.
- The key for the website is encrypted for this Windows user in `tracker.key`. Games are never added to the tracker by themselves.
- To test against the website running on this PC, set `PHOENIX_TRACKER=http://localhost:5173`. The link address is then written to `link.txt` instead of opening the browser.
- A game mode switches on when the game starts and is undone when it ends. What to undo is saved first, so it also happens after a crash or restart. Programs are asked to close, never forced.
- Pictures come from Steam, NVIDIA, Xbox Game Bar and, if left on, whole-screen Windows screenshots taken while a game ran. Taking one out of the album leaves the file alone.
- Achievements work for Steam games played on this PC. Other stores keep theirs online.
- Friends are asked for every 90 seconds, only while a window shows them. The website talks to Steam and holds the key (`STEAM_WEB_API_KEY`); Phoenix sends only this PC's Steam id.
- The weather is asked for only in Atlas, and only once a place is set. Open-Meteo gets that place and nothing else.
- Temperatures come from the graphics driver. Frame rates come from Windows' own counters, which need this account in the Performance Log Users group.
- An update is put in place on click, or by itself once the window is closed, no game runs and the PC was left alone for two minutes.
- Ambient motion stops after 6 seconds without input or when the window isn't in front.

- The Edge strip hides while something fills the main screen. After a minute tucked away with Phoenix closed, its page is dropped and Windows draws the thin line, so only the clock stays in memory.
- With "Keep running when closed" off, closing the main window ends the app even though the strip is a window too.


## Licence

Copyright (C) 2026 lunasail. Phoenix is free software under the GNU General Public License, version 3 only: see [LICENSE](LICENSE). You may use, study, share and change it, and versions you hand out must stay under the same licence, with their source code. It comes without any warranty.

Game names, logos and artwork belong to their owners. Phoenix is not made or approved by any of the stores or games it works with.
