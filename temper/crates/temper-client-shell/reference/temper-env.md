# temper: environment

Generated from temper's table (`skein/docs/design/runtime/shell-table.md`, 1.3): a test checks it byte for byte, and the tree's rewrite switch rewrites it.

## Public

### `HOME`

- **Set:** public
- **Reads**
- **Form:** DIR
- **Absent:** A directory setting needs an absolute XDG base or an explicit value.
- Base for a setting's directory when its XDG base is unusable.
- **Notes:** Only absolute paths are used.

### `XDG_CONFIG_HOME`

- **Set:** public
- **Reads**
- **Form:** DIR
- **Absent:** Use $HOME/.config when HOME is absolute.
- Base for a setting's configuration directory, before the tool's name.
- **Notes:** Only absolute paths are used.

### `XDG_DATA_HOME`

- **Set:** public
- **Reads**
- **Form:** DIR
- **Absent:** Use $HOME/.local/share when HOME is absolute.
- Base for a setting's data directory, before the tool's name.
- **Notes:** Only absolute paths are used.

### `XDG_CACHE_HOME`

- **Set:** public
- **Reads**
- **Form:** DIR
- **Absent:** Use $HOME/.cache when HOME is absolute.
- Base for a setting's cache directory, before the tool's name.
- **Notes:** Only absolute paths are used.

### `XDG_STATE_HOME`

- **Set:** public
- **Reads**
- **Form:** DIR
- **Absent:** Use $HOME/.local/state when HOME is absolute.
- Base for a setting's state directory, before the tool's name.
- **Notes:** Only absolute paths are used.

### `XDG_RUNTIME_DIR`

- **Set:** public
- **Reads**
- **Form:** DIR
- **Absent:** Use the deployment data directory's link file.
- Runtime directory for the engine link file.

### `SSH_CONNECTION`

- **Set:** public
- **Reads**
- **Form:** CONNECTION
- **Absent:** Check SSH_TTY and the display variables.
- An SSH session prevents opening a browser on the remote host.

### `SSH_TTY`

- **Set:** public
- **Reads**
- **Form:** TTY
- **Absent:** Check SSH_CONNECTION and the display variables.
- An SSH terminal prevents opening a browser on the remote host.

### `DISPLAY`

- **Set:** public
- **Reads**
- **Form:** ADDRESS
- **Absent:** On Linux, use WAYLAND_DISPLAY to identify a graphical session.
- The X display, when opening a browser on this host.

### `WAYLAND_DISPLAY`

- **Set:** public
- **Reads**
- **Form:** NAME
- **Absent:** On Linux, use DISPLAY to identify a graphical session.
- The Wayland display, when opening a browser on this host.

### `PATH`

- **Set:** public
- **Reads**
- **Form:** DIRS
- **Absent:** Optional executables are not discovered.
- Search path for optional executables and child programs.

### `COLORFGBG`

- **Set:** public
- **Reads**
- **Form:** COLOURS
- **Absent:** Use the default terminal background.
- Terminal foreground and background colours.

### `COLORTERM`

- **Set:** public
- **Reads**
- **Form:** NAME
- **Absent:** Use the terminal's indexed colours.
- Terminal true-colour capability.

### `TERM_PROGRAM`

- **Set:** public
- **Reads**
- **Form:** NAME
- **Absent:** Draw the TUI header's mark.
- Terminal application; Apple_Terminal draws the TUI header without its mark.

### `SSL_CERT_FILE`

- **Set:** public
- **Reads**
- **Form:** FILE
- **Absent:** Use the machine's certificate trust.
- Certificate trust file for HTTPS connections.

### `TEMPER_CONFIG`

- **Set:** public
- **Reads**
- **Form:** CONFIG
- **Absent:** default $XDG_CONFIG_HOME/temper
- **Twin of:** `--config`
- Configuration files.

### `TEMPER_DATA`

- **Set:** public
- **Reads**
- **Form:** DATA
- **Absent:** default $XDG_DATA_HOME/temper
- **Twin of:** `--data`
- The deployment's data and secrets.

### `TEMPER_CACHE`

- **Set:** public
- **Reads**
- **Form:** CACHE
- **Absent:** default $XDG_CACHE_HOME/temper
- **Twin of:** `--cache`
- Binaries that can be fetched again.

### `CLAUDE_CONFIG_DIR`

- **Set:** public
- **Reads**
- **Form:** DIR
- **Absent:** Use $HOME/.claude.
- Base directory for Claude Code's personal skills.
- **Notes:** Only an absolute path is used.

## Internal

### `TEMPER_INTERNAL_SITE`

- **Set:** internal
- **Reads**
- **Form:** ORIGIN
- **Absent:** Use https://fabrig.ai (port 443).
- Loopback HTTPS origin for a test's temper-box download.
- **Notes:** Only https://127.0.0.1:PORT, https://[::1]:PORT or https://localhost:PORT, with nothing after the port.

### `TEMPER_INTERNAL_COMMIT`

- **Set:** internal
- **Reads**
- **Form:** COMMIT
- **Absent:** The build script supplies unknown in a debug build and when git identity is unavailable.
- The build's commit and tracked-file dirty mark.
- **Notes:** Read at compile time from temper-version's build script alone; not a runtime override.

### `TEMPER_INTERNAL_RECORD`

- **Set:** internal
- **Reads**
- **Form:** VALUE
- **Absent:** Record nothing.
- Record the TUI into its directory.
- **Notes:** Any nonempty value enables recording; an empty value is unset.
