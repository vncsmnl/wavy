**English** · [Português](README.pt-BR.md)

<h1 align="center">
  <img width="112" alt="" src="src-tauri/icons/128x128@2x.png"><br>
  Wavy
</h1>

<p align="center">
  A small app that reminds you to drink water and take breaks while you work.<br>
  It gets a little sarcastic when you ignore the water.
</p>

<p align="center">
  <a href="https://vinicius.is-a.dev/wavy/"><b>Visit the site</b></a>
</p>

<p align="center">
  <a href="https://github.com/vncsmnl/wavy/releases/latest"><img src="https://img.shields.io/badge/Windows-0078D4?logo=data:image/svg%2bxml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHZpZXdCb3g9IjAgMCAyNCAyNCIgZmlsbD0iI2ZmZiI%2BPHBhdGggZD0iTTEgMWgxMC40djEwLjRIMXpNMTIuNiAxSDIzdjEwLjRIMTIuNnpNMSAxMi42aDEwLjRWMjNIMXpNMTIuNiAxMi42SDIzVjIzSDEyLjZ6Ii8%2BPC9zdmc%2B&logoColor=fff&style=flat" alt="Windows"></a>
  <a href="https://github.com/vncsmnl/wavy/releases/latest"><img src="https://img.shields.io/badge/macOS-000?logo=apple&logoColor=fff&style=flat" alt="macOS"></a>
  <a href="https://github.com/vncsmnl/wavy/releases/latest"><img src="https://img.shields.io/badge/Debian-A81D33?logo=debian&logoColor=fff&style=flat" alt="Debian"></a>
  <a href="https://github.com/vncsmnl/wavy/releases/latest"><img src="https://img.shields.io/badge/Ubuntu-E95420?logo=ubuntu&logoColor=fff&style=flat" alt="Ubuntu"></a>
  <a href="https://github.com/vncsmnl/wavy/releases/latest"><img src="https://img.shields.io/badge/Fedora-51A2DA?logo=fedora&logoColor=fff&style=flat" alt="Fedora"></a>
  <br>
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/Rust-B7410E?logo=rust&logoColor=fff&style=flat" alt="Rust"></a>
  <a href="https://tauri.app/"><img src="https://img.shields.io/badge/Tauri-24C8D8?logo=tauri&logoColor=fff&style=flat" alt="Tauri"></a>
  <a href="https://www.typescriptlang.org/"><img src="https://img.shields.io/badge/TypeScript-3178C6?logo=typescript&logoColor=fff&style=flat" alt="TypeScript"></a>
  <a href="https://sqlite.org/"><img src="https://img.shields.io/badge/SQLite-003B57?logo=sqlite&logoColor=fff&style=flat" alt="SQLite"></a>
  <a href="https://github.com/vncsmnl/wavy/issues"><img src="https://img.shields.io/github/issues/vncsmnl/wavy?logo=github&logoColor=fff&label=Issues&color=2DA44E&style=flat" alt="Issues"></a>
  <a href="https://github.com/vncsmnl/wavy/pulls"><img src="https://img.shields.io/github/issues-pr/vncsmnl/wavy?logo=github&logoColor=fff&label=PRs&color=8250DF&style=flat" alt="Pull requests"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/MIT_license-1D6A99?style=flat" alt="MIT license"></a>
</p>

![Wavy showing progress toward a water goal, a completed goal, and the menu for logging a drink](docs/images/widget.png)

## What you can do

- **Get reminders on your schedule.** Tell Wavy when you wake and sleep. Weekends can have their own hours, or no reminders at all. When you're busy, snooze a reminder, or pause for 30 minutes, longer, or until a time you choose.
- **Log a glass in one click.** Press the button on the reminder or in the small window. Undo it if you tapped by mistake. You choose the size of your usual glass, and Settings shows about how often Wavy will remind you.
- **See how you're doing.** The water rises as you drink, and the history shows your week and month. Forgot to log a glass? Add it to today or to a past day.

  <img width="380" src="docs/images/history.png" alt="The history: seven days as filling glasses, and today's drinks">

- **Take short breaks, if you want them.** Turn on reminders to rest your eyes, stretch or move a little. Each one is off until you choose it, and can send a notification or just wake up the dot on the icon: it swings like a drop, looks around, stretches or rolls. The eye break has a 20-second countdown, and it can end with a soft tone so you know when to look back.
- **Work without constant pinging.** Reminders wait a few minutes for a pause in your typing. If you step away, water waits until you're back, and the time away counts as a break. Water and breaks together send at most two notifications in an hour, plus any water reminder you snoozed.
- **Light or dark.** Wavy follows your computer, or you choose in Settings.
- **Get a goal that makes sense.** Answer a few short questions for a suggestion, or set your own goal.

## What the reminders sound like

The first one is polite. Keep ignoring them and the tone changes:

> Your body would appreciate a little water.

> Did the glass quit, or did you forget to tell me?

> "In a minute" was several minutes ago.

> Your missing entry has been escalated to the Questionable Decisions Committee.

## Download

Open the [Releases page](https://github.com/vncsmnl/wavy/releases/latest) and, under **Assets**, pick the file for your computer. Not sure? On Windows, take the first one.

| Your computer | File to look for |
| --- | --- |
| Windows 10 or 11, most PCs | `x64-setup.exe` |
| Windows 11 on an ARM PC | `arm64-setup.exe` |
| Windows 10, 32-bit | `x86-setup.exe` |
| Mac with an Apple M-series chip | `aarch64.dmg` |
| Mac with an Intel processor | `x64.dmg` |
| Debian or Ubuntu | `amd64.deb`, or `arm64.deb` for ARM |
| Fedora | `x86_64.rpm`, or `aarch64.rpm` for ARM |

**Windows and Mac show a warning the first time you open Wavy.** That happens because Wavy has no paid certificate.

- **Windows:** click **More info**, then **Run anyway**.
- **Mac:** close the message, open **System Settings → Privacy & Security**, scroll down and click **Open Anyway**.

The [installation guide](docs/INSTALL.md) has more details.

When you finish setup, Wavy's small window opens once to say hello. After that, look for the Wavy icon near the clock on Windows, or in the menu bar on a Mac. On Linux, choose **Open Wavy** from the icon menu. If you see no icon there, open Wavy again from your apps.

## Questions

**Is it free?** Yes, all of it.

**Do I need an account or the internet?** No. Reminders and logging work offline.

**How do I know there's a new version?** Once a day, Wavy asks GitHub, the site where it is published, and tells you if there is one. It sends nothing about you, but GitHub sees your IP address, as any website does. Nothing is installed by itself: you decide whether to download it. To stop this, turn off **Check for updates** in Settings.

**Who sees my data?** Nobody. It stays on your computer, and you can export or erase it in Settings. On Windows, the interface uses Microsoft Edge WebView2, a system component with Microsoft's own privacy policy.

**Which languages?** English and Brazilian Portuguese. Wavy follows your computer's language, and you can change it in Settings.

**Does coffee count?** You can log it, but only water counts toward the goal.

**Is this medical advice?** No. The suggested goal is a general estimate based on [published references](docs/SCIENTIFIC_REFERENCES.md). The break reminders are for comfort, and the evidence for them is limited. Change them or turn them off if they don't suit you. Wavy was not reviewed by a health professional and does not replace one.

**Something went wrong. What now?** [Tell us about it](https://github.com/vncsmnl/wavy/issues/new/choose).

---

[See what changed in each version](CHANGELOG.md). Want to help or build it yourself? Start with [CONTRIBUTING](CONTRIBUTING.md). Wavy uses the [MIT license](LICENSE).
