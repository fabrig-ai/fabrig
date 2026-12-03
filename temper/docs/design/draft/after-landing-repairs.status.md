# after-landing-repairs: status

2026-12-03. Where the design lags or departs from [after-landing-repairs.md](after-landing-repairs.md).

- **Design lags:** none.
- **Design departs:**
  - 7, *Blamed wrongly*: `blame` moves a finding's blame only to a landing the landing log holds on the tier's branch, since the log is where a landing's members, goals and persons are kept; a landing it let go is refused (`../domain/red-repairs.md`, section 3). The goal's designer, 2026-11-19.
  - 9, *Kind 4*: `repairs` is not refused without findings on, since kind 4's `findings` member isn't built and red findings file under `wait: landed` alone; the check waits for that member (`../domain/red-repairs.md`, sections 7 and 11). The goal's designer, 2026-11-19.
  - 5, *Its repair is named*: `Fixes #n` in the home names the finding whose issue is n, so it names no red finding until findings have issues (`../domain/findings.md`, section 2), and a landing names one by a member's pull request body's `Fixes-finding: n`, not yet by its commits' trailers, which the landing log doesn't keep (`../domain/red-findings.md`, sections 6 and 12). The goal's designer, 2026-11-19: the mechanisms the draft's letter needs aren't built, and the run's comments still name the repair.
  - 5, *Never evicted*: at most 8 filings wait for room per tier; one past them is counted, not kept, and a later run files its failures again, without its blame (`../domain/red-findings.md`, section 7). The goal's designer, 2026-11-19: the tier's record is bounded, and the findings full of uncleared work is rare.
  - 6, *A milestone's reds*: an ended milestone's row on Home and Work says the reds its goals owed when its ended group was last read, which is again only as that group's mark grows; its page, the status agent's line and `milestone show` count them as they read (`../domain/red-findings.md`, section 10, *As fresh as the read*). The goal's designer, 2026-11-19: no mark reaches an ended group's row alone, and its page says what is owed now.
  - 7, *Routine*: the stock tables' routine-repair item reads "routine repairs after landing", where the draft has "a repair goal for a routine red after landing", so that Decided for you says the rule alone, "Allowed: routine repairs after landing." (`../domain/red-repairs.md`, section 9; `../client/pages/home-decisions.md`, 1, *What allowed it*). The user, 2026-12-02.
  - 8, *Its words*: where the triager's words open with a title line of at most 60 characters, that line is the goal's title in place of `Repair K tests failing in TIER`, the rest of its words below it, so that the title says in plain words what broke and since what (`../domain/red-repairs.md`, 4.4). The user, 2026-12-02.
- **Open:** none.
