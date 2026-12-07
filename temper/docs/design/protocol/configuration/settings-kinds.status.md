# settings-kinds: status

2026-12-07. Where the tree's code lags or departs from [settings-kinds.md](settings-kinds.md).

- **Not yet:** 1: the forge reads kinds 2, 4 and 5 where a project's home or a repository holds no file, keeps kind 4's combine and caps over the file, judges a new value of kind 2, 4 or 5 rather than refusing it, and serves a client's read of kinds 2, 4, 5 and 6 [in flight: change 38706]
- **Not yet:** 1: ctl's and the agents' settings forms name `project-landing`, `project-gates`, `project-questions` and `landing-rule`'s `project` [in flight: change 38708]
- **Not yet:** 1: `ProjectLanding`, `ProjectGates` and `ProjectQuestions` keep their fields in the store's text and the client wire's, kinds 4's and 6's bounds are computed from them, and a stored kind 6 with the retired route is refused [in flight: change 38712]
