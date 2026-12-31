# Privacy

Tippamitt hears you, sees your screen and uses your Mac for you. This page says what it does with that.

**In short:** what you say, what you type and what is on your screen stay on your Mac. There is no account, no advertising, and nothing that reports how you use the app.

## What macOS asks you about

| | What for |
|---|---|
| **Microphone** | To hear what you ask for. It opens when you call Tip, and by itself only for your answer to a question of his. It closes when he leaves, after half a minute of silence, and as soon as you begin to type to him. If you would rather type, you never have to allow it |
| **Screen** | To see the window he is working in |
| **Control** | To click and type for you, in your apps or on the whole Mac |

You can take each of them back in System Settings, under Privacy & Security.

Tip never reads password fields, and he never types passwords, one-time codes or card numbers. You do that yourself, and then he carries on.

## What is kept on your Mac

All of it is in one folder: `~/Library/Application Support/app.tippamitt.mac`.

| | |
|---|---|
| **Activity** | The words of what you asked for, the steps Tip took and how it ended. The last 200 requests. "Keep activity" in the settings turns this off |
| **Memory** | What you told Tip to remember |
| **Routines** | The steps of something he can do again, with what he typed in them |
| **Settings** | Your choices, and the apps you made an exception for |
| **What Tip runs on** | His model and speech parts |
| **A technical log** | What the engine that runs the model reports about itself, without your words |

Recordings of your voice and pictures of your screen are not kept. Neither is the text he read there.

While Tip thinks, his model parks its place in the conversation on your disk, up to 4 GB, so that he does not have to read everything again when memory is short. These files have no name that another program could open, never leave your Mac, and are gone as soon as he rests or quits.

Beside this folder macOS keeps a few small files for Tippamitt, as it does for every app.

- **"Forget everything"** in the settings deletes your notes, your routines and the activity.
- **"Remove Tippamitt"** deletes the whole folder and those small files, takes back what you allowed, and moves the app to the Trash.

## When Tippamitt uses the network

- **To fetch what Tip runs on.** His model and, where they help, better parts for hearing and speaking come from [Hugging Face](https://huggingface.co). As with any download, Hugging Face sees your internet address and which file is fetched. A damaged file is fetched again.
- **Speech recognition for your languages** is fetched by macOS from Apple. The recognition itself happens on your Mac.
- On a connection that costs you something, such as a phone's, nothing large is fetched without your yes.

## When Tip works in your apps

He uses them as you would, and they do what they always do. If you ask him to send a mail, your mail app sends it. If he opens a website, that website sees a visit from your browser. A plain "search for" opens DuckDuckGo there. What those apps and websites do with it is up to them.
