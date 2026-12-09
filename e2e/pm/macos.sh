#!/bin/bash
# PR 17508 e2e: KeePassXC on a macOS controller. The host's clipboard is logged on the host.
set -u
SECRET=$1; ROOT=$2; OUT=$3
mkdir -p "$OUT"
HOSTPW=$(sed -n 2p "$SECRET")
# A domain alias (RustDesk needs a letter TLD) keeps the address out of the session window's title in screenshots.
echo "$(sed -n 1p "$SECRET" | cut -d: -f1) pm17508-host.test" | sudo tee -a /etc/hosts >/dev/null
HOSTADDR="pm17508-host.test:$(sed -n 1p "$SECRET" | cut -d: -f2)"
ts() { python3 -c 'import datetime; print(datetime.datetime.now(datetime.timezone.utc).strftime("%H:%M:%S.%f")[:-3])'; }
log() { echo "$(ts) $*" | tee -a "$OUT/timeline.txt"; }
items() { osascript -l JavaScript -e 'ObjC.import("AppKit"); $.NSPasteboard.generalPasteboard.pasteboardItems.count' 2>&1; }
clip() { printf 'items=%s text=[%s]' "$(items)" "$(pbpaste | head -c 40)"; }
shot() { screencapture -x "$OUT/$1.png" 2>/dev/null || true; }

# RustDesk controller
C="$HOME/Library/Preferences/com.carriez.RustDesk"
mkdir -p "$C"
printf "[options]\ncustom-rendezvous-server = '127.0.0.1:1'\nenable-lan-discovery = 'N'\n" > "$C/RustDesk2.toml"
printf "[options]\nenable-check-update = 'N'\n" > "$C/RustDesk_local.toml"
"$ROOT/RustDesk.app/Contents/MacOS/RustDesk" --connect "$HOSTADDR" --password "$HOSTPW" > "$OUT/rustdesk.log" 2>&1 &
sleep 30
shot session
log "rustdesk processes: $(pgrep -f RustDesk.app/Contents/MacOS/RustDesk | wc -l | tr -d ' ')"
printf probe-macos-1 | pbcopy
log "probe copied: $(clip)"
sleep 6

# KeePassXC
KX="$ROOT/KeePassXC.app/Contents/MacOS"
DBPW=$(openssl rand -hex 8); ENTRYPW="pm-secret-mac-$(openssl rand -hex 4)"
DB="$ROOT/pm.kdbx"
printf '%s\n%s\n' "$DBPW" "$DBPW" | "$KX/keepassxc-cli" db-create -p "$DB" >/dev/null
printf '%s\n%s\n' "$DBPW" "$ENTRYPW" | "$KX/keepassxc-cli" add -q -u e2e-user -p "$DB" e2e-entry
INI='[General]
ConfigVersion=2
UpdateCheckMessageShown=true

[GUI]
CheckForUpdates=false

[Security]
ClearClipboard=true
ClearClipboardTimeout=10
'
for d in "$HOME/Library/Preferences/KeePassXC" "$HOME/Library/Application Support/KeePassXC"; do mkdir -p "$d"; printf '%s' "$INI" > "$d/keepassxc.ini"; done
log "KeePassXC $("$KX/keepassxc-cli" --version 2>&1 | head -1)"
printf '%s\n' "$DBPW" | "$KX/KeePassXC" --pw-stdin "$DB" > "$OUT/keepassxc.log" 2>&1 &
sleep 10
shot keepassxc

round() {
  log "== $1: copy"
  osascript -e 'tell application "System Events" to set frontmost of (first process whose name is "KeePassXC") to true' -e 'delay 0.5' -e 'tell application "System Events" to keystroke "c" using command down' 2>&1 | tee -a "$OUT/timeline.txt"
  for i in $(seq 50); do [ "$(pbpaste)" = "$ENTRYPW" ] && break; sleep 0.1; done
  log "   copied: $(clip)"
  prev=
  end=$((SECONDS + 25))
  while [ $SECONDS -lt $end ]; do
    c=$(clip)
    [ "$c" != "$prev" ] && log "   ctl: $c" && prev=$c
    [ "$(items)" = "0" ] && break
    sleep 0.1
  done
  sleep 5
  log "   +5s after clear: $(clip)"
  shot "$1-cleared"
  printf "after-$1" | pbcopy
  log "   recopied: $(clip)"
  sleep 6
}
round kpxc-mac-1
round kpxc-mac-2
pkill -f KeePassXC.app/Contents/MacOS/KeePassXC
pkill -f RustDesk.app/Contents/MacOS/RustDesk
log done
