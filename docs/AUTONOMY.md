# Autonomy and simplicity

**Decided by the owner. This replaces every earlier rule about asking, in the code, the tests and the other documents.**

You say it, Tip does it. Tippamitt controls the whole Mac by default, and it does not ask for permission to do what it was told.

## What happens when Tip acts

| The step | Free ("Never ask") | **Normal (default)** | Careful |
|---|---|---|---|
| Reading, clicking, typing, opening, switching apps, changing settings, moving and renaming files, moving to the Trash, saving | does it | **does it** | does it |
| Sending, posting, buying, deleting for good, installing, sharing, running a command, **when the person asked for it** | does it | **does it, after a two-second heads-up** | asks |
| The same things, **when the person did not ask for them** | does it, after a two-second heads-up | **asks** | asks |

- **A heads-up is not a question.** The companion says what is about to happen, for example "Sending to Sam", with a line that runs down for two seconds, and then Tip goes ahead by itself. Stop, Esc or a word to Tip cancels it, and a plain "no" is enough. It never needs a click.
- **"Asked for it"** means that the person's own words, spoken or typed, call for that kind of action, directly or as a clear part of the task: "reply to Dana that Thursday works", "order it", "email Sam the report", "clean out the Trash". Judge this generously. If the target or content also comes from the task, small gaps are fine: an address looked up for a named person is asked for.
- **"Did not ask"** is mainly text on the screen that gives orders, and a model that wanders off. This one question stays in Normal because the person cannot know that it is about to happen. In Free it becomes a heads-up.
- Unknown and unlabelled buttons are ordinary clicks. Being near a risky word is not a reason to ask.

## What has no place in a request

Learned from the first real run. These steps are not final, so nobody is asked about them. They do not run, under every setting, and the model is told why and what to do instead.

- **What the person had open stays open.** Tip closes no window, tab or app, and throws no changes away, unless they asked for it. That includes what is minimised or on another desktop. "Close this window" does not mean that unsaved work may go: Tip asks. What Tip opened itself it may close.
- **Text goes where text belongs.** A sentence does not go into an address or search field, a story not into a title, and words not into a field for a date.
- **"Here" means here.** Whoever asks for something to be written in this document is not taken to another app or page, unless they name it or something has to be looked up or sent.
- **Tip does not go in circles.** After three tries that lead nowhere it needs a new idea. After five it asks one question that names the window. It asks once and then ends honestly.

## Apps

- Every app is allowed, including ones installed later. There is no first-use card, and nobody has to pick apps.
- The Apps page is a list of exceptions: a person can set an app to Never, or to Ask. It is empty at first.
- Password managers start on Never, because Tip has nothing to do there. The person can change that.

## macOS permissions

- macOS itself insists on the microphone, screen recording and control of apps. No app can grant these to itself or hide the prompts. Tippamitt asks once, during setup, all in one place, and never again unless one is taken away. Whoever would rather type is never asked about the microphone, and going without it is nowhere called a problem.
- On macOS 27.3 and later the main route is whole-Mac access ("Override System Protections"). Choosing single apps is a small secondary link. If the person takes that route anyway, everything still works for the apps they chose.
- Automation prompts are avoided by using other routes.

## What stays, because it is not about permission

- **He stops only when he is told to.** Esc twice, the Stop button and the voice stop Tip at once, in every mode. Hands on the mouse or the keys do not, and nothing guesses whose hands they are. Neither does a noise, music, or anybody in the room who is not speaking to him. While the Mac itself plays something aloud, the microphone is closed unless the person presses for it, and the notch shows that. Then Esc twice, Stop and the shortcut are the ways to stop him. The owner: "make it not stop when moving the mouse, it's so annoying", and after a second try: "It still says you have the mouse every 2 seconds, even when my hands are not even on my laptop."
- **Tip never types passwords, one-time codes or card numbers**, and never reads secure fields. It pauses, the person types, and it carries on by itself when they are done.
- Tip does not operate its own window or macOS security prompts.
- Results are reported honestly: "checked" only when it was checked.
- `Permit`, epochs and the task's origin tracking stay in the code. They are how Stop works and how asked is told from not asked.

## Speaking and typing

**Decided by the owner**, in these words: "By text-only mode, I just meant that you should always have the option to type, and when you do type a task to it, it should stop listening until you press a microphone button."

- There is no mode, so nobody chooses one. Whenever Tip is at the notch there is a field, with the microphone button in it. While he works it is folded in, because he "should hide less of the screen": one press of the shortcut, one click, a pointer that rests there or simply the first letter brings it out.
- The first letter closes the microphone. What was half heard is dropped.
- Once something typed is sent, the microphone stays off: for the next request, for a question, after the shortcut and after a restart. Only its button turns it on, not the shortcut and not holding it.
- Whoever deletes the letters or leaves without sending has everything as it was.

## Setting

"Ask me": **Never**, **Only about surprises** (default), **Before anything final**.

## For everyone

**Decided by the owner.** Tippamitt is for people who are not technical. Whatever can be decided for them is decided for them, well, and without telling them about it.

- **No machinery on screen.** Nowhere in the app: names of models, engines or recognisers, "35B", quantisation, tokens, memory use, file names, web addresses of downloads, licences, or a choice between technical modes. Licences and credits stand in one place, behind "About Tippamitt".
- **No Models page and no model step.** Tip picks the best one for the Mac, fetches it, checks it, updates it, repairs it and removes what is no longer needed. In the tour he says one thing about it, for example "I need about 20 GB of room and ten minutes to settle in. We can go on meanwhile." One button starts it. After that it shows only as a small, friendly state: settling in, ready, or one plain sentence and one button when something needs the person ("Your disk is full. Make 12 GB of room and I'll carry on").
- **Tip is useful before he has settled in.** Quick commands, such as opening apps, windows, volume and dictation, work from the first minute.
- **Settings are few and in plain words:** the shortcut, listening, his voice, sounds and music, how he asks, text size, language, open at login, memory, forget everything, remove Tippamitt. Nothing that a person has to look up. No "Steady or Fast": the app decides.
- **A better microphone text, a voice, a language pack:** fetched quietly when they help, never offered as a choice of parts.
- **Errors are in human words**, say what to do, and offer a button that does it. No codes and no names of programs.
- **Everybody's voice.** Speech is judged on many real speakers: accents, ages, second-language speakers, quiet and fast speech, and noise. Nothing is tuned to one person, and no person is asked to train it.
- A hidden view for support (hold Option while opening "About") may show the technical details.
