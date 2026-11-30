<h1 align="center">ComfyUI TUI Launcher</h1>

<p align="center">A simple ComfyUI TUI launcher that gives you complete control over ComfyUI from a terminal when GUI is not accessible.<br>Inspired by the launcher made by <a href="https://space.bilibili.com/12566101">秋葉aaaki@bilibili</a>.</p>

<p align="center"><img src="images/example.gif" alt="Screenshots" width="800"></p>

## Features

- **Works everywhere a terminal does** - SSH sessions, Docker containers, headless servers, WSL, etc.
- **Full version management** - Switch between stable release tags or any individual commit; update, rollback, enable, disable, or uninstall extensions one by one.
- **Manager-compatible node setup** - Node installs and source changes process Python dependencies and `install.py`, preferring the installed ComfyUI-Manager policy with a built-in fallback.
- **Portable version** - Build with `--features portable` and everything the launcher owns lives under `<exe_dir>/local_data/`.
- **Mouse and keyboard** - A full TUI with resize support; works with a mouse where the terminal allows it, fully operable by keyboard alone. Key bindings are provided below, which dynamically change according to the current focus, so that you do not need to remember any hotkeys.
- **i18n support** - Switch the interface language instantly without restarting. Translations are embedded at build time; see [Contributing](CONTRIBUTING.md) to add a locale.
- **Mirrors and accelerations** - Configure your own GitHub, Huggingface, etc. proxy/mirror endpoints.
- **Configurable process lifecycle** - Choose whether normal exits and crashes close the launcher, return to a fresh launcher screen, or automatically retry after crashes.

## Installation

Prerequisites: a stable Rust toolchain (`rust-toolchain.toml` selects `stable`) and `git` on `PATH`.

```sh
# System install - config lives in standard OS directories.
cargo build --release

# Portable - config, cache, and logs live next to the binary.
cargo build --release --features portable
```

The binary lands at `target/release/comfyui-tui-launcher` (`.exe` on Windows). Copy it wherever you like.

## Configuration

| Mode | Platform | Configuration directory |
|------|----------|-------------------------|
| System | Linux | `$XDG_CONFIG_HOME/comfyui-tui-launcher/` or `~/.config/comfyui-tui-launcher/` |
| System | macOS | `~/Library/Application Support/comfyui-tui-launcher/` |
| System | Windows | `%APPDATA%\comfyui-tui-launcher\` |
| Portable | All | `<exe_dir>/local_data/config/` |

`launcher_config.toml` stores launcher preferences; `comfyui_config.toml` stores
ComfyUI setting overrides. Settings schemas and translations are embedded in the
binary. Launcher configuration is separate from ComfyUI; version-management and
node-install actions modify the selected installation.

ComfyUI settings are checked in the background with the selected installation's
argument parser and Python interpreter. Unsupported managed settings stay saved
and appear unavailable; invalid values, conflicting options, and unsupported
extra arguments block launch with the original diagnostic. The displayed launch
command and the launched process use the same checked arguments. See the
[complete settings reference](docs/comfyui-settings.md) for input syntax,
compatibility rules, and all available settings.

## Clipboard

Copy actions use two portable paths:

- Normal desktop sessions use the native Windows, macOS, X11, or Wayland clipboard.
- SSH, Mosh, tmux, Zellij, GNU Screen, and Herdr sessions send the copy to the outer terminal, so an SSH server never tries to contact a remote X11 display.

Terminal copying uses OSC 52. tmux 3.2 or newer is the only special case: the launcher uses `tmux set-buffer -w`, which works with tmux's secure default `set-clipboard=external`. The tmux client still needs the `clipboard`/`Ms` terminal capability; see the [tmux clipboard guide](https://github.com/tmux/tmux/wiki/Clipboard).

The terminal emulator must allow OSC 52 clipboard writes. Zellij, current Herdr releases, Mosh, GNU Screen, and other transports must pass OSC 52 through. OSC 52 has no portable acknowledgement, so a success notice means the request reached the outer terminal; the terminal's security policy still decides whether to accept it.
