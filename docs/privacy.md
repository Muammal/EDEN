# Privacy and safety

In short:

| Stays on this computer | Leaves it |
|---|---|
| Your voice. It is recognised here and never saved | The text of what you say, to the language model you chose |
| Chats, memory, calendar, notes and reminders, in `EdenData` | What Eden needs from them to answer you |
| Keys and sign-ins, in the Windows Credential Manager | Search words, to the search service |
| What you ask and what Eden answers, if the language model runs here too | What you ask of a connected service, to that service |
| | What you and Eden open in the browser beside the chat, to those sites, and addresses to Microsoft's check for dangerous pages |
| | Once a day a look on GitHub for a newer version, unless you switch that off |

Eden has no server of its own, and nobody else gets statistics about how you use it.

## What Eden may do

| | Examples |
|---|---|
| At once | look something up in a connected service; add an event or a note; open an app, a site you named, or a document; find files by name; volume; media keys; scroll, go back, zoom, minimize, take a screenshot; point at something; look at the window in front if you ask about it; read in an added folder; read your calendar; show a site you named in the browser beside the chat and read it; make a document in the folder "Eden" in your Documents |
| After your OK | open a site you did not name; work in another app's window, or on a page beside the chat; read a page there that you opened; look at a window you did not ask about; write a note in an added folder |
| After a click, every time | change, send or delete anything in a connected service; remove an event or a note; open a program file or a longer address you did not name; put a text in place of a selected one; press anything in a window or on a page that may send, delete, buy, install or agree; write a file that programs read, such as code |
| Never | terminals, password managers, system tools, Eden's own window; fields for passwords, cards and codes; files outside the added folders; files with keys or passwords; deleting a file |

Your OK is a click or the key `1` in Eden's window or, in a spoken conversation, "allow" and the number
Eden has just given, such as "Allow 47". The number is random and new for every question, so
a video or a recording cannot give your OK. A plain yes does not count, three wrong
numbers mean no, and so does no answer within two minutes, or ten if you typed the request. The microphone opens for this
only after Eden has asked. What is said then is recognised on this computer and does not go
to the language model, unless you call Eden with something else.

Only a click counts for whatever may send, delete, buy, install or agree, for programs and for
addresses longer than a site's name. Once Eden has read a web page, a window, a picture, a
file or file names in the same turn, only a click or a key counts, and not your voice.

Four things can also be allowed for the rest of a chat: looking at the window in front, working
in one app, working in the browser beside the chat, and writing notes in one added folder. The first three are not offered once Eden has
read such text. Notes are, because every change to them can be undone. This never covers the
things that need a click every time, and it ends when you open another chat or close Eden. Everything Eden does is listed under "Activity".

Eden remembers something, or sets or cancels a reminder, at once, but asks for a click if it
has read a web page, a window or file names in the same turn, because the wish could have
come from there.

Before Eden writes a file, it shows what will be in it, or what changes. The old version is
kept in `EdenData/replaced`, and "Undo" in the chat puts it back. Documents that Eden makes go to the folder "Eden" in your
Documents, which OneDrive may copy to the cloud if you use it. Eden never replaces a file there that it did not make in the same chat, or that you have changed.
Their text is also kept in `EdenData/papers` for 90 days, so that Eden can change them later. A whole drive, your user folder and folders of Windows or of
programs cannot be added.

Reminders are spoken and shown as a notification. During a call, when another program
records from a microphone, they are only shown. They cannot wake a sleeping computer, and
come late if it was asleep or Eden was not running.

## The browser beside the chat

It is the browser of Windows (WebView2) in a profile of its own. It does not see what your usual browser
has saved, and pages in it cannot reach anything in Eden.

With **Ask me first**, Eden asks before it works on a page, and before it reads one that you opened. With
**Full access** it does both without asking, until you open another chat or switch back. Only you can switch this.
Either way, whatever may send, delete, buy or agree still needs your click, and so do buttons whose label does not say what they do.
Eden goes by what the page calls its buttons, so a dishonest page could mislead it: use full access only on sites you trust.

Eden never reads or fills in fields for passwords, cards and one-time codes, and downloads nothing while it works. What it
reads on a page goes to the language model. Sign-ins, cookies and history of this browser are in
`EdenData/browser`, until you choose "Clear history and sign-ins" in its menu. SmartScreen, Microsoft's check for dangerous
pages, is on.

## What goes where

What you enter under "About you" goes to the language model with every request.

Settings, models, the log and build output are in `%USERPROFILE%\EdenData`. Keys are in
the Windows Credential Manager. Audio stays on this computer and is never saved. The microphone stays open for three seconds
after a request, for the rest of it, and while Eden speaks, so that you can interrupt it. The
text of what you say goes to the language model. The addresses of calendars are in the
Credential Manager too, because whoever has one can read the calendar. The appointments
Eden looks up for a question, and what it told you in a briefing in the same chat, go to the
language model. Search words go to the search service, and for news also to Bing News. Eden then reads the first
three pages it found, so these sites see a visit from your address. The names of models you search for go to Hugging Face, which learns nothing about this computer.
For the pictures beside the results, Eden visits those three sites. Pictures you ask for come
from Wikimedia Commons or, if that has none, Openverse; the sources name who made them.
None of these pictures go to the language model.
What a connected service answers goes to the language model. Sign-ins are in the Credential
Manager, and `connectors.json` only has the names of the services and what they can do. For
money, Eden asks Frankfurter for the exchange rate and tells it only the two currencies.
Chats are saved in `chats.db` in that folder, unless `keep_chats` is off. With them is what Eden did
for each answer, including the parts of files and pages it read, and what it says about a window you let it look at. Memory, reminders,
your calendar and notes are in `memory.db`, folders and skills in `shelf.json`. How often each plugin, skill and
connected service was used, when, and its last three problems are in `habits.json`, for you to see under
"Customize". Nothing of that is sent anywhere, and clearing "Activity" clears it too. With `keep_chats` off it is not saved. The whole memory goes to the language model with every request. The log never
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
