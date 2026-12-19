# QA pass 47, request 1: 1 findings at 5a8de655bba4

Fix each finding, each fix with a test in the lowest world that reproduces it, starting from the finding's lines. Deliver what the cases expected and nothing past it.

## 12. temper help way-gallery still says this build doesn't hold pair, while way copy pair writes it and way list offers it

Severity: low

Surface: ctl

Page: way

Area: help / way-gallery

Landings:
- goal 22114: Work with one agent in its own copy, landed by code
- goal 21405: Changes share a landing turn as their ways allow

Setup: temper/crates/temper-qa-tool/setups/ctl-hello/

Reproduction:

```text
ctl way list --project Hello
ctl way copy pair --into DIR
```

Expected: With landing 568 (pair.md) in the build, the gallery page tells a person the truth about pair: either it shows pair's way file and a way copy line, as hotfix and night-batch now do, or, if the gallery keeps it out of its built entries (../../../design/protocol/README.md: it becomes the stock landing exit), it no longer says the build lacks it

Seen: temper help way-gallery's pair entry reads 'This build doesn't hold it: it needs a pair's own copy and its Land this.' on build 5a8de655bb, yet ctl way list --project Hello lists 'pair  chat  You and one agent, in its own copy' among the stock ways, and ctl way copy pair --into DIR (a gallery copy, per temper help ctl-way) exits 0 writing .temper/ways/pair.toml (454 bytes, holds = ["copy"], offers = "land", producer = "handed"), .temper/charters/pair.md and ways.toml offering pair. The page's reason names exactly what landing 568 built.

Evidence (kept beside the QA ledger):
- evidence/12/help-way-gallery-pass47.txt

Earlier goals: none
