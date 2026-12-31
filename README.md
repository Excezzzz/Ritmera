# Ritmera
by Maltronic

Ritmera is a desktop calendar and task planner for organizing events, tasks, and notes in one place.

Plan a week in columns or horizontal rows. Drag across free time to create an event, move it to another day, or stretch it across several days. Keep unscheduled tasks beside the calendar until you find a place for them.

![Ritmera weekly calendar from Monday to Sunday with tasks and time by group](screenshots/columns.png)

[Horizontal timeline](screenshots/week.png) · [Day and free time](screenshots/day.png)

## Getting started

- **Week** shows Monday through Sunday. Use the arrows beside the date to change weeks. Click the month or year in the date picker to jump further.
- **Day** shows notes and available time. Set working hours, lunch breaks, event length and overlap rules in **Settings → Calendar**.
- **Edit** lets you reorder tasks and right-click to delete. Undo and redo work within the draft. Save the batch as one change or discard it.
- **Settings → Data** groups backups, restore, iCalendar import and export. You can also remove the sample schedule here.

The interface starts in English. Choose Russian under **Settings → General**.

## Install

Choose one file from the [latest release](https://github.com/Excezzzz/Ritmera/releases/latest). Close Ritmera before upgrading or removing it.

| System | Install | Remove |
| --- | --- | --- |
| Arch Linux or EndeavourOS (x64) | Open the `.pkg.tar.zst` in your package manager or run `sudo pacman -U ./ritmera-*.pkg.tar.zst` | `sudo pacman -R ritmera` |
| Debian or Ubuntu (x64, glibc 2.39+) | `sudo apt install ./ritmera_*.deb` | `sudo apt purge ritmera` |
| Fedora (x64, glibc 2.39+) | `sudo dnf install ./ritmera-*.rpm` | `sudo dnf remove ritmera` |
| Windows x64 | Run the `.exe` installer for your account | Settings → Apps → Installed apps → Ritmera |
| macOS 13+ on Apple silicon | Open the `.dmg` and drag Ritmera to Applications | Move Ritmera from Applications to the Trash |

Removal preserves your calendar, settings, key and backups. If you previously used the Linux source installer, run `./install-linux.sh --uninstall` from that checkout once before switching to a system package. This removes the old per-user shortcuts and service that would otherwise take precedence. Linux reminders use the systemd user session and D-Bus.

Windows and macOS builds are experimental. The Windows installer is unsigned. The macOS application has an ad hoc signature and is not notarized. Your OS may block these builds.

### Updates

At startup Ritmera checks the latest stable release on GitHub in the background. Successful checks are cached for 24 hours. **Settings → General → Updates** checks immediately. The request sends no calendar data. To update, install the new package over the old version. Use `SHA256SUMS` to verify your download.

## Build from source

Extract the source `.tar.gz` and install Rust via rustup. The desktop crate pins its toolchain and dependencies. From the extracted directory run

```sh
cd apps/desktop
cargo build --locked --release
```

- **Linux** requires a C/C++ toolchain, pkg-config, OpenSSL development headers, Fontconfig, Wayland or X11, XKB and Vulkan support. From the repository root, `./packaging/linux.sh` uses nFPM and binutils to package the release build.
- **Windows** requires Visual Studio C++ build tools, Windows SDK, Perl and NASM. Install NSIS 3 and run `./packaging/windows.ps1` from the repository root to create the installer.
- **macOS** requires Xcode and its command line tools. From the repository root, `./packaging/macos.sh` builds the app and creates a disk image.

Packages are written to `apps/desktop/target`.

## Data and recovery

Ritmera stores the schedule and drafts locally in a SQLCipher database. The key is stored beside the database. Anyone with access to both can read the schedule. Keep the entire profile private.

| System | Default profile |
| --- | --- |
| Linux | `~/.local/share/dev.maltronic.ritmera` or the corresponding directory under `XDG_DATA_HOME` |
| Windows | `%LOCALAPPDATA%\dev.maltronic.ritmera` |
| macOS | `~/Library/Application Support/dev.maltronic.ritmera` |

Local backups retain the seven most recent snapshots. They need the original `local.key`. Keep a secure copy of that key separately from the snapshots. Restoring opens a draft that replaces the current schedule only after you save it.

Use iCalendar for exchanging individual events in local time. Exported `.ics` files contain unencrypted event details. They do not include the full workspace. Review imported events in Edit before saving.

## License

[GNU Affero General Public License, version 3 only](LICENSE) (AGPL-3.0-only). Third-party components retain their own licenses.
