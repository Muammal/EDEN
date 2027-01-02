<p align="center"><img src="docs/images/banner.webp" alt="Eden. The voice assistant that asks first. Say “Hey Eden”, on Windows."></p>

<p align="center">
<a href="https://github.com/Muammal/EDEN/releases/latest"><img src="https://img.shields.io/github/v/release/Muammal/EDEN?label=release&style=flat-square&labelColor=12110A&color=F9C106" alt="Latest release"></a>
<a href="#install"><img src="https://img.shields.io/badge/Windows-10%20%7C%2011-F9C106?style=flat-square&labelColor=12110A&color=F9C106" alt="Windows 10 and 11"></a>
<a href="LICENSE"><img src="https://img.shields.io/badge/licence-GPL--3.0-F9C106?style=flat-square&labelColor=12110A&color=F9C106" alt="Licence: GPL 3.0"></a>
<a href="https://www.rust-lang.org"><img src="https://img.shields.io/badge/Rust-2021-F9C106?style=flat-square&labelColor=12110A&color=F9C106&logo=rust&logoColor=F9C106" alt="Written in Rust"></a>
<a href="https://tauri.app"><img src="https://img.shields.io/badge/Tauri-2-F9C106?style=flat-square&labelColor=12110A&color=F9C106&logo=tauri&logoColor=F9C106" alt="Tauri 2"></a>
<a href="https://svelte.dev"><img src="https://img.shields.io/badge/Svelte-5-F9C106?style=flat-square&labelColor=12110A&color=F9C106&logo=svelte&logoColor=F9C106" alt="Svelte 5"></a>
<a href="docs/guide.md#connectors"><img src="https://img.shields.io/badge/MCP-client%20%2B%20server-F9C106?style=flat-square&labelColor=12110A&color=F9C106" alt="Model Context Protocol: client and server"></a>
</p>

<p align="center">
<a href="https://github.com/Muammal/EDEN/releases/latest/download/Eden-Setup.exe"><b>Download for Windows</b></a> |
<a href="docs/guide.md">Guide</a> |
<a href="docs/privacy.md">Privacy and safety</a> |
<a href="CONTRIBUTING.md">Contributing</a>
</p>

Eden waits quietly until you say "Hey Eden". Then it answers, looks things up, keeps your day in order and
does small jobs on your computer. It hears and speaks on your own machine, works with free language models
or one that runs locally, and asks before it does anything that matters.

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/chat-dark.webp"><img src="docs/images/chat-light.webp" alt="A chat in which Eden explains how a heat pump works, with what it searched and read, and three sources"></picture>

## What it does

<table>
<tr>
<td colspan="2" valign="top">

**Shows its work.** Every step is a line in the chat, with the time it took. Plans, changes to files and questions appear where the work happens, and a change can be undone.<br><br><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/work-dark.webp"><img src="docs/images/work-light.webp" alt="Eden works through a plan, has read two notes and searched the web, and asks whether it may change a line in a note"></picture>

</td>
</tr>
<tr>
<td width="50%" valign="top">

**Finds things out.** It searches the web and the news, reads the best pages, and links each fact to its source. Deep research compares several pages.<br><br><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/search-dark.webp"><img src="docs/images/search-light.webp" alt="Eden shows search results while it works on an answer"></picture>

</td>
<td width="50%" valign="top">

**Asks first.** Whatever sends, changes or deletes something in a connected service waits for your click, with every detail on show.<br><br><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/approval-dark.webp"><img src="docs/images/approval-light.webp" alt="Eden asks whether it may create a draft in Gmail, and shows the whole text"></picture>

</td>
</tr>
<tr>
<td width="50%" valign="top">

**Browses with you.** A browser opens beside the chat. Use it yourself, or let Eden click and type there while you watch.<br><br><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/browser-dark.webp"><img src="docs/images/browser-light.webp" alt="A web page beside the chat, with a gold frame while Eden works on it"></picture>

</td>
<td width="50%" valign="top">

**Makes documents.** Word, Excel, PowerPoint and PDF files with real headings, tables and formulas, ready to open and change.<br><br><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/documents-dark.webp"><img src="docs/images/documents-light.webp" alt="Three finished documents in the chat, each with a button to open it"></picture>

</td>
</tr>
<tr>
<td width="50%" valign="top">

**Keeps your day.** Its own calendar sits next to the ones you connect, with reminders, a daily briefing and a focus timer.<br><br><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/calendar-dark.webp"><img src="docs/images/calendar-light.webp" alt="A month in the calendar with events of three calendars"></picture>

</td>
<td width="50%" valign="top">

**Remembers for you.** "Add milk to my shopping list" is enough. You and Eden write in the same notes.<br><br><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/notes-dark.webp"><img src="docs/images/notes-light.webp" alt="Notes and lists"></picture>

</td>
</tr>
<tr>
<td width="50%" valign="top">

**Works with your services.** Gmail, Google Calendar, Outlook, Notion, Todoist, GitHub and more, or any MCP server. Claude can use Eden too.<br><br><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/connectors-dark.webp"><img src="docs/images/connectors-light.webp" alt="The page on which services are connected"></picture>

</td>
<td width="50%" valign="top">

**Does only what you want.** Sixteen plugins, twelve skills and the ones you write, each with a switch. What is off does not exist for the language model.<br><br><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/plugins-dark.webp"><img src="docs/images/plugins-light.webp" alt="The plugins in a list with switches, and beside it what the calendar can do"></picture>

</td>
</tr>
</table>

It also reads PDF, Word, Excel and PowerPoint files, looks at pictures, works in folders you choose, helps with
text you select in any app, changes the volume, opens apps, and points at the button you are looking for.
The [guide](docs/guide.md) has all of it.

<sub>The pictures show the real window with sample content.</sub>

## Install

1. Download [`Eden-Setup.exe`](https://github.com/Muammal/EDEN/releases/latest/download/Eden-Setup.exe) (818 MB, with all speech models) and run it. It needs no administrator rights.
2. The setup is not signed yet, so Windows may warn about an unknown publisher. Choose "More info", then "Run anyway".
3. Eden shows how to get a free key for a language model, or how to use one on your computer through [Ollama](https://ollama.com).

| System | Windows 10 or 11, 64 bits |
|---|---|
| Space | about 1.1 GB once installed. Have 1.5 GB free for the setup |
| Memory | about 50 MB while it waits, and up to about 1.2 GB while you talk with it. It gives that back after two minutes |
| Language | You speak English with it. Typed messages work in any language that the model knows |

Uninstall it in the Windows settings. It asks whether your data should go too.

## Things to say

| Say | Eden |
|---|---|
| "Good morning" | tells you your appointments, reminders and the weather |
| "Put the dentist on Friday at 3" | adds it to your calendar, and reminds you before |
| "Do some deep research on heat pumps" | reads several pages, compares them and names them |
| "What does this error on my screen mean?" | looks at the window in front |
| "Make slides about volcanoes" | writes them and saves a PowerPoint file |
| "Open wikipedia.org and look up tides" | does it in the browser beside the chat |
| "Where is the export button?" | flies its sun there and draws a line around it |
| "Louder", "scroll down", "take a screenshot" | does it at once, without the language model |
| "Stop" | ends talking and listening. So do ten seconds of silence |

## Privacy

Your voice is recognised on your computer and never saved. Chats, memory, calendar and notes stay in a folder
of yours, and keys in the Windows Credential Manager. The text of a request goes to the language model that you
chose, unless that runs on your computer as well. Eden has no server and collects nothing.
[Privacy and safety](docs/privacy.md) lists what goes where, and what Eden may do by itself, after your OK, or never.

## How it works

<picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/how-dark.webp"><img src="docs/images/how-light.webp" alt="You speak or type. The wake word starts speech recognition, the conversation asks a language model, and answers with a voice. What matters goes through the question May I before it reaches this computer or your services. Claude reaches your calendar, reminders and notes over MCP."></picture>

Eden is a Rust program with a window in Svelte, on Tauri. The part that listens is small and always there. Speech
recognition, the voice and the window are loaded when they are needed and closed again. How the code is divided is in
[Contributing](CONTRIBUTING.md#where-things-are).

## State of things

Version 1.1 added the browser, documents, looks and the page for plugins. Connecting Google, Microsoft and the other services has been tested against a practice
server, not with real accounts yet. If one does not work, please
[tell us](https://github.com/Muammal/EDEN/issues/new/choose).

To build Eden yourself, see [Contributing](CONTRIBUTING.md#building).

## Licence

Copyright (C) 2026 Muammal. Eden is free software under the [GNU General Public License, version 3](LICENSE),
and comes without any warranty. `piper-phonemize`, which works out pronunciation, is under the GPL too.
Eden stands on [Parakeet](https://huggingface.co/nvidia/parakeet-tdt-0.6b-v2), [Kokoro](https://huggingface.co/hexgrad/Kokoro-82M),
[sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx), [NOCA](https://github.com/NVIDIA/NOCA) and the work of others:
[all of their licences](installer/THIRD-PARTY.txt).
