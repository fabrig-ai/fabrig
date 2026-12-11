# sign-in: status

2026-12-06. Where the tree's code lags or departs from [sign-in.md](sign-in.md).

- **Not yet:** 7, *Renewed by use* and *Past its saved expiry*: the component asks people nothing when it accepts a credential, keeps no renewed expiry, and answers a matching credential past its saved expiry signed out at once; its limits carry neither the lifetime nor `people.sign_ins` [in flight: change 39881].

- **Not yet:** *None at start*: the component has no `first_link` setting; every start draws its first printed link or takes the secret given `[in flight: change 36843]`.
- **Departs:** the whole document, *Never taken, nothing made*: a take admitted before
  expiry remains reserved until the core answers, even past the approval's
  expiry. `jig-protocol-engine-clients/src/approval.rs`, `State::sweep`
  and `next_deadline`, exclude `Decision::Taking`; `approval_whose` and
  `approval_reply` do not check the expiry again. The implementation
  explicitly preserves the reservation as a printed link's does, rather
  than enforcing the section's unconditional expiry. Seen by reading;
  no runtime result establishes this boundary.
