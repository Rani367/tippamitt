# The first real run, 29 December 2026

The owner used the installed app on their own Mac for the first time. Setup, permissions, the model and speech all worked. What they said, and what the records show:

1. **"It couldn't do a simple task."** A blank Google Doc was open in Safari, and they asked for "write a short story in this document", three times in different words. Google Docs draws its page as a picture, so the screen text showed no place to write. The only text field in the prompt was Safari's address bar. Tip typed the story into it and pressed Return, seven times over three tries. On the third try it also opened Brave Browser and pressed "Close window" and "Close all" there, closing things that nobody had asked it to touch. It ended as stuck after 94 seconds.
2. **Speech is "alright, not perfect."**
3. **Hands-free should be on by default.**
4. **"The animation when he comes on screen is glitchy."**
5. **Sounds, effects and music** are missing. They should be beautiful, with real instruments.

"Close Safari", said right after that with Brave in front, ran for 15 seconds without a step and was stopped as well.

## What was changed

| | |
|---|---|
| Documents | Google Docs and other pages that draw themselves have a place to write, and stories come from a request of their own. See ARCHITECTURE.md |
| Wandering, closing, circles | New rules, see AUTONOMY.md |
| "Close Safari" | Needs no model. The app comes to the front and quits. If it asks something first, the person decides |
| Speech | Two recognisers together. The second one is fetched quietly once Tip has settled in, on Macs with 24 GB or more whose person speaks only English to him |
| Hands-free | On by default, also once for settings that exist already |
| Entrance | One panel of a fixed size, without a second animation by macOS |

`crates/integration/tests/hands_free.rs` replays the run with the same words, the same document and the same mistakes of the model.

## What only a second real run can show

1. That Google Docs in Safari takes the keys, and that the place to write is found there. Look with `--dev-screen` first.
2. That Holo4 chooses `write`, and that its stories are good.
3. That the entrance is lovely, and not only smooth.
4. Speech with a real voice, and that Tip does not hear himself.
