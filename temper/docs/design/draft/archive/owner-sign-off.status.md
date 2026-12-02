# owner-sign-off: status

2026-12-01. Where the design lags or departs from [owner-sign-off.md](owner-sign-off.md).

4.4, made explicit by draft-9 on 2026-12-01, which is no departure: `temper_dir_sign_off` alone decides, on every forge, the playground's and one where no owner has an account included. Where it is on and a person holds the owner role, a change touching temper's method or `.temper/` asks an owner in Needs you ([../../domain/forge/temper-dir.md](../../domain/forge/temper-dir.md), 5). The limit to forges where an owner has an account was only ever about who could sign. Its default stays on, and `ci.toml` asks everywhere whatever it says.

- **Design departs:**
  - 3.1: the merge base a change's own edits are walked from is the one the forge names: the comparison's on GitHub, and the pull request's on Forgejo, whose comparison names none; where neither names one, a GitHub comparison past its 300 files among them, a head behind its base is walked from the base's tip, which may count the landing branch's own edits since the branch point as the change's, so it covers more, failing closed ([../../domain/forge/tree-walk.md](../../domain/forge/tree-walk.md), 2). The draft has the merge base "the one `Compare` names". Why: Forgejo's comparison answers no merge base, and the draft keeps each question's endpoints from it. The intent holds: the landing branch's own edits select no rule wherever the forge names the merge base. The goal's design, 2026-12-01.
- **Open:** none.
