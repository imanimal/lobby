# Lobby

Lobby puts every game on this PC in one window, whichever launcher or Steam account it belongs to. Press Play and it signs Steam in to an account that owns the game, opens the right launcher, or runs the game's own program.

**[Download the latest version](https://github.com/imanimal/lobby/releases/latest)** for Windows 10 or 11. The installer isn't code-signed, so Windows may say it protected your PC: click More info, then Run anyway. Lobby updates itself after that.

## What it finds

- Steam games in every library folder, and the games each Steam account on this PC has played. With a Steam web API key it also lists games an account owns but never installed.
- Games from Epic, HoYoPlay, GRYPHLINK, Riot, Battle.net, Ubisoft Connect, and GOG.
- Modrinth App instances.
- Games with a shortcut on the desktop or in the Start menu, and games in the folders you point it at.
- gachamod and XXMI, so a modded gacha game can start with its mods.

## What else it does

- Each game can have its own pages (a wiki, a bookmark folder of builds from Firefox) that open in a small browser beside the game.
- Downloads and updates from every launcher show in one list. Steam downloads one game at a time, but different launchers download side by side.
- The Storage page shows what each game, shader cache, and Workshop folder takes on each drive.
- It sits in the tray, starts with Windows, and Ctrl+Alt+G brings it up over a game.
- Three looks: New Eridu, Dot Matrix, and Pocket.

## Limits

- Steam has no link that starts an update, so Update opens Steam's Downloads page.
- A Modrinth instance opens in the Modrinth App, which can't be told to start one instance.

## Building

Needs Rust and Node 20 or newer.

```
npm install
npm run app                          # dev build with hot reload
node scripts/release.mjs <version>   # signed build, published as a GitHub release
```

`npm run dev` alone serves the UI at localhost:1430 with sample games, for working on the look in a browser.
