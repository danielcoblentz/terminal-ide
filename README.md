# terminal-ide

A terminal IDE for macOS: **Neovim** on the left, a shell at the top right and **Claude Code** at the bottom right, all inside **tmux**, in a WezTerm window themed rose-pine moon, installed as the **nv** app with the Neovim icon. A small Rust "agent window" shows what each Claude session and sub-agent is changing.

```
┌───────────────┬──────────────┐
│               │ zsh          │
│    nvim       ├──────────────┤
│               │ Claude Code  │
└───────────────┴──────────────┘
  1:zsh*  2:zsh              ● agents
```

## Install

Needs macOS on Apple Silicon and [Homebrew](https://brew.sh).

```sh
git clone https://github.com/danielcoblentz/terminal-ide.git
cd terminal-ide
./install.sh
```

The script is safe to re-run. It backs up every file it replaces as `<file>.bak-<time>` and deletes nothing. It does, in order:

1. Installs tmux, neovim, Python (as `python` and `pip`), starship, fzf, fd, ripgrep, coreutils, jq, WezTerm and the Hack Nerd Font with Homebrew
2. Installs Rust if missing
3. Writes the tmux, WezTerm, starship, Neovim and zsh configs (zsh is added as one `source` line in `~/.zshrc`)
4. Installs the helper scripts into `~/.local/bin`
5. Builds the agent window and installs it as `~/.local/bin/agent-tree`
6. Adds a Claude Code `SessionStart` hook to `~/.claude/settings.json`
7. Installs tmux plugins (tpm and the rose-pine theme)
8. Installs the Neovim plugins at the versions pinned in `lazy-lock.json`
9. Renames `WezTerm.app` to `nv.app`, gives it the Neovim icon and pins it in the Dock (`macos/install-nv-app.sh`)

Then install Claude Code with the native installer (`curl -fsSL https://claude.ai/install.sh | bash`), not npm. tmux has to see the pane's command as `claude` for the agent window to work.

**Start it:** `cd` into any folder and run `nv`. The layout opens in that folder, fullscreen, and nvim's file search covers everything inside it. From another terminal (like Terminal.app) `nv` opens a new nv window; inside nv or tmux it builds the layout in place. Clicking nv in the Dock opens it on your home folder.

**Check it worked:** `tmux -V`, `nvim --version`, `ls ~/.local/bin/agent-tree`, and `jq .hooks ~/.claude/settings.json` all succeed.

## Features

### Layout (`dev`)
- `nv [folder]` opens the layout for that folder (default: the current one), in a new nv window if you're not in one already.
- `dev [folder]` builds or reattaches the layout in the current terminal: nvim left (55%), shell top right, Claude bottom right, plus window 2 as a plain zsh. The session is named after the folder; two folders with the same name get separate sessions.
- `tks` saves every file open in nvim, quits nvim and closes the session you're in along with its nv window. When that was the last window, nv quits, as if it was never open. If something can't be saved (like a new buffer with no file name), it closes nothing and leaves nvim open so you can see why. `tks <name>` closes another session.
- `dev --new-window [folder]` adds the same layout as a new window with a fresh Claude.
- `DEV_SESSION_NAME=name dev` starts a second session in the same folder. `DEV_CLAUDE_CMD="claude --dangerously-skip-permissions" dev` starts Claude in that mode. `DEV_NO_ATTACH=1` builds without attaching.
- `o <file[:line]>` opens a file in the nvim pane next to you. `open-in-left-nvim --diff <file>` shows its git diff there.

### Agent window
Open with `Ctrl+b a`, a click on `● agents` in the tmux bar, or `←` at the start of an empty Claude prompt. It covers the bottom-right pane.
- **Sessions**: every Claude session in this tmux session, ordered waiting, working, idle. Sub-agents are nested under the agent that started them.
- Each row shows a status mark, the name, `[▸ N files +X −Y]` from that agent's own edits, and its age.
- **This commit**: the branch and every uncommitted file in the pane's folder, refreshed every 3 seconds.

| Key | Does |
|---|---|
| `↑` `↓` / `j` `k` | Move |
| `Enter` | On an agent: show or hide its files. On a file: open its diff in nvim |
| `Enter` `Enter` | Jump to that agent's Claude pane |
| `n` | New window with the same layout and a fresh Claude |
| `r` | Refresh |
| `q` / `Esc` | Close |

### Diff view (nvim)
One inline view like `git diff`: added lines green, deleted red. `Ctrl+D` switches to the plain file and back.

### Neovim (leader = Space)
| Keys | Does |
|---|---|
| `Esc` | Save |
| `Space f` / `Space F` | Find any file / find code files |
| `Space s` / `Space S` | Search text in everything / in code |
| `Space b` | Open buffers |
| `Space e` | File browser (oil) |
| `Space g` | Neogit |
| `gd` `gr` `K` | Definition, references, hover |
| `Space ca` / `Space rn` | Code action / rename |

Search covers the folder nvim was started in (the one you ran `nv` in), including hidden and gitignored files, and skips only build output (`target build .gradle node_modules generated dist out .idea .git`). Code search covers `rs kt kts java cs xaml sql toml md ps1 sh bat cmd ts tsx js jsx json css html`; edit `source_extensions` in `config/nvim/lua/plugins/navigation.lua` to change it. Plugins: rose-pine, oil, snacks, which-key, neogit, diffview, gitsigns, mason, lspconfig (lua_ls, pyright, ts_ls, clangd), nvim-cmp, LuaSnip.

### tmux (prefix `Ctrl+b`)
`h j k l` move between panes, `%` and `"` split in the same folder, `c` new window, `y` copy mode (`v` select, `y` copy to the clipboard), `r` reload config, `I` install plugins. Mouse is on, history is 50,000 lines, the status bar is on top.

### Shell
starship prompt, autosuggestions (`Tab` or `Ctrl+F` accepts), syntax highlighting, fzf (`Ctrl+R` history, `Ctrl+T` files, `Alt+C` folders). Aliases: `..`, `add`, `push`, `pull`, `m` (git switch main), `cc` (Claude with `--dangerously-skip-permissions`).

### WezTerm
rose-pine moon, 80% opacity with blur, Hack Nerd Font 13, unfocused windows dim, `Ctrl+C` copies a selection (otherwise interrupts), `Ctrl+V` pastes.

## Layout of this repo

```
install.sh            installer
config/               tmux, wezterm, starship, zsh, nvim
bin/                  helper scripts copied to ~/.local/bin
agent-tree/           Rust source of the agent window (cargo test, cargo build --release)
```

## Troubleshooting

- **Agent window shows no sessions**: Claude must be the native install, and the pane must have been started after step 6 of the installer.
- **Typing feels laggy**: the WezTerm blur and transparency use the GPU. Set `window_background_opacity = 1.0` and remove `macos_window_background_blur` in `config/wezterm/wezterm.lua`.
- **After `brew upgrade wezterm`**: Homebrew puts a fresh `WezTerm.app` back. Run `macos/install-nv-app.sh` again to turn it into nv.
- **Undo**: restore any `*.bak-<time>` file next to the one it replaced.

## Credits

This setup stands on other people's work:
- [Neovim](https://neovim.io) and the plugins listed above, each by their authors
- [tmux](https://github.com/tmux/tmux) and [tpm](https://github.com/tmux-plugins/tpm)
- The tmux configuration is based on Kun Chen's
- [rose-pine](https://rosepinetheme.com) colors for tmux, nvim and WezTerm
- [WezTerm](https://wezterm.org), [starship](https://starship.rs), [fzf](https://github.com/junegunn/fzf)
- [ratatui](https://ratatui.rs) and [crossterm](https://github.com/crossterm-rs/crossterm) for the agent window
