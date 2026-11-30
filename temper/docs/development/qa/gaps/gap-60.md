# QA gap 60: qa

Kind: qa

Owner: temper/draft/qa

Landing 532: goal 21394, temper reads and checks a repository's .temper folder

Commit: 6a31a5c5dca6d1efc0088e3b81eb355eb1df81f9

Session: 651

Why: A valid .temper folder (ways.toml, ways, charters, hooks) landing through a change, and its ways read from the repository, cannot be reached: QA's forge push lines make a branch of one commit with no way to choose its files, and nothing yet takes a project's ways or charters from the repository revision, so the only visible outcome is a refusal of a bad folder, which is off the happy path.

A landing closes this gap with the trailer `QA-gap: 60`.

