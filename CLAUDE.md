# Tippamitt

A local-only Mac helper you speak or type to. Tip, a flying squirrel in the notch, does the work. Rust, Tauri and React. Commands and layout are in [README](README.md).

## Where the truth is
- [docs/AUTONOMY.md](docs/AUTONOMY.md): the owner's decisions. It wins over every other file. Read it first.
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md): how it works, and the rules that always hold.
- [docs/DESIGN.md](docs/DESIGN.md): looks and words.
- [docs/FINISH.md](docs/FINISH.md): what is proven and what is still open. Keep it current and honest.

## What the owner wants
- Made for everyone. No model names or technical words on screen, and no needless questions or permissions.
- Tip controls the whole Mac by default.
- Nobody is told that something works on a real Mac until it was seen there. Tests here use a simulated one.
- For an update, quit Tippamitt yourself, without asking: only if it has been idle for a while (`logs/engine.log`), with `kill -TERM` on `Contents/MacOS/tippamitt`, and start it again afterwards.
- No AI attribution or session links in commits or anywhere else.
- **No branches, only `main`.** Commit straight to `main` and push it. Nothing else, here or on GitHub. Whoever needs a copy of their own takes a detached one (`git worktree add --detach FOLDER main`), brings the commits over with `git cherry-pick`, and removes it the same day.
- The design has to be Tip's own world and never a template: "the design is too basic and generic" was about a flat window with a sidebar.

## Traps
- One model at a time: it needs about 20 GB. Start test models only through `.bench/arm.sh`, which also refuses while the app runs. Its process is `tippamitt`, in lower case.
- `evals --tasks fresh` is the sealed exam: never read its tasks or failures, never tune on it. `heldout` was opened on 30 December 2026 and is for practice now.
- After a change to how Tip thinks: `.bench/after.sh LABEL` runs all tests and the practice exams (20 minutes, app closed). A task that differs is only news if it differs three times and the version before does not.
- Limit tuning with the real model to two hours. Longer runs only taught it the exam.
- `.bench/` is outside Git except its scripts. It holds models and results.
- `cargo test` runs its programs one after the other and takes 13 minutes. `.bench/quick-tests.sh` runs all of them side by side.
- A step that waits longer than a second for its first word has lost its place in the engine's memory: compare `cached` in `logs/engine.log`. `.bench/cache.sh` measures it, with `FULL=hold:4608` on a full Mac. A setting that is good on an empty Mac proves nothing.
- In a hidden browser pane no pictures are drawn. Open the pages with `?frames=timer`.
- `tip-sounds/` and `tip-music/` belong to the owner's Codex. Leave them alone.
- Build the app with `crates/app/bundle/build.sh`. The certificate "Tippamitt Dev" keeps the macOS permissions across updates.
- The pretend engine in the tests is kinder than the real one. After a change to requests, start the app and read `logs/engine.log` in its data folder.
- The owner is often away from the Mac. Scripting an app that was not scripted before makes macOS ask for permission there, and everything waits. Let Tip do that step instead (`--dev-say`).
- A test on a pretend Mac proves nothing about AppKit or about what macOS counts as input. Two faults the owner met came from that: every click was shown upside down, and Tip took his own clicks for the owner's.
- When something works in a test and not for the owner, compare the moments in `log show --predicate 'process == "tippamitt"'` with what they did. "Only in full screen" was really "only if one clicks slowly".
- When the owner says "he stops for no reason", read the times in `logs/engine.log` first. Rows of `Cancelled` a second or two apart mean that something keeps interrupting him. Two guesses went wrong before anybody looked.
- Words on screen go through `t()` in the interface and `say!` in Rust, with a draft in `assets/words/he.json`.

## Now
31 December 2026, 22:30: the project is public, with an early preview to download (release v0.1.0, signed with "Tippamitt Dev", not checked by Apple, so macOS asks for "Open Anyway" once). The film, thumbnails and texts for YouTube are in `promo/`, outside Git. Earlier the same day: the main window became Tip's tree, 123 faults were dealt with, and the engine keeps the conversation on the disk while it runs. Seen on the real Mac while filming: a chess move, a poem in TextEdit, a sum in Calculator and light mode, each right the first time and checked, 5 to 12 s. `build.sh --release` waits for the owner's Apple Developer certificate. Not tried: the download on another Mac, a new microphone or headphones, Control twice behind the lock screen, the new end of the tour. Known weak points: about 1 in 60 "done"s in practice tasks is wrong, and 1 in 15 on unseen ones when that was last measured (30 December), answers from several pages are not checked, a click takes about a second, and a spoken "stop" is often missed beside loud talk. FINISH.md has the rest.

Keep this file short. Update "Now" when a piece of work ends, and add a trap only if it cost time.
