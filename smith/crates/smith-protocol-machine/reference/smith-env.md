# smith: environment

## Public

### `SMITH_CHECK_RESULTS`

- **Set:** public
- **Sets:** for a directory's checks, when its start names a results directory.
- **Form:** a directory path on the agent's file system, at most 4,096 bytes.
- **Absent:** unset when the start names none, even if configured in the command environment.
- The run creates the directory if missing before executing the check. The host
  keeps it as long as the workspace tree; smith never reads its contents.

See `smith/docs/design/domain/run-delivery.md`, section 1.1.

### `SMITH_PROGRAM_FILES`

- **Set:** public
- **Sets:** the host, in `smith-agent`'s spawn environment for a confined run with a program source.
- **Form:** the absolute path to the run's existing private program-files directory.
- **Absent:** without a host reach, run files go under `.runs` in the configured programs directory; with a host reach, program run files are unavailable.

See `smith/docs/design/protocol/agent.md`, section 3.

### `SMITH_REACH`

- **Set:** public
- **Sets:** the host, in `smith-agent`'s spawn environment for a confined run.
- **Form:** `1`; the agent reads presence, not the value.
- **Absent:** the agent does not describe a host reach in its instructions.

See `smith/docs/design/protocol/agent.md`, section 3.
