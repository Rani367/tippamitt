# Tippamitt

A voice-driven agent that operates your Mac, and runs entirely on it. You say it, Tip does it.

Tip is a small flying squirrel with oversized mitts who lives in the Mac's notch. Speech, vision and planning all run locally. After the model download, the app itself uses no network.

**Status: in development.** It has only been tested against simulated apps, and has not run on a real desktop yet.

## Layout

| Path | What it is |
|---|---|
| `crates/contract` | Shared types and traits |
| `crates/policy` | Decides when Tip acts, gives a heads-up or asks |
| `crates/harness` | The agent: prompt, steps, checks, fast commands |
| `crates/control` | Reads and operates macOS |
| `crates/engine` | Models, downloads and the inference engines |
| `crates/voice` | Listening and speaking |
| `crates/app` | The Tauri app, installer and bundle |
| `crates/evals` | A simulated Mac and the task exam |
| `crates/integration` | Tests across crates |
| `ui` | The interface: companion, onboarding and main window |
| `assets` | Tip and the forest, as Blender scripts and exports |
| `.bench` | Benchmark scripts. Models and results stay out of Git |

Read [AUTONOMY](docs/AUTONOMY.md), [ARCHITECTURE](docs/ARCHITECTURE.md) and [DESIGN](docs/DESIGN.md) first.

## Run it

Needs macOS on Apple silicon, Rust, Node and Xcode.

```bash
cd ui && npm install && npm run build
```

Demo with scripted sessions, which controls nothing:

```bash
TIPPAMITT_DEMO=1 cargo run -p app
```

Build, sign and install a development copy:

```bash
crates/app/bundle/build.sh
```

## Test

```bash
cargo test --workspace
```

```bash
cd ui && npm run check && npm test
```
