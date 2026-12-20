<p align="center">
  <img src="assets/art/logo.svg" width="96" alt="Purged logo">
</p>

<h1 align="center">Purged</h1>

<p align="center">
  A private disk cleaner for macOS and Windows.<br>
  Written in Rust, with a native interface built on <a href="https://gpui.rs">GPUI</a>.
</p>

<p align="center">
  <a href="https://github.com/urvichawla/purged/releases/latest">Download</a> ·
  <a href="#is-it-safe">Is it safe?</a> ·
  <a href="#build-it-yourself">Build it yourself</a>
</p>

![Purged overview](docs/images/overview.png)

Purged shows you where your disk space went, then helps you get it back. It's small, fast and open source, and everything it finds stays on your computer.

## Hold to trash

Big files and duplicates don't go away with a stray click. You press and hold the button until it fills. If you change your mind afterwards, there's an Undo.

![Holding the button to move a large file to the Trash](docs/images/hold-to-trash.gif)

## What it does

- **Smart Cleanup** clears caches, logs and temp files. If you write code, it also finds old `node_modules` and Rust `target` folders in projects you haven't touched for three months.
- **Storage Map** shows what's using your disk and lets you click down into any folder.
- **Duplicates** finds exact copies of a file and keeps the oldest one, unless you pick another.
- **Large Files** lists everything over 100 MB. You can change the limit.
- **Applications** removes an app together with the files it leaves behind, and points out the ones you haven't opened in six months.
- **Startup Apps** shows what opens when you log in, so you can turn things off.
- **Maintenance** (Windows only) clears old update files, crash dumps, `Windows.old` and older restore points.

| Storage Map | Smart Cleanup |
| --- | --- |
| ![Storage Map](docs/images/storage-map.png) | ![Smart Cleanup](docs/images/smart-cleanup.png) |
| **Applications** | **Duplicates** |
| ![Applications](docs/images/applications.png) | ![Duplicates](docs/images/duplicates.png) |

## Is it private?

Yes. Your files, their names and their sizes never leave your computer. There's no account, no analytics and no tracking.

Purged goes online for one thing only: checking GitHub for a new version. It does that when you press the button, or at launch if you tick the box for it. The box is off by default, and nothing about your files is sent.

## Is it safe?

Yes, and the code is here if you'd like to check.

- Scanning only looks. Nothing is removed until you press the button and confirm.
- On a Mac, what you clean goes to the Trash, and you can undo it.
- On Windows, large files, duplicates and old projects go to the Recycle Bin. Caches, logs and temp files are deleted for good, because Windows and your apps make them again.
- System folders are off limits, and links are never followed out of a folder. Windows Maintenance is the one exception: it clears a few known system leftovers, and asks for admin rights first.
- Two files only count as duplicates if every byte matches.
- Old project files are never ticked for you, and your source code isn't touched.

Emptying the Trash is permanent, like it is everywhere else. Purged asks you first.

## Light on your computer

The download is around 15 MB. It's a native Rust app, so there's no browser hiding inside it, and nothing keeps running once you quit. Left open on a page like Storage Map or Smart Cleanup, it uses close to 0% CPU. The globe on the Overview page does use some while it spins. It pauses when you switch to another app, and you can turn animations off in Settings.

## Install

Get the latest version from [Releases](https://github.com/urvichawla/purged/releases/latest).

**macOS 11 or newer, Apple silicon and Intel.** Open the `.dmg` and drag Purged into Applications. The app isn't notarized by Apple yet, so macOS will stop it the first time. Go to System Settings → Privacy & Security and click **Open Anyway**.

Some folders, like Mail and Messages, are locked by macOS. Purged skips them unless you give it Full Disk Access. That part is up to you.

**Windows, 64-bit.** Run the `.exe`. There's nothing to install. If SmartScreen shows up, click **More info**, then **Run anyway**. The Windows version is newer than the Mac one, so please [open an issue](https://github.com/urvichawla/purged/issues) if something looks off.

## Build it yourself

You need a recent stable [Rust](https://rustup.rs). On a Mac you also need the Xcode command line tools.

```sh
git clone https://github.com/urvichawla/purged
cd purged
cargo run --release -p cleaner
```

To look around without scanning anything, start it with sample data:

```sh
CLEANER_DEMO=1 cargo run -p cleaner
```

The parts that scan and clean are kept apart from the interface:

```
crates/cleaner-core   scanning, cleaning and safety rules, no UI
crates/cleaner-ui     the GPUI app
apps/cleaner          the program itself
assets                icons and artwork
```

Run the tests with `cargo test`. Found a bug or have an idea? [Open an issue](https://github.com/urvichawla/purged/issues).

## Built with

[Rust](https://www.rust-lang.org) and [GPUI](https://gpui.rs), the UI framework made by the team behind the [Zed](https://zed.dev) editor.

## License

MIT or Apache 2.0, whichever you prefer. Licenses for the libraries Purged uses are in [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).
