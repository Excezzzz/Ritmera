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

## Desktop builds

Ritmera uses Rust and GPUI. Linux has been exercised locally. The Windows and macOS ports are experimental and still need native validation. [Download the latest release](https://github.com/Excezzzz/Ritmera/releases/latest) for Linux x64, Windows x64 or macOS on Apple silicon.

Install Rust through rustup. The desktop crate pins its toolchain and dependencies. For development, run these commands from the repository root.

```sh
cd apps/desktop
cargo run --locked --release
```

### Linux

Install a C/C++ toolchain, pkg-config, OpenSSL development headers, Fontconfig, Wayland or X11, XKB and Vulkan support. To install the application, menu entry and background service for the current user, run these commands from the repository root.

```sh
(cd apps/desktop && cargo fetch --locked)
./install-linux.sh
```

The installer builds from the local Cargo cache. Run `./install-linux.sh --uninstall` to remove the installation and keep your profile. Background reminders and tray integration use a systemd user session and D-Bus. Tray visibility depends on the desktop environment.

### Windows

Use a Visual Studio developer shell with the C++ build tools, Windows SDK, Perl and NASM. Run `cargo build --release --locked` in `apps/desktop`. Launch `target/release/ritmera.exe` from its permanent location before enabling launch at login.

### macOS

Install Xcode and its command line tools. Run `./packaging/macos.sh` from the repository root. Extract the archive in `apps/desktop/target` and move Ritmera.app to Applications before enabling launch at login. Local builds use an ad hoc signature and are not notarized.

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
