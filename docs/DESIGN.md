# Tippamitt design

To "tip your mitt" is to show your hand before you play it. Tip shows what it is about to do, then does it.

**Tip** is a small flying squirrel with oversized mitts. It is a careful, cheerful house guest: quick with its hands, never pushy, and it owns its mistakes. It never guilts, begs or celebrates itself.

## Tip is a 3D character

Tip is modelled and rigged in Blender and rendered live in the app, so he can turn, lean, squash and look at things at any moment. The flat vector drawing in `ui/src/shared/tip/rig.ts` is only a stand-in while the model is made. Do not polish it.

- **Source of truth:** scripts and `.blend` files in `assets/tip/`. Everything the app uses is exported from them.
- **In the app:** one glTF model with a skeleton and shape keys, drawn with three.js, bundled locally. It is driven by the same poses, springs and gestures as the stand-in, through the same `Tip` class. Code outside `ui/src/shared/tip` must not know or care how Tip is drawn.
- **Small and native uses:** the menu bar, sizes under 48 px and the mitt that acts as the pointer are images rendered from the same model, simplified by hand where needed.
- **Shape:** a big round head, small egg body, round ears, a wide flat paddle tail, and mitts about 1.4 times too large. The skin between wrist and ankle must read clearly when he glides. Resting mitts must read as mitts, not as a heart.
- **Cost:** 120 fps on a base M1 while moving, one shared WebGL context, and no drawing at all when nothing moves.
- **Fallback:** if WebGL is unavailable, use still renders of each pose.

## The one bold idea: the notch is the hollow

Tip lives in the Mac's notch. The companion panel grows out of the notch as a tree hollow, and Tip leans out of it. On a display without a notch, the same hollow hangs from the top edge of the screen. When Tip acts, it leaves the hollow and its mitt becomes the pointer on the desktop. An empty hollow means Tip is out working. When there is nothing to do, nothing is on screen.

Everything else stays quiet so that this reads.

## Colour has a job

| Name | Hex | Job |
|---|---|---|
| Dusk | `#27324E` | Main dark ground, text on light |
| Fog | `#DCE5EF` | Main light ground, text on dark |
| Fur | `#5B6A92` | Tip, secondary shapes, quiet controls |
| Tangerine | `#FF8A5C` | **Only Tip's mitts and what they touch**: the pointer, the target outline, the step in progress |
| Amber | `#F6B73C` | **Only when Tip is waiting for the person.** It fills the whole panel |
| Fern | `#2F8F7A` | Verified results, and "stays on this Mac" |

Mascot-only tints: belly `#FFF1DC`, cheeks `#FFB59E`, line `#1C2233`. The hollow itself is pure black, so that it joins the physical notch.

- Tangerine never appears on an ordinary button. Primary buttons are dusk on fog, or fog on dusk.
- Text on tangerine and amber is dusk. Check every pair at 4.5:1, and use a darker or lighter step of the same hue where it fails.
- Every state also has its own pose and its own words. Colour is never the only signal.
- Light and dark follow the system.

## Type

- **Anybody** (variable, widths 50 to 150) for headlines and live speech. The words widen with the person's voice. This is the only typographic trick.
- **Atkinson Hyperlegible Next** (variable) for everything else. Many people will use this app because they cannot use their hands, or cannot see small text well.
- Interface text 14 px, body 16 px, minimum 12 px. Headlines 28, 40 and 56 px. Sentence case everywhere. No all-caps labels, no monospaced decoration, no eyebrow text above headings.

## Shape and surface

- Shapes come from the mascot: the hollow (a wide arch), the membrane (a soft square with slightly concave sides) and the paddle tail. Panels use the hollow shape. Lists are plain rows with space between them, not cards.
- Flat, opaque colour. No gradients, glows, glass, sparkles or orbs. One short shadow, only under things that float above the desktop.
- Radius follows size: 6 for controls, 14 for sheets, and the hollow's own curve for the companion.

## Layout

Companion, seen at the top centre of the screen:

```
 resting     listening                     driving                    asking
 [notch]     ╭[notch]──────────────╮      ╭[notch]─────────────╮     ╭[notch]──────────────╮
             │ Tip   "Move the 3pm  │      │ (empty) Opening    │     │ Tip    Send this?     │
             │       to Friday…"    │      │         Calendar   │     │ To     sam@acme.test  │
             ╰──────────────────────╯      │              Stop  │     │ Text   See you Friday │
                                           ╰────────────────────╯     │     Don't send   Send │
                                                                      ╰───────────────────────╯
```

Main window, 1080 x 720, left aligned:

```
 ┌───────────────┬────────────────────────────────────────────┐
 │ Activity      │  Today                                      │
 │ Apps          │  Moved "Design review" to Friday 3 pm       │
 │ Models        │     4 steps, checked, 9 seconds             │
 │ Settings      │  Drafted a reply to Sam. You sent it.       │
 │               │                                             │
 │ Tip, asleep   │                                             │
 └───────────────┴────────────────────────────────────────────┘
```

## Listening

Hands-free is on by default. One press of the shortcut opens the microphone. It stays open for the next request, and closes when Tip leaves the screen or after half a minute of silence. While it is open, Tip is on screen and the result says "I’m still listening." Holding the shortcut to talk is a setting.

## The panel

The hollow is drawn inside one clear panel of 900 x 1200 points that never moves or changes size while it is visible. It has no animation of macOS. Clicks go through it wherever the hollow is not. While Tip works it is on the level of the mitt, so that Tip's own clicks pass as well.

## The heads-up

Before something final that the person asked for, the companion shows one line, "Sending to Sam", and a tangerine line that runs down for two seconds, with Stop beside it. Tip holds out the mitt, ready to press. No amber, because nobody is being asked. Then it happens. Amber cards are rare: only for something final that the person did not ask for. See AUTONOMY.md.

## Onboarding: up the tree

**The scene is 3D, in the same world as Tip.** The tree, branches, leaves, ground and forest are modelled in Blender and share Tip's light, softness and materials, so that he stands on a real branch, casts a shadow on it and can pass behind the trunk. A flat backdrop behind a 3D Tip is wrong. The scene is drawn live with three.js in the same WebGL context as Tip, with its lighting baked into textures, and the camera really climbs. Text, buttons, the trail and the drawings of System Settings stay flat and crisp, on calm areas of the scene where they are easy to read. The rule against gradients and glow is about interface surfaces. Natural light and shade in the scene are welcome, and light bloom, lens flare and sparkle are not.

One continuous scene, never a slideshow. A tall tree at dusk, with the camera climbing as the person moves on. Tip starts at the foot of the trunk and ends in the real notch. Climbing, never falling. No sky-diving, parachute or cloud imagery.

1. **Foot of the tree.** Tip notices the pointer and follows it with its eyes. "Hi, I'm Tip. I can use your Mac for you." One button: "Climb up".
2. **It stays here.** The network is off after setup. Shows the real model name, size and source before anything downloads.
3. **A model for this Mac.** Reads the chip and memory, recommends one, and says what to expect in plain words. The download carries on in the background, with a real rate and time left. The climb never waits for it.
4. **One stop for what macOS insists on.** Microphone, screen and control of the Mac together at a single stop, with one button that walks through them in order. Whole-Mac access is the main route, with an exact drawing of the macOS 27.3 screens and its warnings, so that nothing surprises the person. Choosing single apps is a small link. Detect each grant live and move on without a click. See AUTONOMY.md.
5. **Say hello.** The headline widens with the person's voice. Typing works just as well.
6. **Try it.** A practice window inside ours. Tip does one small job, then sends a pretend message with a two-second heads-up, then the person moves the mouse and Tip lets go at once.
7. **Home.** The person learns the shortcut and Esc twice to stop. Tip leaps out of the top of the window and lands in the notch.

Every step can be skipped, repeated and left, works from the keyboard and VoiceOver, and picks up where it stopped.

## Motion

Springs, so that any state can interrupt any other without a jump.

| Moment | Motion |
|---|---|
| Hollow opens | Width first, then height. Stiffness 420, damping 34. Tip's eyes come over the rim, he leans out, and his feet and tail swing over last |
| Listening | Ears and headline follow the live voice. Perfectly still in silence |
| Thinking | Tip rolls an acorn between its mitts. Never a fake progress bar |
| Acting | Tip glides on a curved path, the outline snaps to the real control, a short label says what is next, then one pat of the mitt on the real click |
| Asking | One change to amber, palms up, then **complete stillness**. Tip never points at "Send" |
| Person takes over | Tip lets go within 120 ms, mitts up |
| Done | One clap, about 600 ms |
| Stuck | Ears droop, holds up the dropped acorn, next to a plain fix |
| Asleep | Curled up in its tail. Only when the microphone is truly off |

With Reduce Motion: cross-fades of 120 ms, still poses, and the target outline stays.

## Sound

Short wooden taps under 180 ms: listening (two, rising), needs you (two, apart), done (one, low), stopped (one, muted). Off while the microphone records. Can be muted.

## Words

Plain verbs, sentence case, short. Say what happens: "Send", "Don't send", "Stop", "Allow for this task". The button and the result use the same verb. Errors say what happened and what to do next, and never apologise. Never claim a result that was not checked: say "Sent, but I could not confirm it".
