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
| Tangerine | `#FF8A5C` | **Only Tip's mitts and what they touch**: the pointer, the target outline, the step in progress, the lines that Tip draws over other apps |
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
             │       [      ●] Stop │      │   [      ○]  Stop  │     │ Text   See you Friday │
             ╰──────────────────────╯      ╰────────────────────╯     │     Don't send   Send │
                                                                      │ [                 ○]  │
                                                                      ╰───────────────────────╯
```

The field is at the bottom in every state, with the microphone in it: on (●) or off (○).

Main window, 1080 x 720, left aligned:

```
 ┌───────────────┬────────────────────────────────────────────┐
 │ Activity      │  Today                                      │
 │ Routines      │  Moved "Design review" to Friday 3 pm       │
 │ Memory        │     4 steps, checked, 9 seconds             │
 │ Apps          │  Drafted a reply to Sam. You sent it.       │
 │ Settings      │                                             │
 │ Tip, asleep   │                                             │
 └───────────────┴────────────────────────────────────────────┘
```

## Listening

Hands-free is on by default. One press of the shortcut opens the microphone. It stays open for the next request, and closes when Tip leaves the screen, after half a minute of silence, or when somebody types. While it is open, Tip is on screen and the result says "I’m still listening." With "Keep listening" turned off, a second press ends the request. Whoever holds the shortcut is listened to for as long as they hold it, whatever the setting and however long they pause, unless the microphone is off. Tip's name opens the microphone just like the shortcut.

## The field and the microphone

Whenever Tip is at the notch there is a place to type: below everything he shows, on the lip of the hollow, the same one all the time. Words and caret stay where they are when he goes on to something else. The microphone button is in the field, and what ends his work ("Stop", "Close") stands beside it. AUTONOMY.md has the owner's rule.

- **Typing closes the microphone.** While he listens, people just begin to type, without a click. With the first letter the button goes off, what was half heard is gone, and Tip takes his sheet and reads along. On a question, a card or a result nothing else changes: it stays until something is sent.
- **Taken back, all is as it was.** Without letters he listens again after 0.6 s, or goes on with his work after 3 s, because many people delete only to begin anew. Whoever looks elsewhere for a second has left. The words stay in the field for as long as he is there, and after that the arrow up brings them back.
- **Sent, the microphone stays off** until its button is pressed. The shortcut then brings the field with the keyboard in it: "What should I do?", or "What should I change?" while there is work, which rests meanwhile. A second press or Escape sends him away. Holding it means nothing.
- **The button** is filled while he listens, and otherwise an outline with a line through it. VoiceOver hears "Microphone, on" or "Microphone, off", and what a press does. One press and he listens at once. What stood in the field is put aside, and the arrow up brings it back. Pressed while he listens, it turns the microphone off and leaves the field.
- **What macOS says about the microphone** matters only to whoever presses the button. Then macOS asks, or System Settings opens at the right place, one line in the panel says so, and he listens as soon as the answer is yes. Nowhere else is a missing microphone mentioned.
- Return sends, Shift and Return makes a new line. From the second line on, the words get the whole width and the buttons stand below them.
- If the shortcut finds the field open but the keyboard elsewhere, it leads back into the field. While Tip asks, it leads to the answer or the card.
- Work goes on when the field is left empty. If there were words in it that were not sent, Tip waits, because one of them may have been "stop".
- When a task is over, the keyboard goes back to the app where the person was, unless Tip still listens: then the next request can be typed as well, without a click. He never takes the keyboard by himself: only the shortcut or a click does that.
- With the microphone off, an empty field goes a second after they look elsewhere, or after a minute and a half. One with words in it stays for five minutes. A result does not go while somebody is at the field below it.
- "Tip's voice" is about how he answers, and has nothing to do with this.

## The shortcut

**Control, Shift and Space**, unless the person picks another one. It can be pressed and held with one hand, is easy to say, works on every keyboard and before any permission, and belongs to nobody.

| Left out | Why |
|---|---|
| Option and Space | ChatGPT, Gemini, Alfred and Raycast. It also types a space that does not break |
| Option twice | Claude. Sticky Keys locks a key that is pressed twice. Can only be heard with a permission |
| Right Command twice | Type to Siri. Small keyboards have no such key. The rest as above |
| Globe and Space | Dictation apps. Many keyboards have no Globe key, and macOS does not offer it for shortcuts |
| Control, Option and Space | VoiceOver presses buttons with it, and macOS changes the keyboard language |

At the start Tip looks whether macOS or another app has the shortcut. If so he takes the next best one (`CANDIDATES` in `shortcut.rs`), and says so once at the notch, in the tour and in Settings. A shortcut of the person's own stays unless he would never hear it. macOS does not tell of apps that share a shortcut, so the widespread ones are known by name.

## The menu bar

"Open Tippamitt", "Ask something" with the shortcut, "Stop" while there is something to stop, what Tip waits for with "Stop waiting", "Settings…" and "Quit Tippamitt". What Tip is doing is in the picture, and in words when the pointer or VoiceOver rests on it. "About Tippamitt" is in the menu of the app and in Settings. With Option held it also shows the technical details.

## When the window closes

Tip stays, in the menu bar and at the notch, because that is where he is used. Most apps would have quit, so the first time he comes out for a moment and says so in one sentence, with the way to quit him. Never again after that. Command Q in the window quits, as everywhere, and nothing of him stays in memory.

A Tip whom nobody has needed for a while gives his memory back. Nothing shows it: he is asleep, as always at rest. If somebody finishes speaking before he is back, he thinks with his acorn as usual and says "I need a moment to wake up. Then I’ll go on." That is no new state and no error.

## The panel

The hollow is drawn inside one clear panel of 900 x 1200 points that never moves or changes size while it is visible. It has no animation of macOS. Clicks go through it wherever the hollow is not. While Tip works it is on the level of the mitt, so that Tip's own clicks pass as well.

## The heads-up

Before something final that the person asked for, the companion shows one line, "Sending to Sam", and a tangerine line that runs down for two seconds, with Stop beside it. Tip holds out the mitt, ready to press. No amber, because nobody is being asked. Then it happens. Amber cards are rare: only for something final that the person did not ask for. See AUTONOMY.md.

## Onboarding: up the tree

**The scene is 3D, in the same world as Tip.** The tree, branches, leaves, ground and forest are modelled in Blender and share Tip's light, softness and materials, so that he stands on a real branch, casts a shadow on it and can pass behind the trunk. A flat backdrop behind a 3D Tip is wrong. The scene is drawn live with three.js in the same WebGL context as Tip, with its lighting baked into textures, and the camera really climbs. Text, buttons, the trail and the drawings of System Settings stay flat and crisp, on calm areas of the scene where they are easy to read. The rule against gradients and glow is about interface surfaces. Natural light and shade in the scene are welcome, and light bloom, lens flare and sparkle are not.

One continuous scene, never a slideshow. A tall tree at dusk, with the camera climbing as the person moves on. Tip starts at the foot of the trunk and ends in the real notch. Climbing, never falling. No sky-diving, parachute or cloud imagery.

1. **Start, at the foot of the tree.** Tip notices the pointer and follows it with his eyes. "Hi, I’m Tip. I can use your Mac for you." One button: "Climb up".
2. **Settling in.** How much room he needs, that everything stays on this Mac, and one button. No names, sizes of parts, sources or choices, see "For everyone" in AUTONOMY.md. Acorns fall into his store while it goes on, and the climb never waits for it. A lost connection, a damaged file and a full disk are dealt with without a question. On a phone's internet he waits for Wi-Fi, unless the person says that he need not.
3. **Your yes.** Microphone, screen and control of the Mac together at a single stop, with one button that walks through them in order. Whole-Mac access is the main route, with an exact drawing of the macOS 27.3 screens and its warnings, so that nothing surprises the person. Choosing single apps is a small link. Detect each grant live and move on without a click. Beside the big button stands "I’d rather type", a plain way past the microphone: it stays off, macOS is not asked for it, and its button waits in the field at the next stop. See AUTONOMY.md.
4. **Say hello.** The headline widens with the person's voice. Typing works just as well.
5. **Try it.** A practice window inside ours. Tip does one small job, then sends a pretend message with a two-second heads-up, then the person moves the mouse and Tip lets go at once.
6. **Home.** The person learns the shortcut and Esc twice to stop. The words follow the setting for listening. What is still missing is the big button here. Tip leaps out of the top of the window and lands in the notch.

Every step can be skipped and repeated, works from the keyboard and VoiceOver, and picks up where it stopped. "Skip to the end" leads to Home.

## Motion

Springs, so that any state can interrupt any other without a jump.

| Moment | Motion |
|---|---|
| Hollow opens | Width first, then height. Stiffness 420, damping 34. Tip's eyes come over the rim, he leans out, and his feet and tail swing over last |
| Listening | Ears and headline follow the live voice. Perfectly still in silence |
| Reading | While somebody types, or the microphone is off. Both mitts on a sheet, eyes on the words as they are written |
| Thinking | Tip rolls an acorn between its mitts. Never a fake progress bar |
| Acting | Tip glides on a curved path, the outline snaps to the real control, a short label says what is next, then one pat of the mitt on the real click |
| Asking | One change to amber, palms up, then **complete stillness**. Tip never points at "Send" |
| Person takes over | Tip lets go within 120 ms, mitts up |
| Done | One clap, about 600 ms |
| Teaching | The mitt draws a loop around the control and rests beside it. A fern tick shows that the person has done it |
| Waiting for its name | One ear up, breathing. The microphone is on, so never asleep |
| Stuck | Ears droop, holds up the dropped acorn, next to a plain fix |
| Asleep | Curled up in its tail. Only when the microphone is truly off |

With Reduce Motion: cross-fades of 120 ms, still poses, and the target outline stays.

## Sound

Small sounds of real instruments and wood, 44 in all: a pat for each click, a rising breath before something final, a harp chord when it is done. [effects.md](../assets/sound/effects.md) says when each one plays and when none may. The tour has music that climbs along, and a forest at night under it. One switch for the sounds, one for the music. Silent in calls, in a Focus, beside VoiceOver and while the screen is shared.

## Words

Plain verbs, sentence case, short. Say what happens: "Send", "Don't send", "Stop", "Allow for this task". The button and the result use the same verb. Errors say what happened and what to do next, and never apologise. Never claim a result that was not checked: say "Sent, but I could not confirm it".
