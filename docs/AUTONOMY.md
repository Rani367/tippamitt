# Autonomy

**Decided by the owner. This replaces every earlier rule about asking, in the code, the tests and the other documents.**

You say it, Tip does it. Tippamitt controls the whole Mac by default, and it does not ask for permission to do what it was told.

## What happens when Tip acts

| The step | Free ("Never ask") | **Normal (default)** | Careful |
|---|---|---|---|
| Reading, clicking, typing, opening, switching apps, changing settings, moving and renaming files, moving to the Trash, saving | does it | **does it** | does it |
| Sending, posting, buying, deleting for good, installing, sharing, running a command, **when the person asked for it** | does it | **does it, after a two-second heads-up** | asks |
| The same things, **when the person did not ask for them** | does it, after a two-second heads-up | **asks** | asks |

- **A heads-up is not a question.** The companion says what is about to happen, for example "Sending to Sam", with a line that runs down for two seconds, and then Tip goes ahead by itself. Stop, Esc, touching the mouse or speaking cancels it. It never needs a click.
- **"Asked for it"** means that the person's own words, spoken or typed, call for that kind of action, directly or as a clear part of the task: "reply to Dana that Thursday works", "order it", "email Sam the report", "clean out the Trash". Judge this generously. If the target or content also comes from the task, small gaps are fine: an address looked up for a named person is asked for.
- **"Did not ask"** is mainly text on the screen that gives orders, and a model that wanders off. This one question stays in Normal because the person cannot know that it is about to happen. In Free it becomes a heads-up.
- Unknown and unlabelled buttons are ordinary clicks. Being near a risky word is not a reason to ask.

## Apps

- Every app is allowed, including ones installed later. There is no first-use card, and nobody has to pick apps.
- The Apps page is a list of exceptions: a person can set an app to Never, or to Ask. It is empty at first.
- Password managers start on Never, because Tip has nothing to do there. The person can change that.

## macOS permissions

- macOS itself insists on the microphone, screen recording and control of apps. No app can grant these to itself or hide the prompts. Tippamitt asks once, during setup, all in one place, and never again unless one is taken away.
- On macOS 27.3 and later the main route is whole-Mac access ("Override System Protections"). Choosing single apps is a small secondary link. If the person takes that route anyway, everything still works for the apps they chose.
- Automation prompts are avoided by using other routes.

## What stays, because it is not about permission

- **Stop always works.** Esc twice, the Stop button, the mouse and the voice stop Tip at once, in every mode.
- **Tip never types passwords, one-time codes or card numbers**, and never reads secure fields. It pauses, the person types, and it carries on by itself when they are done.
- Tip does not operate its own window or macOS security prompts.
- Results are reported honestly: "checked" only when it was checked.
- `Permit`, epochs and the task's origin tracking stay in the code. They are how Stop works and how asked is told from not asked.

## Setting

"Ask me": **Never**, **Only about surprises** (default), **Before anything final**.
