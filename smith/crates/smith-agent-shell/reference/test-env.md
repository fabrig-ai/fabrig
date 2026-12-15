# smith: test environment

Hand-written until smith has a test table. The program-child exec test sets
both variables when it re-runs its own test binary.

## Test

### `SMITH_TEST_CHILD_PROGRAM`

- **Set:** test
- **Reads**
- **Form:** PATH
- **Absent:** Run the parent side of the test.
- Name the program path the child tries to exec.
- **Notes:** Setting this variable selects the child side of the test.

### `SMITH_TEST_CHILD_PARENT`

- **Set:** test
- **Reads**
- **Form:** PID (decimal)
- **Absent:** Run the parent side if the program variable is also unset;
  the child side requires a PID.
- Name the parent PID the child checks before exec.
- **Notes:** The test passes a mismatched PID to check setup failure.
