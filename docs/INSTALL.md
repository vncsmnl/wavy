# Install Wavy

Wavy is free and open source. Its builds are not signed with paid certificates, so Windows and macOS show a warning the first time. Download only from this repository's Releases page and compare the file with `SHA256SUMS`.

| System | File | Needs |
|---|---|---|
| Windows 10 or 11, x64 | `x64-setup.exe` | WebView2, already present on current versions |
| Windows 10, 32-bit | `x86-setup.exe` | WebView2. Tested on 64-bit Windows, not yet on a 32-bit computer |
| Windows 11, ARM | `arm64-setup.exe` | WebView2. Built automatically, not yet tested by hand |
| macOS 13 or newer, Intel | `x64.dmg` | |
| macOS 13 or newer, Apple Silicon | `aarch64.dmg` | Built automatically, not yet tested by hand |
| Debian 12, Ubuntu 24.04 or newer | `amd64.deb`, or `arm64.deb` for ARM | WebKitGTK 4.1, `curl`, `xdg-utils` |
| Fedora | `x86_64.rpm`, or `aarch64.rpm` for ARM | WebKitGTK 4.1, `curl`, `xdg-utils` |

On Windows, setup downloads WebView2 when it is missing. On Linux, the package manager installs what is needed.

The Linux ARM packages are built automatically and not yet tested by hand.

## Check the file

Windows (PowerShell): `Get-FileHash .\Wavy*.exe`

macOS: `shasum -a 256 Wavy*.dmg`

Linux: `sha256sum -c SHA256SUMS --ignore-missing`

## Windows

SmartScreen may say it protected your PC. Choose **More info**, then **Run anyway**. If Smart App Control is on, Windows blocks unknown unsigned apps with no such option.

## macOS

1. Open the `.dmg` and drag Wavy to Applications.
2. Open Wavy. macOS says it could not verify the app. Close that message.
3. Open **System Settings → Privacy & Security**, scroll down and choose **Open Anyway**.
4. Confirm once. macOS remembers the choice.

With **Open with the system** on, opening Wavy by hand shows only the menu bar icon.

If macOS does not deliver notifications, Wavy opens its own widget beside the menu bar icon as the reminder.

## Linux

GNOME shows tray icons only with an extension such as [AppIndicator](https://extensions.gnome.org/extension/615/appindicator-support/). Without it, open Wavy again from the app launcher to see the widget.

On Wayland, the desktop decides where the widget opens.

## Update

Wavy checks for a new version once a day and tells you when there is one. It never installs anything. Turn this off with **Settings → Check for updates**.

To update, download the new file and install it over the old version. Your data stays, and Wavy makes a backup first when the new version changes the database.

## Remove

Use **Settings → Your data → Erase all data** first if you also want your data gone. Then uninstall as usual. Uninstalling alone keeps the database.
