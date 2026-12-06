# files: status

2026-12-06. Where the tree's code lags or departs from [files.md](files.md).

- **Not yet:** 1 to 3 and 5: `temper-client-domain-forge` holds no `forge::files`; the root and `temper ctl` each write the protocol themselves. [in flight: change 37356]
- **Not yet:** 4, *The root*: the root sends and downloads through its own code (`temper-client-domain-pages`, `pages/chat/files`), not the module. [in flight: change 37357]
- **Not yet:** 4, *`temper ctl`*: `temper ctl` sends and downloads through its own code (`temper-client-tools`, `chat_files`), not the module. [in flight: change 37358]
