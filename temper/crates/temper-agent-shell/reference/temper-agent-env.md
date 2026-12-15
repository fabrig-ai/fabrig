# temper-agent: environment

Generated from temper-agent's table (`skein/docs/design/runtime/shell-table.md`, 1.3): a test checks it byte for byte, and the tree's rewrite switch rewrites it.

## Public

### `SSL_CERT_FILE`

- **Set:** public
- **Reads**
- **Form:** FILE
- **Absent:** Use the machine's certificate trust.
- Certificate trust file for HTTPS connections.

## Internal

### `TEMPER_INTERNAL_DUMP_LLM`

- **Set:** internal
- **Reads**
- **Form:** DIR
- **Absent:** Do not dump model requests.
- Directory for agents' model request dumps.
- **Notes:** The box's worker reads it and sets it for its agents. An empty value disables dumping; a relative path is taken from the working directory.

### `TEMPER_INTERNAL_COMMIT`

- **Set:** internal
- **Reads**
- **Form:** COMMIT
- **Absent:** The build script supplies unknown in a debug build and when git identity is unavailable.
- The build's commit and tracked-file dirty mark.
- **Notes:** Read at compile time from temper-version's build script alone; not a runtime override.
