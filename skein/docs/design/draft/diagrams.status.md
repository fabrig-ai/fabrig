# diagrams: status

2026-11-30. Where the design lags or departs from [diagrams.md](diagrams.md).

The design carries sections 2 to 8: `../ui/tree.md`, 1.3 and 1.5, and `../ui/markdown.md`, 1, and `../ui/scenes.md`, 2 and 5, and `../ui/README.md`, 13, and `../ui/testing.md`, 1, and `../ui/README.md`, 15; `../ui/web/svg.md`, 1, and `../ui/web/README.md`, 10; `../ui/text.md`, section 5; and temper's `temper/docs/design/client/pages/README.md`, `temper/docs/design/client/web/look.md`, and `temper/docs/design/domain/agent/agents.md`. The user's word of 2026-11-07 released this draft and settled `diagrams.md`, section 10's first three questions, and overrides its preamble and that section's words on them: skein-ui owns the flow's kind, and a scene may say its height.

- **Design departs:** 1 and 8: the acceptance cases don't sit beside this draft, since a test reads only its own package's files or a dependency's export (`temper/docs/design/draft/archive/own-files.md`, 2, whose second milestone the user approved on 2026-11-30): the cases other crates' tests read are `skein-ui-fixtures`', the fallbacks and the case that stays code are skein-ui's flow tests', and the two narrower web goldens are skein-ui-web's (`../testing/layout.md`, 1). The `README.md` beside this draft lists where each is, and `preview.html` stays here. The second milestone's skein goal decided it, 2026-11-30, from that request.
- **Open:**
  - 10: acceptance cases as a practice beside drafts, and where they go once the design carries a draft.
