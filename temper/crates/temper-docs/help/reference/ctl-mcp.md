# temper ctl mcp

Kind: reference

Serve ctl tools over MCP on standard input and output.

## mcp

```
mcp [--wait-most DURATION]
  --wait-most DURATION: a duration: seconds, or a number with s, m or h; optional. Limit a wait to 1 through 1500 whole seconds; 240 when absent
Serve ctl tools over MCP on standard input and output
Prints: Only MCP messages on standard output
Key: none.
Requires a private, signed-in DIRECTORY with a loopback address.
Takes no --json and runs only from command-line arguments.
```
