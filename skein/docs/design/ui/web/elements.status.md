# elements: status

2026-12-06. Where the tree's code lags or departs from [elements.md](elements.md).

- **Departs:** 1: a progress's or a meter's value-text runs (`Run::ValueText`, a kind `skein/docs/design/ui/tree.md`, 1.4 does not list) are written as its `aria-valuetext` alone and shown in no body (`skein-ui-web/src/mapping.rs`, `text_run`), because the work-states look request's empty track names its value with no words on the bar.
