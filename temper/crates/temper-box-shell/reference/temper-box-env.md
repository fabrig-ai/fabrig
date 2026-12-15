# temper-box: environment

Generated from temper-box's table (`skein/docs/design/runtime/shell-table.md`, 1.3): a test checks it byte for byte, and the tree's rewrite switch rewrites it.

## Public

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

### `PATH`

- **Set:** public
- **Reads**
- **Form:** DIRS
- **Absent:** Optional executables are not discovered.
- Search path for optional executables and child programs.

### `TERM`

- **Set:** public
- **Reads**
- **Form:** NAME
- **Absent:** Use terminal output without terminal-specific links.
- Terminal type for links and terminal output.

### `LISTEN_FDS`

- **Set:** public
- **Reads**
- **Form:** N
- **Absent:** Open the configured listeners.
- Inherited listeners beginning at file descriptor 3.

### `SSL_CERT_FILE`

- **Set:** public
- **Reads**
- **Form:** FILE
- **Absent:** Use the machine's certificate trust.
- Certificate trust file for HTTPS connections.

### `XDG_RUNTIME_DIR`

- **Set:** public
- **Reads**
- **Form:** DIR
- **Absent:** Use the deployment data directory's link file.
- Runtime directory for the engine link file.

### `TEMPER_JOB`

- **Set:** public
- **Sets**
- **Form:** DIR
- **Absent:** Set when a worker runs a job's scripts.
- The job's directory, set for its scripts.

### `TEMPER_CLOSE_REFUSAL`

- **Set:** public
- **Sets**
- **Form:** 3
- **Absent:** The close command uses its exit statuses from before typed refusals.
- Asks the close command to report a typed refusal with exit status 3.

### `TEMPER_CLOSE_RESULT_BYTES`

- **Set:** public
- **Sets**
- **Form:** BYTES
- **Absent:** The close checker uses 512 bytes, also used for values that are not whole decimals of at least 512.
- Maximum bytes in the close command's typed refusal, including its newline.

### `TEMPER_CLOSE_OUTDATED`

- **Set:** public
- **Sets**
- **Form:** 3
- **Absent:** The close command runs without the outdated ask.
- Asks the close command to report an outdated finding with exit status 3.

### `TEMPER_CHECKPOINT`

- **Set:** public
- **Sets**
- **Form:** DIRECTORY
- **Absent:** Set for every held command; an inherited value is replaced.
- The held checkpoint's absolute directory, set for checkpoint --hold's child.
- **Notes:** The checkpoint lock stays held until the child is closed.

### `CLAUDE_CONFIG_DIR`

- **Set:** public
- **Reads**
- **Form:** DIR
- **Absent:** Use $HOME/.claude.
- Base directory for Claude Code's personal skills.
- **Notes:** Only an absolute path is used.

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

## Internal

### `TEMPER_INTERNAL_WAIT_CHECK`

- **Set:** internal
- **Reads**
- **Form:** SWITCH
- **Absent:** Check in debug builds only.
- Check the service wait boundary.

### `TEMPER_INTERNAL_CUT_AT_LISTEN`

- **Set:** internal
- **Reads**
- **Form:** FILE
- **Absent:** Do not cut the start.
- Abort once at the client listener, creating this marker.
- **Notes:** Requires TEMPER_INTERNAL_WAIT_CHECK. An existing marker keeps the next start running.

### `TEMPER_INTERNAL_FORGE_NO_REGISTRATION`

- **Set:** internal
- **Reads**
- **Form:** SWITCH
- **Absent:** Register the first account.
- Use links only instead of registering a first account.

### `TEMPER_INTERNAL_FAKE_BOX_PORTS`

- **Set:** internal
- **Reads**
- **Form:** PORTS
- **Absent:** Reserve available ports.
- Choose the fake box's nine listener and peer ports.
- **Notes:** Nine comma-separated nonzero ports; used only for a new sandbox.

### `TEMPER_INTERNAL_COMMIT`

- **Set:** internal
- **Reads**
- **Form:** COMMIT
- **Absent:** The build script supplies unknown in a debug build and when git identity is unavailable.
- The build's commit and tracked-file dirty mark.
- **Notes:** Read at compile time from temper-version's build script alone; not a runtime override.

### `TEMPER_INTERNAL_BUNDLE`

- **Set:** internal
- **Reads**
- **Form:** embed|none
- **Absent:** Embed the browser's bundle.
- Select whether the build embeds the browser's bundle.
- **Notes:** Read by temper-client-bundle's build script; none skips the nested browser build. Not a runtime override.

### `TEMPER_INTERNAL_DUMP_LLM`

- **Set:** internal
- **Reads**
- **Form:** DIR
- **Absent:** Do not dump model requests.
- Directory for agents' model request dumps.
- **Notes:** The box's worker reads it and sets it for its agents. An empty value disables dumping; a relative path is taken from the working directory.

### `TEMPER_INTERNAL_WORKSPACE_REUSE`

- **Set:** internal
- **Reads**
- **Form:** ANY
- **Absent:** Start with fresh worker workspaces.
- Reuse worker workspaces across restarts.
- **Notes:** Any nonempty value enables reuse; an empty value leaves it off. Never a shipped default.

### `TEMPER_INTERNAL_SCRIPTED_LISTENER`

- **Set:** internal
- **Reads**
- **Form:** SOCKET
- **Absent:** Choose loopback port 8370 when free, otherwise a kernel-assigned port.
- The scripted model's listener retained by the supervising box.
- **Notes:** The box passes the chosen address before composing its worker and hands the listener to the fake LLM.
