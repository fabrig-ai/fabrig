# composed-catalogue: status

2026-12-01. Where the tree's code lags or departs from [composed-catalogue.md](composed-catalogue.md).

- **Not yet:** 2, 3: the composed world leaves `CLOSE_REFUSED` out
  while the forge client's call table is full, by the capability
  refresh's exclusion, and gives a case that plans it one more call
  (`temper-system-world`'s `composed/workload/faults/forge.rs`,
  `begin_close_refusal`; `setup.rs`, `limits`) [in flight: change 29588].
