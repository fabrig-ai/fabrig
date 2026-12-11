# renewed-sign-ins: status

2026-12-11. Where the design lags or departs from [renewed-sign-ins.md](renewed-sign-ins.md).

- **Design departs:** 6: box connect verifies a saved bearer by a watch of `me`, and a watch's opening is an exchange that renews a due sign-in (section 4), so setup renews the sign-in it reuses when due, where section 6 has setup renew nothing. It still never signs in afresh, reuses the same sign-in and credential, and prints the expiry its stream opened with (`temper/docs/design/protocol/setup/box-connect.md`, sections 1 and 3). Why: sections 4 and 6 disagree on a watch's opening, and a use that renews is the request's intent; excepting one watch would add a rule for nothing. Decided by the goal's designer, 2026-12-11.
