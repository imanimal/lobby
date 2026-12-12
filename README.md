# nogames

nogames puts every game on this PC in one window, whichever launcher or Steam account it belongs to. Press Play and it signs Steam in to an account that owns the game, opens the right launcher, or runs the game's own program.

**[Download the latest version](https://github.com/imanimal/lobby/releases/latest)** for Windows 10 or 11. The installer isn't code-signed, so Windows may say it protected your PC: click More info, then Run anyway. nogames updates itself after that.

## What it finds

- Steam games in every library folder, and the games each Steam account on this PC has played. With a Steam web API key it also lists games an account owns but never installed.
- Games from Epic, HoYoPlay, GRYPHLINK, Riot, Battle.net, Ubisoft Connect, and GOG.
- Modrinth App instances.
- Games with a shortcut on the desktop or in the Start menu, and games in the folders you point it at.
- gachamod and XXMI, so a modded gacha game can start with its mods.

## What else it does

- Each game can have its own pages (a wiki, a bookmark folder of builds from Firefox) that open in a small browser beside the game.
- Downloads and updates from every launcher show in one list. Steam downloads one game at a time, but different launchers download side by side.
- Epic games sign in, install, update, and start through legendary (GPL-3.0), which nogames downloads from its GitHub releases the first time you sign in. Every game on the Epic account shows in the library, installed or not.
- The Storage page shows each drive's space, every game by size or by when you last played it, and the caches you can clear in one go.
- It sits in the tray, starts with Windows, and Ctrl+Alt+G brings it up over a game.
- Ctrl+K (or typing anywhere) searches everything: games, screens, settings by name, Steam accounts, launchers, and things to do like Update everything.
- A running game shows as playing however it was started, and its button becomes Stop. End task is in the same menu.
- A game with more than one build in its folder (a PC one and a VR one) asks which to start, and its other programs are in its menu.
- A game you remove stays under Removed in Add games, with what you set for it, so one press puts it back.
- Right-click Play to pick how a game starts: Steam's own choices like VR or desktop mode, with or without mods, or as another Steam account. Launch options are set there too, and the ones you set in Steam still apply.
- nogames keeps a copy of each Steam account's sign-in, and you can save an account's password on the Accounts page, so switching works even after Steam signs an account out. Both stay in Windows Credential Manager on this PC, and right-clicking the account takes them out.
- Four looks: Dot Matrix (the default), Gradient (a slow moving background in the colours of the game you point at), New Eridu, and Pocket.
- Drop a picture on a game (a file, or one dragged out of a web page) to make it the cover or banner. Ctrl+V does the same with a copied one.

## Limits

- Steam games only run while Steam is signed in, so nogames keeps Steam in the tray. Update all restarts it there with no window and the waiting games set to update right away (Steam's high priority setting). An account whose sign-in has run out needs its password, saved in nogames or typed into Steam, and Steam Guard may ask for a code the first time nogames uses a saved password.
- Signed in to Epic, nogames installs, updates, and starts Epic games without the Epic launcher, but you still buy them on Epic's site or in its launcher. Signed out, the Epic launcher opens as before.
- After nogames updates an Epic game, the Epic launcher still lists the old version, so if you open it, it may update that game again. Games nogames installs don't show in the Epic launcher at all.
- Saves that the Epic launcher syncs to Epic's cloud aren't synced when nogames starts the game. Saves a game syncs by itself are fine.
- Play runs a waiting update first and then starts the game. Riot games update and start through the Riot Client's background service, HoYoPlay and Battle.net games update with their launcher on a hidden desktop, and Modrinth modpacks update in nogames itself while the Modrinth App is closed. A GRYPHLINK update still opens GRYPHLINK, and a modpack update that changes the Minecraft version needs Repair in the Modrinth App once.
- A Modrinth instance starts through the Modrinth App's own launch link, so the app still opens beside it.

## Building

Needs Rust and Node 20 or newer.

```
npm install
npm run app                          # dev build with hot reload
node scripts/release.mjs <version>   # signed build, published as a GitHub release
```

`npm run dev` alone serves the UI at localhost:1430 with sample games, for working on the look in a browser.
