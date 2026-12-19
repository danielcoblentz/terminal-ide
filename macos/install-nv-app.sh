#!/usr/bin/env bash
# Turns the Homebrew WezTerm.app into "nv.app" with the Neovim icon, and pins it in the Dock.
# Safe to re-run. Homebrew's wezterm command links are repointed to the renamed app.
set -euo pipefail

log_prefix="[nv-app]"
step() { echo "$log_prefix $*"; }
script_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
original_app="/Applications/WezTerm.app"
nv_app="/Applications/nv.app"

if [[ -d "$original_app" && ! -d "$nv_app" ]]; then
  mv "$original_app" "$nv_app"
  step "renamed $original_app to $nv_app"
elif [[ -d "$original_app" && -d "$nv_app" ]]; then
  # A WezTerm upgrade put a fresh copy back: it replaces the old nv.app.
  mv "$nv_app" "$HOME/.Trash/nv.app-$(date +%Y%m%d-%H%M%S)"
  mv "$original_app" "$nv_app"
  step "replaced $nv_app with the newer WezTerm.app"
fi
[[ -d "$nv_app" ]] || { echo "$log_prefix ERROR: neither $original_app nor $nv_app exists" >&2; exit 1; }

for command_name in wezterm wezterm-gui wezterm-mux-server strip-ansi-escapes; do
  ln -sfn "$nv_app/Contents/MacOS/$command_name" "/opt/homebrew/bin/$command_name"
done
step "pointed the wezterm commands at $nv_app"

# Once an app has been opened, macOS only lets programs with App Management permission change it.
# Check first: a refused setIcon would remove the current icon and leave none.
write_probe="$nv_app/.nv-write-probe"
if touch "$write_probe" 2>/dev/null; then
  rm -f "$write_probe"
  work_dir="$(mktemp -d)"
  trap 'rm -rf "$work_dir"' EXIT
  swift "$script_dir/nv-icon.swift" "$work_dir/nv.iconset"
  iconutil -c icns "$work_dir/nv.iconset" -o "$work_dir/nv.icns"
  osascript -l JavaScript - "$work_dir/nv.icns" "$nv_app" <<'JXA_EOF'
ObjC.import('AppKit');
function run(argv) {
  const icon = $.NSImage.alloc.initWithContentsOfFile(argv[0]);
  if (!$.NSWorkspace.sharedWorkspace.setIconForFileOptions(icon, argv[1], 0)) throw new Error('setIcon failed');
}
JXA_EOF
  touch "$nv_app"
  step "set the Neovim icon"
elif [[ -e "$nv_app/Icon"$'\r' ]]; then
  step "kept the current icon (no App Management permission to redraw it)"
else
  step "WARNING: macOS blocked setting the icon. Turn on your terminal app in System Settings >"
  step "  Privacy & Security > App Management, then re-run: $script_dir/install-nv-app.sh"
fi

python3 -I - "$nv_app" <<'PYTHON_EOF'
import plistlib, subprocess, sys
nv_url = "file://" + sys.argv[1].replace(" ", "%20") + "/"
exported = subprocess.run(["defaults", "export", "com.apple.dock", "-"], capture_output=True, check=True).stdout
dock = plistlib.loads(exported)
apps = dock.setdefault("persistent-apps", [])
tile = {"tile-type": "file-tile", "tile-data": {
    "file-data": {"_CFURLString": nv_url, "_CFURLStringType": 15},
    "file-label": "nv", "bundle-identifier": "com.github.wez.wezterm"}}
old_urls = {"file:///Applications/WezTerm.app/", nv_url}
slots = [index for index, app in enumerate(apps) if app.get("tile-data", {}).get("file-data", {}).get("_CFURLString") in old_urls]
if slots:
    apps[slots[0]] = tile
    for index in reversed(slots[1:]):
        del apps[index]
else:
    apps.append(tile)
subprocess.run(["defaults", "import", "com.apple.dock", "-"], input=plistlib.dumps(dock), check=True)
PYTHON_EOF
killall Dock
step "pinned nv in the Dock"
