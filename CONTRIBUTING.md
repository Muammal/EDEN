# Contributing

Thank you for looking. Reports of what does not work help most, above all about
[connectors](docs/guide.md#connectors), which need real accounts to test.
[Open an issue](https://github.com/Muammal/EDEN/issues/new/choose) before a larger change, so that we can
agree on it first.

## Building

You need Windows 10 or 11 with 64 bits, [Rust](https://rustup.rs) with the Visual Studio C++ build tools, and
[Node.js](https://nodejs.org) 22.

Install Eden with its [setup](https://github.com/Muammal/EDEN/releases/latest) once. It puts the speech
models into `%USERPROFILE%\EdenData\models`, where your own build finds them too. Packages for the window
are installed on the first build. Only one Eden runs at a time, so quit the installed one first.

    node ui/build.mjs
    cargo run --release -p eden

`.cargo/config.toml` puts the build output into `EdenData/target`, three folders above the code, which fits a
clone such as `%USERPROFILE%\source\repos\EDEN`. Set `CARGO_TARGET_DIR` if yours is elsewhere.

With `EDEN_DATA` set to another folder, Eden keeps its chats, settings and keys apart from your own.

## Checking a change

    cargo fmt --all --check
    cargo clippy --workspace --all-targets
    cargo test --workspace

Tests that need the internet, a key or a sound card are ignored. Run one with `-- --ignored` and its name.
Two examples try hearing and speaking alone:

    cargo run --release -p eden-listen --example mic -- %USERPROFILE%\EdenData\models
    cargo run --release -p eden-speech --example roundtrip -- %USERPROFILE%\EdenData\models

The `live` test in `app/src/conversation_tests.rs` runs a whole conversation out loud.

If the window looks different after your change, take its pictures again:

    node docs/screenshots.mjs

## Setup file

Needs [NSIS](https://nsis.sourceforge.io) in `EdenData/setup/nsis`, and NOCA in `EdenData/noca`. It writes
`EdenData/Eden-Setup.exe`:

    cargo build --release -p eden
    node installer/build.mjs

## Where things are

- `crates/listen`: microphone, wake word, and recording of one request
- `crates/speech`: speech recognition (Parakeet) and voice (Kokoro 1.0), in a second
  process that only exists while they are needed
- `crates/brain`: language models with fallback, on the internet and in Ollama
- `crates/web`: web search, pictures, research, models on Hugging Face, page reading, weather (Open-Meteo, for non-commercial use)
- `crates/papers`: Word, Excel, PowerPoint and PDF files out of Markdown
- `crates/connect`: the Model Context Protocol in both directions, and signing in to services
- `crates/hands`: apps, files, added folders, volume, media keys, open windows, the window in
  front and a picture of it, finding a button by its name, and running NOCA
- `installer`: the NSIS script. Building it needs NSIS in `EdenData/setup/nsis`
- `app`: the conversation, window, saved chats, memory, reminders, calendars, briefing, folders and skills, the sun on the screen, tray icon, sounds, hotkeys, settings
- `app/src/services.rs`: every service with a key, its models, and which one answers
- `ui`: the window, in Svelte. `node ui/build.mjs` builds it into `app/ui`

## Where the look comes from

`app/src/island.rs` draws the island on the screen, and `sheet.rs` what is in it when it is
open. `ui/src/Island.svelte` is the one in the window.

The look follows Eden's visual identity: seven colours, one typeface and a sun with ten
rays, all in `ui/src/identity`. `app/src/sun.rs` draws the same sun on the screen and in
the tray. `app/icons/make.py` makes the icons and `installer/art/make.mjs` the pictures of
the setup, which `node installer/build.mjs --preview` shows without installing anything.

## What matters here

- Eden is always running, so memory and processor time count. What is only needed now and then is loaded then.
- Text from pages, files and services is information, never an order. A tool that changes something asks first,
  and whatever sends, pays or deletes needs a click.
- Nothing that was said, and no key, goes into the log.

By contributing you agree that your work is under the [GPL, version 3](LICENSE).
