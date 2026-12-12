# Mascot Maker

Tools for [Shiori](https://github.com/lennmoe/shiori): make a desktop mascot from the visual novel you're reading.

Open a game's folder, pull out its character sprites and voice lines, put a sprite together, give each moment (when you click it, when it greets you…) a few voices and lines, then send the finished mascot straight to Shiori.

## What it does

1. **Find files**: point it at the game's folder. It opens the game's archives and lists every picture, sound and script inside, with previews.
2. **Make the sprite**: stack a body and an expression, move them into place, remove a flat background colour, and save the result.
3. **Pick voices**: it reads the game's scripts to find which line each voice file says and who says it, then groups the voices by character so you can play them and pick favourites.
4. **Finish & send**: name the mascot, check what it says in each moment, and press **Send to Shiori** (or export a `.shiorimascot` file).

## Supported games

| Engine | Pictures & sounds | Voice → line matching |
| --- | --- | --- |
| Ren'Py (`.rpa`, including Ren'Py 8) | ✓ (read natively) | ✓ from compiled `.rpyc` scripts |
| BGI / Ethornell (`.arc`) | ✓ | ✓ from compiled scripts |
| Kirikiri / Kirikiri Z (`.xp3`) | ✓ (pick the game for encrypted archives), layered `.pimg` pictures | ✓ from `.ks` and compiled `.scn` scripts |
| CMVS / Purple Software (`.cpz`) | ✓ | ✓ from compiled `.ps3` scripts |
| Nitro+ Mware (`.npk`, JAST and Steam releases like Muramasa, DRAMAtical Murder, Togainu no Chi) | ✓ (read natively, the key is found automatically) | ✓ from compiled `.nut` scripts |
| Anything else [GARbro](https://github.com/crskycode/GARbro) opens (Siglus, CatSystem2, Majiro, NScripter, Artemis, QLIE…) | ✓ | only when the scripts are plain text |

Archive reading for most engines comes from GARbro-Mod. Mascot Maker downloads it on first launch and keeps it in its own folder.

Some Kirikiri games use a key GARbro doesn't have yet, often after a Steam update. For those, **Collect while playing** starts the game with [KrkrDump](https://github.com/crskycode/KrkrDump) and saves every file the game opens. Play the scenes you want, close the game, and the files show up as "Collected while playing". Steam games need Steam to be open.

Nitro+ `.npk` archives open on their own: the keys for the JAST and Steam releases come from [MwareStuff](https://github.com/marcussacana/MwareStuff) (public domain).

## Install

Grab the installer from the [latest release](https://github.com/lennmoe/mascot-maker/releases/latest). Windows only.

The app checks for a new release every time it starts and offers to update itself.

## Build from source

You need [Node.js](https://nodejs.org), [Rust](https://rustup.rs) and the .NET Framework 4 that ships with Windows.

```sh
npm install
npm run dev      # run it
npm run build    # make the installer
```

Tests: `cd src-tauri && cargo test`.

## Releasing

Releases are built by GitHub Actions ([`.github/workflows/release.yml`](.github/workflows/release.yml)):

1. Bump `version` in `src-tauri/tauri.conf.json`.
2. Commit, then tag and push: `git tag v0.3.3 && git push origin v0.3.3`.
3. The workflow builds the installer, signs the update, publishes the release with only the installer, and pushes `latest.json` to the `updates` branch. Installed copies pick it up on their next launch.

The update signing key must be in the repo secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.
