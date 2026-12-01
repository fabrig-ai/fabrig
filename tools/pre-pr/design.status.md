# design: status

2026-12-01. The worker delivery path and its offline acceptance target are
described in [design.md](design.md), sections 1 and 9. Close runs candidate
assertions from the snapshot and selects the published budget baseline in
the source checkout. Sections 2–8 retain historical detail for interpreting
earlier receipts.

- **Not yet:** 6: *Compiler errors*: a failed build check or test listing names only rustc's first error, not one failure for each located error. 4.1: a listing that fails to build still makes a single `build` or `build fuzzy` failure. [in flight: change 29085]
