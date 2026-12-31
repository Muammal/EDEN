# Eden

An always-on voice assistant for Windows, written in Rust. It listens, holds a spoken
conversation, has a chat window, researches online, looks at pictures, works in the
folders you give it, acts on this computer, keeps your calendar, reminders and notes, and
works with services such as Gmail, Notion and Claude.

## Install

Download `Eden-Setup.exe` from the [latest release](https://github.com/Muammal/EDEN/releases/latest)
and run it. It is not signed, so Windows may warn about an unknown publisher: "More info" and
"Run anyway" starts it. It needs Windows 10 or 11 with 64 bits and about 1.5 GB. It installs Eden for the current user, without
administrator rights, and asks for the folder, a desktop shortcut and whether to start
with Windows, which the tray menu can change later. Running a newer one updates Eden. The
first start shows how to add a key and test the microphone.
Uninstall it from Windows Settings, which asks whether to delete your data too. To build
`EdenData/Eden-Setup.exe` yourself:

    node ui/build.mjs
    cargo build --release -p eden
    node installer/build.mjs

## Use

Say "Hey Eden", or hold Ctrl+Win+H, and speak. After a reply you can answer without the
wake word. Say "stop", "stop listening" or "that's all" and Eden stops talking and listening
until you call it again. If it hears nothing for 10 seconds, it stops by itself. "Settings"
changes that time, or has Eden listen only when called.
Ctrl+Win+Shift+H mutes it, which closes the microphone. A small sun at the top of
the screen shows when it is listening, thinking or speaking. It hides while Eden's own
window is in front.

When Eden searches the web, that capsule opens and shows the three best results with their
pictures. Ask "show me pictures of the Eiffel Tower at night", and it shows those instead.
Click a result to open it in your browser, or click beside them to close the island. It
closes by itself after the answer, but not before you had ten seconds to look. The same
happens at the top of the chat window, where pictures you asked for also stay in the chat.

Some commands work at once, without the language model, so they cost none of its free
requests: "scroll down", "go to the top", "go back", "go forward", "zoom in", "minimize the
window", "take a screenshot", "louder", "volume 30", "mute the sound", "pause the music",
"next song". They act on the window in front, and only as whole sentences. "Scroll down a
bit" and "a lot" work too.

Ask "where is the export button?" and the sun flies to it and draws a line around it. Eden
only points and never clicks. It sees what the window in front shows at that moment, so not
what is inside a closed menu.

Click the tray icon, or start Eden again, to open the chat window. Typed and spoken
messages share the same chats. The three dots beside a chat, or a right click on it, pin,
rename, move or delete it. The button beside the logo shrinks the side bar to icons, and
"Menu" folds away the list below the chats.

The button beside "New chat" makes a **chat folder**. Drag chats into it, or use "Move to a
folder" in their menu. Deleting a chat folder keeps its chats.

**Search chats** in the side bar finds a chat by the words in it, and opens it at that place.
It works without the internet and costs no request.

**Help with selected text:** select text in any app and press Ctrl+Win+J. Then say, type or
click what to do: "make this friendlier", "translate this", "explain this". The answer
appears in the window, where a click puts it in place of the selected text or copies it.
The text goes to the language model.

**Plugins**, under "Settings", are what Eden can do, each with a switch: calendar, reminders,
focus timer, notes and lists, web, weather, money, memory, skills, apps, work folders, sound,
screen, and working in other apps. What is off leaves the menu, and the language model does not
hear of it. "Turn off the calendar plugin" works too, and nothing is deleted.

**Calendar** is Eden's own, with days and dates to click, events that repeat, and a reminder
before each appointment. Next to them it shows up to three other calendars, which you connect
with their private iCal address and Eden only reads. "Put the dentist on Friday at 3" adds an
event, and a file takes all of them to another calendar. "What's on today?" or "Good morning" tells you your appointments,
reminders and the weather, without the language model. The same can come by itself every day
at a time you choose.

**Notes** are pages and lists that you and Eden both write in: "add milk to my shopping list".
"Start a focus timer" works in rounds with breaks.

**Connectors**, under "Settings", let Eden use other services through the Model Context
Protocol (MCP): Gmail and the other Google services, Outlook and OneDrive, Notion, Todoist,
Linear, Jira, GitHub and more, or any MCP server you add. You sign in on the page of the
service. Google asks for a client of your own, which is free, and Eden shows how to make it.
For Outlook and OneDrive, Eden runs an open program that is not by Microsoft
([ms-365-mcp-server](https://github.com/softeria/ms-365-mcp-server)), and which needs Node.js.

**Eden in Claude**, on the same page, lets Claude Desktop and Claude Code read and add to your
calendar, reminders and notes. It is off until you switch it on, and cannot delete anything.

**Settings** has what Eden should call you, where you live, what it should know about you and
how long its answers should be, then the theme, text size, sounds and how long Eden listens
after a reply. Voice, models, API keys and the backup are there too. All of it works at once, without
a restart. "API services" also shows how many of the free requests are left today.
"Local models" lets a model on this computer step in, through [Ollama](https://ollama.com), when there is no
connection or no free request left. That is off at first, because such a model needs several
GB of memory while it answers. **Find a model** searches Hugging Face, compares each model
with the memory, graphics card, free disk space and Ollama version of this computer, and
suggests the best ones from ten known publishers. One click has Ollama download it; Eden then
tries it out and switches it on. Other models can be found by name. Under "Backup and about", Eden looks for a newer version on
GitHub once a day, unless you switch that off. It tells you, but never installs one by itself.

The buttons under the message box choose how Eden answers the next message, except for
**Folder**, which stays with the chat:

- **Add files** adds pictures, PDF, Word, Excel, PowerPoint and text files to your question.
  Pasting and dropping them works too. By voice, ask
  "what does this error on my screen mean?", and Eden looks at the window in front.
- **Folder** lets the chat work in one folder on this computer, and in no other. "What is in
  here?" then means that folder. This counts for what you say in that chat too.
- **Browse** answers from the web, even if Eden believes it knows.
- **Deep research** runs several searches, reads the best pages and follows links, compares
  them and names its sources. "Do some deep research on ..." does the same.
- **Think** works a question out in steps. So does "think hard about ...".

The steps are numbered tabs above the answer. Open one to see what Eden planned, searched,
read or checked. Research and thinking use several free requests for one answer, and when the
limit for a minute is reached, Eden waits and goes on.

Under **Work folders** you add folders that Eden may work in. It lists, searches and reads what is
in them, also Word, Excel, PowerPoint, LibreOffice and PDF files, and writes plain text files.

A **skill** is a set of instructions for one kind of task, such as a quiz or meeting notes.
Use one from the page "Skills", switch it on so that Eden picks it by itself, or write your
own. The ones that come with Eden are in `app/skills`.

Eden needs a free API key, or a model on this computer: open "API services" or "Local models"
under "Settings" in the window. There are 15 services with language models to choose from, seven of them
with a free plan, and five for web search. The button beside the message box chooses the model
that answers. "Automatic" goes through the free ones, one after another. A paid service only
answers if you choose it, or if there is no free one. If you choose a model on this computer, no other model takes over.

No free web search answers all the time, so Eden asks one service after another: those you
have a key for, then DuckDuckGo, which often refuses programs, then the search that comes
with a Groq key (with free requests of its own), and at last Wikipedia.

- `crates/listen`: microphone, wake word, and recording of one request
- `crates/speech`: speech recognition (Parakeet) and voice (Kokoro 1.0), in a second
  process that only exists while they are needed
- `crates/brain`: language models with fallback, on the internet and in Ollama
- `crates/web`: web search, pictures, research, models on Hugging Face, page reading, weather (Open-Meteo, for non-commercial use)
- `crates/connect`: the Model Context Protocol in both directions, and signing in to services
- `crates/hands`: apps, files, added folders, volume, media keys, open windows, the window in
  front and a picture of it, finding a button by its name, and running NOCA
- `installer`: the NSIS script. Building it needs NSIS in `EdenData/setup/nsis`
- `app`: the conversation, window, saved chats, memory, reminders, calendars, briefing, folders and skills, the sun on the screen, tray icon, sounds, hotkeys, settings
- `app/src/services.rs`: every service with a key, its models, and which one answers
- `ui`: the window, in Svelte. `node ui/build.mjs` builds it into `app/ui`

`app/src/island.rs` draws the island on the screen, and `sheet.rs` what is in it when it is
open. `ui/src/Island.svelte` is the one in the window.

The look follows Eden's visual identity: seven colours, one typeface and a sun with ten
rays, all in `ui/src/identity`. `app/src/sun.rs` draws the same sun on the screen and in
the tray. `app/icons/make.py` makes the icons and `installer/art/make.mjs` the pictures of
the setup, which `node installer/build.mjs --preview` shows without installing anything.

What you enter under "About you" goes to the language model with every request.

Settings, models, the log and build output are in `%USERPROFILE%\EdenData`. Keys are in
the Windows Credential Manager. Audio stays on this computer and is never saved. The
text of what you say goes to the language model. The addresses of calendars are in the
Credential Manager too, because whoever has one can read the calendar. The appointments
Eden looks up for a question, and what it told you in a briefing in the same chat, go to the
language model. Search words go to the search service. The names of models you search for go to Hugging Face, which learns nothing about this computer.
For the pictures beside the results, Eden visits those three sites. Pictures you ask for come
from Wikimedia Commons or, if that has none, Openverse; the sources name who made them.
None of these pictures go to the language model.
What a connected service answers goes to the language model. Sign-ins are in the Credential
Manager, and `connectors.json` only has the names of the services and what they can do. For
money, Eden asks Frankfurter for the exchange rate and tells it only the two currencies.
Chats are saved in `chats.db` in that folder, unless `keep_chats` is off. Memory, reminders,
your calendar and notes are in `memory.db`, folders and skills in `shelf.json`. The whole memory goes to the language model with every request. The log never
contains what was said. "Backup and about" saves chats, memory, reminders and your own
skills to one unencrypted file, and restores them.

Pictures you send, a window you let Eden look at, and what Eden reads in your folders go to the
language model as well. Only a small copy of a picture is saved, with the chat. A picture of a
window is never saved. Groq comes first. If you add a Gemini key, know that Google may use what
is sent to its free plan to improve its products, and that people may read it: see
[Google's terms](https://ai.google.dev/gemini-api/terms).

Text from web pages, files, pictures, calendars and selections cannot give Eden orders: it is marked as
information, and Eden only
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
| At once | look something up in a connected service; add an event or a note; open an app, a site you named, or a document; find files by name; volume; media keys; scroll, go back, zoom, minimize, take a screenshot; point at something; look at the window in front if you ask about it; read in an added folder; read your calendar |
| After your OK | open a site you did not name; work in another app's window; look at a window you did not ask about; write a note in an added folder |
| After a click, every time | change, send or delete anything in a connected service; remove an event or a note; open a program file or a longer address you did not name; put a text in place of a selected one; press anything in a window that may send, delete, buy, install or agree; write a file that programs read, such as code |
| Never | terminals, password managers, system tools, Eden's own window; password fields; files outside the added folders; files with keys or passwords; deleting a file |

Your OK is a click in Eden's window or, in a spoken conversation, "allow" and the number
Eden has just given, such as "Allow 47". The number is random and new for every question, so
a video or a recording cannot give your OK. A plain yes does not count, three wrong
numbers mean no, and so does no answer within two minutes. The microphone opens for this
only after Eden has asked. What is said then is recognised on this computer and does not go
to the language model, unless you call Eden with something else.

Only a click counts for whatever may send, delete, buy, install or agree, for programs, for
addresses longer than a site's name, and once Eden has read a web page, a window, a picture, a
file or file names in the same turn. Everything Eden does is listed under "Activity".

Eden remembers something, or sets or cancels a reminder, at once, but asks for a click if it
has read a web page, a window or file names in the same turn, because the wish could have
come from there.

Before Eden writes a file, it shows what will be in it, or what changes. The old version is
kept in `EdenData/replaced`. A whole drive, your user folder and folders of Windows or of
programs cannot be added.

Reminders are spoken and shown as a notification. During a call, when another program
records from a microphone, they are only shown. They cannot wake a sleeping computer, and
come late if it was asleep or Eden was not running.

Working in other apps needs [NOCA](https://github.com/NVIDIA/NOCA), NVIDIA's Open
Computer Agent. Unpack its Windows controllers into `EdenData/noca/<version>/`. Eden runs
only the computer controller, only during a task, reachable only from this computer, and
reads windows as text, without screenshots. `control_apps = false` in the settings turns
it off. To try it on a practice window:

    cargo test --release -p eden-hands --test noca -- --ignored
