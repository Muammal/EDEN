# Eden

An always-on voice assistant for Windows, written in Rust. It listens, holds a spoken
conversation, has a chat window, looks things up online, acts on this computer,
remembers what you ask it to, and reminds you.

## Install

Run `EdenData/Eden-Setup.exe`. It installs Eden for the current user, without
administrator rights, and asks for the folder, a desktop shortcut and whether to start
with Windows, which the tray menu can change later. Running a newer one updates Eden. The
first start shows how to add a key and test the microphone.
Uninstall it from Windows Settings, which asks whether to delete your data too. To build
the installer:

    node ui/build.mjs
    cargo build --release -p eden
    node installer/build.mjs

## Use

Say "Hey Eden", or hold Ctrl+Win+H, and speak. After a reply you can answer for a few
seconds without the wake word. Say "stop", or call Eden again, to cut it off.
Ctrl+Win+Shift+H mutes it, which closes the microphone. A small sun at the top of
the screen shows when it is listening, thinking or speaking. It hides while Eden's own
window is in front.

Some commands work at once, without the language model, so they cost none of its free
requests: "scroll down", "go to the top", "go back", "go forward", "zoom in", "minimize the
window", "take a screenshot", "louder", "volume 30", "mute the sound", "pause the music",
"next song". They act on the window in front, and only as whole sentences. "Scroll down a
bit" and "a lot" work too.

Ask "where is the export button?" and the sun flies to it and draws a line around it. Eden
only points and never clicks. It sees what the window in front shows at that moment, so not
what is inside a closed menu.

Click the tray icon, or start Eden again, to open the chat window. Typed and spoken
messages share the same chats.

Eden needs a free API key: open "API keys" in the window. A Tavily key is
optional and improves web search, which otherwise uses DuckDuckGo.

- `crates/listen`: microphone, wake word, and recording of one request
- `crates/speech`: speech recognition (Parakeet) and voice (Kokoro 1.0), in a second
  process that only exists while they are needed
- `crates/brain`: language models with fallback (Groq, Gemini, local Ollama)
- `crates/web`: web search, page reading, weather (Open-Meteo, for non-commercial use)
- `crates/hands`: apps, files, volume, media keys, open windows, the window in front, finding
  a button by its name, and running NOCA
- `installer`: the NSIS script. Building it needs NSIS in `EdenData/setup/nsis`
- `app`: the conversation, window, saved chats, memory, reminders, the sun on the screen, tray icon, sounds, hotkeys, settings
- `ui`: the window, in Svelte. `node ui/build.mjs` builds it into `app/ui`

The look follows Eden's visual identity: seven colours, one typeface and a sun with ten
rays, all in `ui/src/identity`. `app/src/sun.rs` draws the same sun on the screen and in
the tray. `app/icons/make.py` makes the icons and `installer/art/make.mjs` the pictures of
the setup, which `node installer/build.mjs --preview` shows without installing anything.

Settings, models, the log and build output are in `%USERPROFILE%\EdenData`. Keys are in
the Windows Credential Manager. Audio stays on this computer and is never saved. The
text of what you say goes to the language model. Search words go to the search service.
Chats are saved in `chats.db` in that folder, unless `keep_chats` is off. Memory and
reminders are in `memory.db`. The whole memory goes to the language model with every request. The log never
contains what was said. "Backup and about" saves chats, memory and reminders to one
unencrypted file, and restores them.

Text from web pages cannot give Eden orders: it is marked as information, and Eden only
opens pages that you or a search named, never addresses inside your own network.

    cargo run --release -p eden
    cargo test --release --workspace
    cargo run --release -p eden-listen --example mic -- %USERPROFILE%\EdenData\models
    cargo run --release -p eden-speech --example roundtrip -- %USERPROFILE%\EdenData\models

The `live` test in `app/src/conversation_tests.rs` runs a whole conversation out loud.

## Licence

Copyright (C) 2026 Muammal. Eden is free software under the GNU General Public License,
version 3, in `LICENSE`. It comes without any warranty. `piper-phonemize`, which works
out pronunciation, is under the GPL too. The licences of the speech models, NOCA and the
typefaces are listed in `installer/THIRD-PARTY.txt`.

## What Eden may do

| | Examples |
|---|---|
| At once | open an app, a site you named, or a document; find files by name; volume; media keys; scroll, go back, zoom, minimize, take a screenshot; point at something |
| After your OK | open a site you did not name; work in another app's window |
| After a click, every time | open a program file or a longer address you did not name; press anything in a window that may send, delete, buy, install or agree |
| Never | terminals, password managers, system tools, Eden's own window; password fields |

Your OK is a click in Eden's window or, in a spoken conversation, "allow" and the number
Eden has just given, such as "Allow 47". The number is random and new for every question, so
a video or a recording cannot give your OK. A plain yes does not count, three wrong
numbers mean no, and so does no answer within two minutes. The microphone opens for this
only after Eden has asked. What is said then is recognised on this computer and does not go
to the language model, unless you call Eden with something else.

Only a click counts for whatever may send, delete, buy, install or agree, for programs, for
addresses longer than a site's name, and once Eden has read a web page, a window or file
names in the same turn. Everything Eden does is listed under "Activity".

Eden remembers something, or sets or cancels a reminder, at once, but asks for a click if it
has read a web page, a window or file names in the same turn, because the wish could have
come from there.

Reminders are spoken and shown as a notification. During a call, when another program
records from a microphone, they are only shown. They cannot wake a sleeping computer, and
come late if it was asleep or Eden was not running.

Working in other apps needs [NOCA](https://github.com/NVIDIA/NOCA), NVIDIA's Open
Computer Agent. Unpack its Windows controllers into `EdenData/noca/<version>/`. Eden runs
only the computer controller, only during a task, reachable only from this computer, and
reads windows as text, without screenshots. `control_apps = false` in the settings turns
it off. To try it on a practice window:

    cargo test --release -p eden-hands --test noca -- --ignored
