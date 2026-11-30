# landing-forming: status

2026-11-30. Where temper's code lags or departs from [landing-forming.md](landing-forming.md).

- **Not yet:** 3: a change of a train jig refused waits with no deadline, rather than holding at the step figure. [in flight: change 27452]
- **Not yet:** 4: a taskless landing with an entry in its outbox refuses the start, rather than being settled and ended (`landing-liveness.md`, 6.2). [in flight: change 27448]
- **Departs:** 3: jig's reason is stored and logged as its variant name, because the sans-I/O domain does not format Rust `Debug` text.
