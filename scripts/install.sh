#!/bin/bash
# Builds simplvoice and installs it for this user: the binary in ~/.local/bin,
# a launcher in the app grid and its icons. Rerun it to update.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release
install -Dm755 target/release/simplvoice ~/.local/bin/simplvoice
install -Dm644 data/dev.mp_lb.Simplvoice.desktop ~/.local/share/applications/dev.mp_lb.Simplvoice.desktop
(cd data/icons && find . -type f -exec install -Dm644 {} ~/.local/share/icons/{} \;)
gtk-update-icon-cache -qtf ~/.local/share/icons/hicolor 2>/dev/null || true
# Restart a running instance so it uses the new build.
if gdbus call --session --dest dev.mp_lb.Simplvoice --object-path /dev/mp_lb/Simplvoice \
    --method org.freedesktop.Application.ActivateAction quit '[]' '{}' >/dev/null 2>&1; then
  sleep 0.5
  setsid ~/.local/bin/simplvoice --background >/dev/null 2>&1 < /dev/null &
fi
echo "Installed ~/.local/bin/simplvoice. Open simplvoice from the app grid to set it up."
