#!/bin/bash
# Builds simplvoice and installs it for this user: the binary in ~/.local/bin,
# a launcher in the app grid and its icons. Rerun it to update.
set -euo pipefail
cd "$(dirname "$0")/.."
pnpm install --frozen-lockfile
pnpm --filter simplvoice binary
app=apps/desktop/src-tauri

# Quit a running simplvoice, so the new build replaces it.
was_running=false
if [ -x ~/.local/bin/simplvoice ] && ~/.local/bin/simplvoice quit 2>/dev/null; then
  was_running=true
fi

# Before simplvoice moved to Tauri, its app id was dev.mp_lb.Simplvoice: quit
# that version, and move its launcher, icons, autostart entry and API keys.
old=dev.mp_lb.Simplvoice
new=dev.mp-lb.Simplvoice
if gdbus call --session --dest $old --object-path /dev/mp_lb/Simplvoice \
    --method org.freedesktop.Application.ActivateAction quit '[]' '{}' >/dev/null 2>&1; then
  was_running=true
fi
rm -f ~/.local/share/applications/$old.desktop
find ~/.local/share/icons/hicolor -name "$old.*" -delete 2>/dev/null || true
if [ -f ~/.config/autostart/$old.desktop ]; then
  sed "s/$old/$new/" ~/.config/autostart/$old.desktop > ~/.config/autostart/$new.desktop
  rm ~/.config/autostart/$old.desktop
fi
for key in openrouter endpoint; do
  if value=$(secret-tool lookup service $old key $key 2>/dev/null) && [ -n "$value" ]; then
    label=$([ $key = openrouter ] && echo "OpenRouter API key" || echo "Speech-to-text API key")
    printf %s "$value" | secret-tool store --label "$label" service $new key $key
    secret-tool clear service $old key $key
  fi
done

install -Dm755 $app/target/release/simplvoice ~/.local/bin/simplvoice
install -Dm644 $app/data/$new.desktop ~/.local/share/applications/$new.desktop
(cd $app/data/icons && find . -type f -exec install -Dm644 {} ~/.local/share/icons/{} \;)
gtk-update-icon-cache -qtf ~/.local/share/icons/hicolor 2>/dev/null || true
if $was_running; then
  sleep 0.5
  setsid ~/.local/bin/simplvoice --background >/dev/null 2>&1 < /dev/null &
fi
echo "Installed ~/.local/bin/simplvoice. Open simplvoice from the app grid to set it up."
