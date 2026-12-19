# smith's shell and product: unbuilt

What smith's shell design (its README, commands.md, settings.md, and their status files) asked for and the code hasn't built. One line each; the map is [`README.md`](README.md).

- `--account NAME`, a flag of `smith`, `smith exec` and `smith check`, and the top-level `account` setting choose the account main's endpoint runs on for one invocation, refusing an account of another provider, naming both; and `/model` to another account's endpoint names `smith --chat NAME --account ACCOUNT` (commands.md; settings.md; commands.status.md).
- No preset names an account: the `anthropic` preset's endpoint takes, by default, the only account of its provider, where today it names `account = 'anthropic'` with `[accounts.anthropic]` holding `variable = 'ANTHROPIC_API_KEY'` (settings.md; settings.status.md).
- An endpoint of no model of the run whose provider has several accounts and none named is a warning of `smith check` (settings.md).
- A first run's lines: with no model, or no account for main's endpoint, `smith` and `smith exec` exit 2 printing what to add to `~/.config/smith/config.toml` (a model, and an `[accounts.chatgpt]` with `provider = "openai"` and `source = "sign_in"`) and the command to run after, `smith login chatgpt`; `smith login` prints them for an account the settings do not declare (settings.md; commands.md).
- An `isolate` option of the product spawns the agent of every run, once contained trees make spawning contain more than one process does (the shell's README).
- Raw terminal input, read a key at a time, with the terminal's mode restored at exit, for a richer view than the line-mode chat (the shell's README).
