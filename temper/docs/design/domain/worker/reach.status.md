# reach: status

2026-12-15. Where the tree's code lags or departs from [reach.md](reach.md).

- **Not yet:** 2, 3, 4, 8, 9, 12: the program's executable is resolved once at startup and that one file granted to every later spawn; a broken program link at startup makes confinement unavailable; preflight counts the executable only where no stock path covers it. [in flight: change 40912]
- **Not yet:** 12: the Linux process story that moves the program's link between two confined attempts. [in flight: change 40913]
