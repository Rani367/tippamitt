# Tippamitt design

To "tip your mitt" is to show your hand before you play it. Tip shows what it is about to do, then does it.

**Tip** is a small flying squirrel with oversized mitts. It is a careful, cheerful house guest: quick with its hands, never pushy, and it owns its mistakes. It never guilts, begs or celebrates itself.

## Tip is a 3D character

Tip is modelled and rigged in Blender and rendered live in the app, so he can turn, lean, squash and look at things at any moment. The flat vector drawing in `ui/src/shared/tip/rig.ts` is only a stand-in while the model is made. Do not polish it.

- **Source of truth:** scripts and `.blend` files in `assets/tip/`. Everything the app uses is exported from them.
- **In the app:** one glTF model with a skeleton and shape keys, drawn with three.js, bundled locally. It is driven by the same poses, springs and gestures as the stand-in, through the same `Tip` class. Code outside `ui/src/shared/tip` must not know or care how Tip is drawn.
- **Small and native uses:** the menu bar, sizes under 48 px outside the hollow and the mitt that acts as the pointer are images rendered from the same model, simplified by hand where needed.
- **Shape:** a big round head, small egg body, round ears, a wide flat paddle tail, and mitts about 1.4 times too large. The skin between wrist and ankle must read clearly when he glides. Resting mitts must read as mitts, not as a heart.
- **Cost:** 120 fps on a base M1 while moving, one shared WebGL context, and no drawing at all when nothing moves.
- **Fallback:** if WebGL is unavailable, use still renders of each pose.

## The one bold idea: the notch is the hollow

Tip lives in the Mac's notch. The companion panel grows out of the notch as a tree hollow, and Tip leans out of it. While he works it is no more than a strip. On a display without a notch, the same hollow hangs from the top edge of the screen. When Tip acts, it leaves the hollow and its mitt becomes the pointer on the desktop. A mitt in the strip instead of him means Tip is out working. When there is nothing to do, nothing is on screen.

The main window is the same tree from the inside, see "The main window". The owner, about the flat window with a sidebar that was there before: "the design is too basic and generic." Everything else stays quiet so that these two read.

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
- Interface text 14 px, body 16 px, minimum 12 px. Headlines 28, 40 and 56 px, and 18 to 22 px at the notch, where room is short. Sentence case everywhere. No all-caps labels, no monospaced decoration, no eyebrow text above headings.

## Shape and surface

- Shapes come from the mascot: the hollow (a wide arch), the membrane (a soft square with slightly concave sides) and the paddle tail. Panels use the hollow shape. Lists are plain rows with space between them, not cards.
- **Everything that can be pressed has a lip,** 3 points along its lower edge, like the lip of the hollow and the caps of the keys (`--lip`). It goes down when it is pressed. No outlines around buttons.
- Flat, opaque colour. No gradients, glows, glass, sparkles or orbs on what belongs to the interface. One short shadow, only under things that float above the desktop. The forest has natural light, and the mist in it is part of the forest.
- Radius follows size: 6 for fields, 10 for buttons and boards, 14 for sheets, and the hollow's own curve for the companion.

## Layout

Companion, seen at the top centre of the screen:

```
 resting     working                    pointed at                 listening
 [notch]   ╭Tip  [notch] Stop ╮       ╭Mitt [notch] Stop╮        ╭       [notch] Stop     ╮
           ╰  Opening Calendar╯       │  Opening Calendar│        │ Tip  Move the 3pm to…  │
                                      │  ✓ Found "Review"│        │      [            ●]   │
                                      │ [             ○] │        ╰────────────────────────╯
                                      ╰──────────────────╯
 about to send              asking                         done
 ╭     [notch] Stop  ╮      ╭ Tip   [notch]          ╮     ╭       [notch] Close     ╮
 │ Tip Sending to Sam│      │       Send this?       │     │ Tip  Moved it to Friday │
 ╰     ▬▬▬▬▬▬▬▬▬▬────╯      │ To    sam@acme.test    │     │      ✓ Checked          │
                            │ Text  See you Friday   │     │      [            ○]    │
                            │  Don't send   Send     │     ╰─────────────────────────╯
                            │ [                  ○]  │
                            ╰────────────────────────╯
```

The microphone is in the field: on (●) or off (○). "The panel" has the sizes.

## The main window

**The app is Tip's tree.** The tour ends in the hollow at its top, and there the app opens: the evening stays, only the words change. It is the same live scene (`Climb` in `ui/src/onboarding/climb.ts`), dusk in dark mode and early morning in light mode.

```
 1080 x 720
 ┌──────────────────────────────┬──────────────────────────┐
 │ Activity                     │  bough      [Activity] ◖ │
 │                              │     ╭─────╮ [Routines] ○ │
 │ Today                        │     │hollow│    [Apps] ○ │
 │ ✓ Moved "Design review"      │     │ Tip  │  [Memory] ○ │
 │   to Friday, 3 pm            │     ╰─────╯ [Settings] ○ │
 │   9:17, 4 steps, checked     │                          │
 │ ○ Sent the reply to Sam      │  trunk    ┌────────────┐ │
 │                              │           │ Asleep     │ │
 └──────────────────────────────┴───────────┴────────────┴─┘
```

- **Every page is a place on the tree,** from top to bottom: Activity in the hollow, Routines and Apps on two boughs, Memory beside the store in the trunk, Settings on the ground. Whoever chooses another page sees Tip climb there. The words are there at once and wait for nothing.
- **The store holds an acorn for each thing that Tip was told,** up to ten. A note that is added while he sits there makes him throw one in.
- **The way up and down** is the trail of the tour, with his mitt where the person is. Bark, leaves and sky are behind it, so each name hangs on a board of its own.
- **Tip lives there.** He is asleep at rest, awake when he listens, and his place is empty while he is out on the desktop. A sign beside him says how he is and what he lacks, with one button.
- **The words stand in the mist** on the calm side, which is thick enough for 4.5:1 over every place of the forest. Where the column is wider than in the tour, the tree moves over for it, so Tip never sits behind a switch.
- The newest thing he did is set as a headline, because that is what most people open the window for.
- Nothing of it can be heard, the picture moves less with the pointer than in the tour, and **at rest nothing is drawn**: the leaves stir for 24 s after he has moved, and then the scene costs nothing.
- Without the graphics card the still pictures of the tour take its place. With Reduce Motion he fades from place to place.

## Listening

Hands-free is on by default. One press of the shortcut opens the microphone. It stays open for the next request, and closes when Tip leaves the screen, after half a minute of silence, or when somebody types. While it is open, Tip is on screen and the result says "I’m still listening." While he works, a small microphone stands in front of what he is doing for as long as it is open, and words count only if they are for him: "stop", "wait", his name, or what he should do differently. Where others are talking as well he is stricter, and his name in front makes anything count. With "Keep listening" turned off, a second press ends the request. Whoever holds the shortcut is listened to for as long as they hold it, whatever the setting and however long they pause, unless the microphone is off. Tip's name opens the microphone just like the shortcut.

**While the Mac plays something aloud, he does not listen by himself.** A film would talk to him all the time. The small microphone has a line through it then, and the field below a question or a result says "I’m not listening while this plays." The shortcut and the button open it as ever, Escape twice and "Stop" stop him, and afterwards it opens by itself. With headphones nothing changes.

## The field and the microphone

Whenever Tip is at the notch there is a place to type: below everything he shows, on the lip of the hollow, the same one all the time. Words and caret stay where they are when he goes on to something else. The microphone button is in the field, and what goes on with his work ("Carry on", "Try again") stands beside it. AUTONOMY.md has the owner's rule.

- **While he works the field is folded in,** because the screen is needed for something else: when he thinks, acts, announces, teaches and looks on. It is one press of the shortcut, one click on the strip or a pointer that rests there away. Whoever has the keyboard in the hollow just types, and VoiceOver and the Tab key find the field all the time. See "The panel".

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

**Control twice**, unless the person picks another one. The owner: "the shift+control+space bind is wayyy too long, should be something like double-tap control". Hold the second tap to talk for as long as it is held. Only two short taps with nothing else pressed count (`app/src/taps.rs`). It needs no permission. Control, Shift and Space goes on working beside it, and is what the settings call it. If dictation of macOS has Control twice, Tip takes the next one in the list. Settings refuses it then and says why. Behind the lock screen and while another shortcut is set, nobody looks at the keys.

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

**It hides as little of the screen as it can.** The owner: "it should hide less of the screen." It lies over the tabs, the address bar and the tools of the very app that he works in. Sizes in points at normal text size, with a notch of 185 x 32 in them:

| | Size | |
|---|---|---|
| Working, thinking | 301 x 62, or 300 x 34 without a notch | The strip. Tip or his mitt on the left of the notch, Stop on the right, one line below |
| The same, pointed at | 301 x 137 | The whole sentence, the step before, the field. No wider than the strip |
| Listening, typing | 440 x 117 | Each further line of what was said adds 24 |
| Heads-up | 301 x 86 | As wide as the strip |
| Done, stuck, waiting, paused | 420 x 115 to 151 | One or two lines and the field |
| A question | 420 x 137 | |
| A lesson | 360 x 106 | The step, and its two buttons beside its number |
| A long answer | 420 x 288 | Never larger |
| A card | 440 x 333 or more | Everything that has to be seen before a yes |

- **The strip belongs to the notch.** Each side of it is no wider than Tip or "Stop", because menus are on the left and status items on the right. Two others were drawn: a belt right below the notch leaves the menu bar alone, but wastes the room beside the notch and is as deep. Sleeves beside the notch hide nothing of the app, but cover 150 points of menus and have room for two words.
- **It grows** when a pointer rests on it for 0.16 s, when somebody clicks it, when the keyboard comes to it and with the first letter. It shrinks half a second after the pointer has left, when the keyboard goes, and after 8 s under a pointer that somebody has forgotten there. New work begins small, wherever pointer and keyboard are.
- **While he works it only grows downwards.** The strip, the strip that is pointed at and the heads-up are equally wide. So the first line, Tip and above all Stop stay exactly where they are. Below them comes the field, across the whole width.
- **The way out is one button** ("Stop", "Close", "Stop waiting"), right of the notch, and it hangs on the notch and not on the edge of the hollow. It never moves, whatever the hollow does, so whoever aims at it hits it. Where there is no notch it hangs on the right edge, and stays in its place for as long as he works. It is the same button from one state to the next, so the focus stays on it. A card has none: "Don't send" is its way out.
- **Tip is as small as his face can be and still say what it has to.** 84 points with a question, 80 wherever he has something to tell, 72 on a card, 62 with a heads-up, 54 beside a single line and below a long answer. He is alive in each of them and is never a still picture.
- **All of Tip is on the display, and he covers no words.** On a card he sits on the sheet, and the title above it is as high as he needs, whatever the notch and the text size. Where the strip is lower than he is, his feet hang over its lip.
- **All of it moves in one piece.** Words, field and Tip hang on the edges of the hollow, and one spring moves them.
- **A button stands beside the sentence that it belongs to,** and gets a row of its own only where the sentence would become too narrow to read.
- **A result says what happened,** and right behind it whether it was checked. How many steps and seconds it took is for VoiceOver, for a pointer that rests there, and for the Activity page. A long answer is set like a text and has the whole width, with Tip beside the field below it. It shows seven lines, says that there are more, and scrolls.
- **A result goes once it can have been read:** 2 s and half a second for each word, at least 4 s. One that was not checked stays for 14 s at least.

The hollow is drawn inside one clear panel of 720 x 1200 points that never moves or changes size while it is visible. It has no animation of macOS. Clicks go through it wherever the hollow is not. While Tip works it is on the level of the mitt, so that Tip's own clicks pass as well, also those under the strip. The shell tells the page when the pointer is over the hollow, because WebKit only sees it while its window has the keyboard. What Tip does with the pointer is no news.

## The heads-up

Before something final that the person asked for, the companion shows one line, "Sending to Sam", and a tangerine line that runs down for two seconds, with Stop beside it. Tip holds out the mitt, ready to press. No amber, because nobody is being asked. Then it happens. Amber cards are rare: only for something final that the person did not ask for. See AUTONOMY.md.

## Onboarding: up the tree

**The scene is 3D, in the same world as Tip.** The tree, branches, leaves, ground and forest are modelled in Blender and share Tip's light, softness and materials, so that he stands on a real branch, casts a shadow on it and can pass behind the trunk. A flat backdrop behind a 3D Tip is wrong. The scene is drawn live with three.js in the same WebGL context as Tip, with its lighting baked into textures, and the camera really climbs. Text, buttons, the trail and the drawings of System Settings stay flat and crisp, on calm areas of the scene where they are easy to read. The rule against gradients and glow is about interface surfaces. Natural light and shade in the scene are welcome, and light bloom, lens flare and sparkle are not.

One continuous scene, never a slideshow. A tall tree at dusk, with the camera climbing as the person moves on. Tip starts at the foot of the trunk and ends in the real notch. Climbing, never falling. No sky-diving, parachute or cloud imagery.

1. **Start, at the foot of the tree.** Tip notices the pointer and follows it with his eyes. "Hi, I’m Tip. I can use your Mac for you." One button: "Climb up".
2. **Settling in.** How much room he needs, that everything stays on this Mac, and one button. No names, sizes of parts, sources or choices, see "For everyone" in AUTONOMY.md. Acorns fall into his store while it goes on, and the climb never waits for it. A lost connection, a damaged file and a full disk are dealt with without a question. On a phone's internet he waits for Wi-Fi, unless the person says that he need not.
3. **Your yes.** Microphone, screen and control of the Mac together at a single stop, with one button that walks through them in order. Whole-Mac access is the main route, with an exact drawing of the macOS 27.3 screens and its warnings, so that nothing surprises the person. Choosing single apps is a small link. Detect each grant live and move on without a click. Beside the big button stands "I’d rather type", a plain way past the microphone: it stays off, macOS is not asked for it, and its button waits in the field at the next stop. See AUTONOMY.md.
4. **Say hello.** The headline widens with the person's voice. Typing works just as well.
5. **Try it.** A practice window inside ours. Tip does one small job, then sends a pretend message with a two-second heads-up, then packs a basket until the person stops him, with Esc twice or with Stop. Moving the mouse or typing does not, and he says so.
6. **Home.** The person learns the shortcut and Esc twice to stop. The words follow the setting for listening. What is still missing is the big button here. “Finish” sends Tip home, see “The way home”.

Every step can be skipped and repeated, works from the keyboard and VoiceOver, and picks up where it stopped. "Skip to the end" leads to Home.

**The climb.** Tip climbs like a squirrel and with real weight. He looks up with his mitts lifted, crouches and leaps. Both mitts are thrown high and wide and catch the bark, his feet follow and push, in quick bounds of uneven length with a short rest after some of them. A mitt or a foot that holds on stays exactly where it is on the drawn bark until it lets go. The way made sets the steps, not a clock: 2 to 2.6 seconds to the next stop, a little more for the first stretch, which is twice as high, and at most six for the whole tree. His line winds from flank to flank beside the boughs and is never hidden behind the trunk. He comes down head first: he leans over the edge and dives forwards, never backwards. On every way up, and on the longer ways down, he stops once on open bark at the side of the trunk and shows the person his face, with both mitts on the bark and none in front of his eyes. On a very long way he waves there. Before he lands from above he draws himself together and turns his head up again with his whole weight. To land he turns round in the air with his mitts at his chest and then throws them open. A new click turns him round in the middle of a bound. His tail hangs on him with a weight of its own: it bends, the tip comes a little later, curls up at every catch and lifts in every leap, and it shows its flat and its edge in turn. When he lands it is already up beside him, and it never swings through the trunk. The camera keeps his head and his mitts in the window whatever is clicked when, and gives his tail room: where he climbs near the right edge, the trunk moves over a little. The climb goes on in even steps of its own and is drawn in between, so that it is the same at every pace of the pictures.

**The way home.** The end of the tour, and the first time that anybody sees him fly. It takes 4.2 s from the click, and it is one movement.

| Seconds | |
|---|---|
| 0 | The words go. He looks up at the notch, then at the person |
| 0.7 | He sinks low on the rim, arms far back, and finds his footing once more, like a cat |
| 1.0 | He pushes off on the first beat of the music. His feet stay on the rim until his legs are long, his mitts go first. Then he throws his arms and legs wide, and the skin between them fills like a sail |
| 1.3 to 1.7 | Out over the nearer side of the window, with head and chest over the desktop, towards us, up to 1.8 times as large as in the tree. He laughs at the person. His shadow falls on whatever is below him, softer the higher he is, and five leaves from the hollow follow in his wake |
| 1.7 | For a moment he hangs there and draws everything in. Then the gust gets under him: the skin bellies out, his legs give way first, then one arm, then the other, and it throws him up. The arm that was ahead goes up and not out, so that all of him stays on the display |
| 1.9 to 2.4 | He rolls round in the bend, belly down and nose towards his home, faster than before, until we see his back. The far mitt shows the way, the near one is back and low, and nothing is before his face |
| 2.4 to 2.9 | Seen half from behind, he stretches one mitt far ahead to his home. The other arm makes one stroke, down and back, as if he swam. Then he brakes: chest back, legs swung forward, the skin full, and the second mitt comes up from below to the first |
| 2.9 | On the next first beat, one bar later, both mitts catch the lower edge of the notch, side by side and wider than his ears, with long arms. The black gives way under his weight, he swings on, and looks back at the person over his shoulder, with both eyes and nothing before his face |
| 3.3 to 3.6 | He goes up, mitts first. The hollow opens further for him, and he goes into the dark between its lip and the notch, his tail last. It closes behind him with a little bounce |
| 4.4 | He looks out of the panel that he uses every day from then on, waves with a small hello, and says how to call him. The field is below it |
| 6 | Only when he has waved do the words of the app come into the evening, which stays |

- **He only ever rises.** Not a straight line, and nothing that slides. His head points where he flies, so he leans into the curve as far as it needs, and he never holds one pose like a picture that is moved.
- **He crosses the edge of the window while he is large.** That is the moment in which somebody understands that he lives on the Mac and not in a window. He takes the nearer side that has room behind it, and stays a little smaller where there is not much. In full screen there is no edge, and he goes to the side with more room. He never fills more than two fifths of the display. Without a notch the hollow comes to meet him at the upper edge.
- **From the light of the forest he goes into the light of the notch,** and into the dark once he goes up into the hollow. As long as he hangs there, his mitts are in front of it. He is lost in it before the real notch begins, along a soft arch, so nothing ever cuts him off.
- **There is only one of him.** His hollow in the window is empty until he has said hello at the notch.
- **Nobody has to watch.** Clicks go through him. Escape brings him home at once: he fades in a tenth of a second, and the music goes with him. Once he is home, a click or a key in the window opens the app without waiting for his wave. With Reduce Motion he fades out of his tree, waves from the notch, and the window fades from the forest to the app. If there is no layer for him in time, he leaps out of the top of the window as he did before, and is home on the same beat.
- **Whoever calls him on the way,** with the shortcut that he has just taught, has him at the notch at once. The flight ends.
- **Closing the window** in the middle of it ends the flight as well. The tour counts as seen from the click on “Finish”.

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
| Stopped or paused | Tip lets go within 120 ms, mitts up |
| Strip grows or shrinks | The same spring as the hollow, for its edges and for Tip's size. Never two movements |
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
