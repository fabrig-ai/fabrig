# owner-sign-off: execution

2026-12-01. How [owner-sign-off.md](owner-sign-off.md) gets built. It designs nothing: its goal writes its own design from the draft as it runs, and lands whole, with its own tests. Plans use the focused and fuzzy suites alone, world tests among them; walks come after landing, on the user's word. Main stays redeployable to dev.fabrig.ai at every landing, and each build talks to the one before it.

## 1. The goals

| Goal | Draft parts | Needs | State |
|---|---|---|---|
| O1, exact coverage and the sign-off in Needs you: the walk of the two trees with the forge kit's `Tree` reads, bounded by `forge.tree_reads`, deciding the `.temper/` check's categories and rules' `Touched`; the owners' person task pinned to the head, its answer counted as a sign-off beside the forge's approvals and recorded with the change; no refusal of `ci.toml` for want of a signer; the `sign-off` wait naming its task | 3, 4, 5 | nothing | not started |

## 2. Order

- **On the user's approval,** alone.
- **After landing:** a walk, on the user's word, covers a landing of more files than the forge lists that leaves `.temper/` alone and lands with no owner asked; one that edits `.temper/ci.toml`, asked in Needs you, approved there and landed; a new head withdrawing the ask and asking again; an approval on the forge still counting; and a project whose owner has no forge account signing in temper. At the redeploy that carries it, fabrig's `.temper/ci.toml` stays on main.
