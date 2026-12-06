# files: status

2026-12-06. Where temper's code lags or departs from [files.md](files.md).

- **Not yet:** 5.2, *Refused*: `temper ctl` refuses before sending only an empty name or one past 128 bytes, in its own words; 5.3, *Busy*: a busy answer ends `task file`; 5.2 and 5.3 run `temper ctl`'s own code, not `../../client/forge/files.md`; 9, *`temper ctl`'s own*: no test of these. [in flight: change 37358]
