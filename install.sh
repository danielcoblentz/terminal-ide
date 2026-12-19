#!/usr/bin/env bash
# Installs the vim-ide setup on macOS (Apple Silicon, Homebrew in /opt/homebrew).
# Safe to re-run. Every file it replaces is copied to <file>.bak-<time> first; nothing is deleted.
set -euo pipefail

log_prefix="[vim-ide-install]"
repo_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
backup_stamp="$(date +%Y%m%d-%H%M%S)"

step() { echo "$log_prefix $*"; }
fail() { echo "$log_prefix ERROR: $*" >&2; exit 1; }

[[ "$(uname)" == "Darwin" ]] || fail "macOS only"
command -v brew >/dev/null || fail "Homebrew is missing: install it from https://brew.sh, then re-run"

install_file() {
  local source_file="$1" target_file="$2"
  mkdir -p "$(dirname "$target_file")"
  if [[ -e "$target_file" ]] && ! cmp -s "$source_file" "$target_file"; then
    cp -p "$target_file" "$target_file.bak-$backup_stamp"
    step "backed up $target_file"
  fi
  cp "$source_file" "$target_file"
  step "wrote $target_file"
}

step "1/9 Homebrew packages"
brew install tmux git node python starship fzf zsh-autosuggestions zsh-syntax-highlighting fd ripgrep neovim coreutils jq
brew install --cask wezterm font-hack-nerd-font

step "2/9 Rust (builds the agent window)"
if [[ ! -x "$HOME/.cargo/bin/cargo" ]]; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
fi

step "3/9 Config files"
install_file "$repo_dir/config/tmux/tmux.conf" "$HOME/.tmux.conf"
install_file "$repo_dir/config/starship.toml" "$HOME/.config/starship.toml"
install_file "$repo_dir/config/wezterm/wezterm.lua" "$HOME/.config/wezterm/wezterm.lua"
install_file "$repo_dir/config/zshrc" "$HOME/.config/vim-ide/zshrc"
while IFS= read -r nvim_file; do
  relative_path="${nvim_file#"$repo_dir/config/nvim/"}"
  install_file "$nvim_file" "$HOME/.config/nvim/$relative_path"
done < <(find "$repo_dir/config/nvim" -type f)

zshrc_source_line='source "$HOME/.config/vim-ide/zshrc"'
touch "$HOME/.zshrc"
if ! grep -qxF "$zshrc_source_line" "$HOME/.zshrc"; then
  cp -p "$HOME/.zshrc" "$HOME/.zshrc.bak-$backup_stamp"
  printf '\n# vim-ide\n%s\n' "$zshrc_source_line" >> "$HOME/.zshrc"
  step "added the vim-ide line to ~/.zshrc"
fi

step "4/9 Helper scripts"
mkdir -p "$HOME/.local/bin"
# nv used to be a link to dev: remove the link so writing nv doesn't overwrite dev through it.
[[ -L "$HOME/.local/bin/nv" ]] && rm "$HOME/.local/bin/nv"
for script_name in dev nv tks o open-in-left-nvim agent-tree-popup claude-prompt-is-empty claude-session-to-pane; do
  install_file "$repo_dir/bin/$script_name" "$HOME/.local/bin/$script_name"
  chmod +x "$HOME/.local/bin/$script_name"
done

step "5/9 Agent window (agent-tree)"
(cd "$repo_dir/agent-tree" && "$HOME/.cargo/bin/cargo" build --release)
install -m 755 "$repo_dir/agent-tree/target/release/agent-tree" "$HOME/.local/bin/agent-tree"

step "6/9 Claude Code session hook"
python3 -I - <<'PYTHON_EOF'
import json, os, shutil, time
path = os.path.expanduser("~/.claude/settings.json")
settings = {}
if os.path.exists(path):
    shutil.copy(path, path + ".bak-" + time.strftime("%Y%m%d-%H%M%S"))
    with open(path) as settings_file:
        settings = json.load(settings_file)
hook_command = "$HOME/.local/bin/claude-session-to-pane"
session_start_groups = settings.setdefault("hooks", {}).setdefault("SessionStart", [])
already_added = any(
    hook.get("command") == hook_command
    for group in session_start_groups
    for hook in group.get("hooks", [])
)
if not already_added:
    session_start_groups.append({"hooks": [{"type": "command", "command": hook_command}]})
os.makedirs(os.path.dirname(path), exist_ok=True)
with open(path, "w") as settings_file:
    json.dump(settings, settings_file, indent=2)
print("[vim-ide-install] Claude hook ready in", path)
PYTHON_EOF

step "7/9 tmux plugins"
if [[ ! -d "$HOME/.tmux/plugins/tpm" ]]; then
  git clone https://github.com/tmux-plugins/tpm "$HOME/.tmux/plugins/tpm"
fi
tmux new-session -d -s vim-ide-setup
"$HOME/.tmux/plugins/tpm/bin/install_plugins"
tmux kill-session -t vim-ide-setup

step "8/9 Neovim plugins"
nvim --headless '+Lazy! restore' +qa
# language servers for Lua, Python and TypeScript (C++ uses Apple's clangd)
nvim --headless '+MasonInstall lua-language-server pyright typescript-language-server' +qa

step "9/9 nv app (WezTerm renamed to nv, Neovim icon, pinned in the Dock)"
"$repo_dir/macos/install-nv-app.sh"

step "done. Click nv in the Dock, or cd into a folder and run: nv"
