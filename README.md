<p align="center">
  <a href="https://github.com/Rani367/tippamitt/releases/latest/download/tippamitt-teaser.mp4"><img src="docs/media/tip.webp" width="800" alt="Tip, a small flying squirrel with orange mitts, climbs out of the notch of a MacBook and glides towards you"></a>
</p>

# Tippamitt

A helper for your Mac that you speak or type to. You say it, Tip does it: he opens apps, clicks, types and reads what is on the screen, in the apps you already have.

**[Download the early preview](https://github.com/Rani367/tippamitt/releases)** · [Watch the film](https://github.com/Rani367/tippamitt/releases/latest/download/tippamitt-teaser.mp4) · [Privacy](docs/PRIVACY.md)

Tip is a small flying squirrel with oversized mitts who lives in the Mac's notch. Everything he thinks with runs on your Mac. Tippamitt itself sends nothing of what you say, type or have on your screen anywhere. It uses the network only to fetch what Tip runs on: his model, better speech parts and, through macOS, speech recognition for your languages. If you ask for something on the web, he uses your browser for it, as you would. [PRIVACY](docs/PRIVACY.md) has the details.

<p align="center">
  <img src="docs/media/chess.jpg" width="49%" alt="Tip has moved a white pawn from e2 to e4 in the Chess app">
  <img src="docs/media/done.jpg" width="49%" alt="The panel at the notch says: The white pawn has been moved from e2 to e4. Checked.">
</p>

## Install the early preview

1. Download the `.dmg` from [Releases](https://github.com/Rani367/tippamitt/releases), open it and drag Tippamitt into Applications.
2. Open it. **macOS will say that it could not check the app,** because this preview has not been through Apple's check yet. Open System Settings, then Privacy & Security, scroll down and press "Open Anyway". This is needed once. Only do it if the file came from this page.
3. Tip shows you the rest. He fetches his model himself, which takes a while: see below for how much room he needs.

## Status

**An early preview, not a finished app.** Tip has mostly been tested on a simulated Mac, and only some of it was seen on a real one, all of it on a single Mac with an M5. He makes mistakes, and now and then he says that something is done when it is not. By default he does what you asked for without asking again, also when that is sending or deleting, with two seconds to stop him: press Esc twice. Begin with something that you can undo. [FINISH](docs/FINISH.md) says what is shown and what is not.

If Tip makes you smile, a star helps others to find him.

## What it needs

- A Mac with Apple silicon and macOS 15 or later. Each step is about three times faster on an M3 or newer with macOS 26.4 or later.
- 16 GB of memory at least. With 24 GB or more Tip gets a much more capable model.
- Free disk space for the model: about 7 GB on a Mac with 16 GB of memory, 21 to 28 GB with 24 or 32 GB, and up to 56 GB on the largest ones.
- Your yes to three things that macOS asks about: the microphone, seeing the screen, and control of your apps. Without the microphone you type to him.

"Remove Tippamitt" in the settings deletes the app and everything it has kept.

## Layout

| Path | What it is |
|---|---|
| `crates/contract` | Shared types and traits |
| `crates/policy` | Decides when Tip acts, gives a heads-up or asks |
| `crates/harness` | The agent: prompt, steps, checks, fast commands |
| `crates/control` | Reads and operates macOS |
| `crates/engine` | Models, downloads and the inference engines |
| `crates/voice` | Listening and speaking |
| `crates/sound` | Tip's sounds and the music of the tour |
| `crates/app` | The Tauri app and its bundle |
| `crates/evals` | A simulated Mac and the task exam |
| `crates/integration` | Tests across crates |
| `ui` | The interface: companion, onboarding and main window |
| `assets` | Tip and the forest (Blender scripts and exports), sounds, music and translations |
| `.bench` | Benchmark scripts. Models and results stay out of Git |

Read [AUTONOMY](docs/AUTONOMY.md), [ARCHITECTURE](docs/ARCHITECTURE.md) and [DESIGN](docs/DESIGN.md) first.

## Build it

Needs macOS on Apple silicon, Xcode with the macOS 26 SDK or later, Rust from [rustup](https://rustup.rs), Node and CMake.

```bash
cd ui && npm ci && npm run build
```

Demo with scripted sessions, which controls nothing:

```bash
TIPPAMITT_DEMO=1 cargo run -p app
```

Build, sign and install a copy for this Mac. The first time it downloads about 150 MB of engines and voice files:

```bash
crates/app/bundle/build.sh
```

A copy for others is a disk image that Apple has checked. It needs a Developer ID certificate, and without one the script says so and stops. `--rehearse` does everything except what needs Apple:

```bash
crates/app/bundle/build.sh --release DIR
```

## Test

```bash
cargo test --workspace
```

The same tests side by side, which is much faster:

```bash
.bench/quick-tests.sh
```

```bash
cd ui && npm run check && npm test
```

GitHub runs those that need no permissions, no speech and no model when somebody starts them there by hand.

The task exam, here with a scripted planner instead of a model. `--tasks features` has dragging, waiting, lessons, memory, routines and languages. `--tasks fresh` is for a final measurement only: nobody who works on the harness, the policy or the prompt may read those tasks.

```bash
cargo run -p evals -- run --label try --planner reference --tasks features
```

## Licence

[Apache License 2.0](LICENSE). The engines, voice models, fonts and libraries in the app have licences of their own. "About Tippamitt" opens all of them, and `crates/app/bundle/notices.mjs` collects them.
