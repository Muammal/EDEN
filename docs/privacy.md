# Privacy and safety

In short:

| Stays on this computer | Leaves it |
|---|---|
| Your voice. It is recognised here and never saved | The text of what you say, to the language model you chose |
| Chats, memory, calendar, notes and reminders, in `EdenData` | What Eden needs from them to answer you |
| Keys and sign-ins, in the Windows Credential Manager | Search words, to the search service |
| What you ask and what Eden answers, if the language model runs here too | What you ask of a connected service, to that service |
| | Once a day a look on GitHub for a newer version, unless you switch that off |

Eden has no server of its own, and it collects no statistics.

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

## What goes where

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
