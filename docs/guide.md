# Guide

Everything Eden can do, and how. What leaves your computer and what Eden asks about first is in
[Privacy and safety](privacy.md).

- [Talking to Eden](#talking-to-eden)
- [The island](#the-island)
- [Commands without the language model](#commands-without-the-language-model)
- [Show me where](#show-me-where)
- [Chats](#chats)
- [Help with selected text](#help-with-selected-text)
- [Plugins](#plugins)
- [Calendar and briefing](#calendar-and-briefing)
- [Notes and focus timer](#notes-and-focus-timer)
- [Connectors](#connectors)
- [Eden in Claude](#eden-in-claude)
- [Settings](#settings)
- [Ways to answer](#ways-to-answer)
- [Work folders](#work-folders)
- [Skills](#skills)
- [Language models and web search](#language-models-and-web-search)
- [Working in other apps](#working-in-other-apps)

## Talking to Eden

Say "Hey Eden", or hold Ctrl+Win+H, and speak. After a reply you can answer without the
wake word. Say "stop", "stop listening" or "that's all" and Eden stops talking and listening
until you call it again. If it hears nothing for 10 seconds, it stops by itself. "Settings"
changes that time, or has Eden listen only when called.
Ctrl+Win+Shift+H mutes it, which closes the microphone. A small sun at the top of
the screen shows when it is listening, thinking or speaking. It hides while Eden's own
window is in front.

## The island

When Eden searches the web, the capsule at the top of the screen opens and shows the three best results with their
pictures. Ask "show me pictures of the Eiffel Tower at night", and it shows those instead.
Click a result to open it in your browser, or click beside them to close the island. It
closes by itself after the answer, but not before you had ten seconds to look. The same
happens at the top of the chat window, where pictures you asked for also stay in the chat.

## Commands without the language model

Some commands work at once, without the language model, so they cost none of its free
requests: "scroll down", "go to the top", "go back", "go forward", "zoom in", "minimize the
window", "take a screenshot", "louder", "volume 30", "mute the sound", "pause the music",
"next song". They act on the window in front, and only as whole sentences. "Scroll down a
bit" and "a lot" work too.

## Show me where

Ask "where is the export button?" and the sun flies to it and draws a line around it. Eden
only points and never clicks. It sees what the window in front shows at that moment, so not
what is inside a closed menu.

## Chats

Click the tray icon, or start Eden again, to open the chat window. Typed and spoken
messages share the same chats. The three dots beside a chat, or a right click on it, pin,
rename, move or delete it. The button beside the logo shrinks the side bar to icons, and
"Menu" folds away the list below the chats.

The button beside "New chat" makes a **chat folder**. Drag chats into it, or use "Move to a
folder" in their menu. Deleting a chat folder keeps its chats.

**Search chats** in the side bar finds a chat by the words in it, and opens it at that place.
It works without the internet and costs no request.

## Help with selected text

Select text in any app and press Ctrl+Win+J. Then say, type or
click what to do: "make this friendlier", "translate this", "explain this". The answer
appears in the window, where a click puts it in place of the selected text or copies it.
The text goes to the language model.

## Plugins

**Plugins**, under "Settings", are what Eden can do, each with a switch: calendar, reminders,
focus timer, notes and lists, web, weather, money, memory, skills, apps, work folders, sound,
screen, and working in other apps. What is off leaves the menu, and the language model does not
hear of it. "Turn off the calendar plugin" works too, and nothing is deleted.

## Calendar and briefing

**Calendar** is Eden's own, with days and dates to click, events that repeat, and a reminder
before each appointment. Next to them it shows up to three other calendars, which you connect
with their private iCal address and Eden only reads. "Put the dentist on Friday at 3" adds an
event, and a file takes all of them to another calendar. "What's on today?" or "Good morning" tells you your appointments,
reminders and the weather, without the language model. The same can come by itself every day
at a time you choose.

## Notes and focus timer

Notes are pages and lists that you and Eden both write in: "add milk to my shopping list".
"Start a focus timer" works in rounds with breaks.

## Connectors

**Connectors**, under "Settings", let Eden use other services through the Model Context
Protocol (MCP): Gmail and the other Google services, Outlook and OneDrive, Notion, Todoist,
Linear, Jira, GitHub and more, or any MCP server you add. You sign in on the page of the
service. Google asks for a client of your own, which is free, and Eden shows how to make it.
For Outlook and OneDrive, Eden runs an open program that is not by Microsoft
([ms-365-mcp-server](https://github.com/softeria/ms-365-mcp-server)), and which needs Node.js.

## Eden in Claude

**Eden in Claude**, on the same page, lets Claude Desktop and Claude Code read and add to your
calendar, reminders and notes. It is off until you switch it on, and cannot delete anything.

## Settings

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

## Ways to answer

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

## Work folders

Under **Work folders** you add folders that Eden may work in. It lists, searches and reads what is
in them, also Word, Excel, PowerPoint, LibreOffice and PDF files, and writes plain text files.

## Skills

A **skill** is a set of instructions for one kind of task, such as a quiz or meeting notes.
Use one from the page "Skills", switch it on so that Eden picks it by itself, or write your
own. The ones that come with Eden are in `app/skills`.

## Language models and web search

Eden needs a free API key, or a model on this computer: open "API services" or "Local models"
under "Settings" in the window. There are 15 services with language models to choose from, seven of them
with a free plan, and five for web search. The button beside the message box chooses the model
that answers. "Automatic" goes through the free ones, one after another. A paid service only
answers if you choose it, or if there is no free one. If you choose a model on this computer, no other model takes over.

No free web search answers all the time, so Eden asks one service after another: those you
have a key for, then DuckDuckGo, which often refuses programs, then the search that comes
with a Groq key (with free requests of its own), and at last Wikipedia.

## Working in other apps

Working in other apps needs [NOCA](https://github.com/NVIDIA/NOCA), NVIDIA's Open
Computer Agent, which the setup brings along. For a build of your own, unpack its Windows
controllers into `EdenData/noca/<version>/`. Eden runs
only the computer controller, only during a task, reachable only from this computer, and
reads windows as text, without screenshots. `control_apps = false` in the settings turns
it off. To try it on a practice window:

    cargo test --release -p eden-hands --test noca -- --ignored
