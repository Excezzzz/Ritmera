#!/bin/sh
set -eu
cd "$(dirname "$0")/apps/desktop"
id=dev.maltronic.ritmera
data=${XDG_DATA_HOME:-"$HOME/.local/share"}
bin="$HOME/.local/bin"
config=${XDG_CONFIG_HOME:-"$HOME/.config"}
units="$config/systemd/user"
unit=ritmera-background.service
apps="$data/applications"
icons="$data/icons/hicolor/scalable/apps"
refresh_caches() {
    if command -v update-desktop-database >/dev/null && [ -d "$apps" ]; then update-desktop-database "$apps"; fi
    if command -v gtk-update-icon-cache >/dev/null && [ -d "$data/icons/hicolor" ]; then gtk-update-icon-cache -qtf "$data/icons/hicolor"; fi
}
case "${1:-}" in
    --uninstall)
        systemctl --user stop "$unit" 2>/dev/null || true
        rm -f "$units/$unit" "$config/autostart/$id.desktop"
        systemctl --user daemon-reload 2>/dev/null || true
        rm -f "$bin/ritmera" "$apps/$id.desktop" "$icons/$id.svg"
        refresh_caches
        exit 0 ;;
    "") ;;
    *) echo "Usage: $0 [--uninstall]" >&2; exit 2 ;;
esac
cargo build --release --locked --offline
install -d "$bin" "$apps" "$icons"
stage=$(mktemp -d "$bin/.ritmera.XXXXXX")
trap 'rm -f "$stage/ritmera" "$stage/$id.desktop"; rmdir "$stage"' EXIT
install -m 755 "${CARGO_TARGET_DIR:-target}/release/ritmera" "$stage/ritmera"
cat > "$stage/$id.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Ritmera
GenericName=Personal planner
GenericName[ru]=Персональный планировщик
Comment=Calendar, tasks and notes
Comment[ru]=Календарь, задачи и заметки
Exec="$bin/ritmera"
Icon=$id
StartupWMClass=$id
Terminal=false
Categories=Office;Calendar;ProjectManagement;
Keywords=calendar;tasks;planner;календарь;задачи;планировщик;
DESKTOP
if command -v desktop-file-validate >/dev/null; then
    desktop-file-validate "$stage/$id.desktop"
fi
mv -f "$stage/ritmera" "$bin/ritmera"
install -m 644 "assets/$id.svg" "$icons/$id.svg"
install -m 644 "$stage/$id.desktop" "$apps/$id.desktop"
refresh_caches

install -d "$units"
install -m 644 assets/ritmera-background.service "$units/$unit"
if systemctl --user daemon-reload; then
    systemctl --user try-restart "$unit"
fi
