# design: status

2026-11-30. The worker delivery path and its offline acceptance target are
described in [design.md](design.md), sections 1 and 9. Close runs candidate
assertions from the snapshot and selects the published budget baseline in
the source checkout. Sections 2–8 retain historical detail for interpreting
earlier receipts.

- **Not yet:** 1: close still makes every package's tests run on any
  edit of `.config/nextest.toml`, not only where what close reads of it
  changed. [in flight: change 26627]
