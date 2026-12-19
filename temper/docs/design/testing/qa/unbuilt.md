# Landed QA: unbuilt

What landed QA's old documents asked for that is not built, one item a line, with the document it came from.

- A deployment running landed QA: a home with its `qa.json`, a repository of the project, an agent command and the request's commands; `temper-qa run` as its service with `TEMPER_INTERNAL_QA_HOME` and the drive session's Chromium; a deployment's place where its cases are wanted; and its after-landing work calling `temper-qa wake` after moving main's ref. The tool is built; no deployment sets it up, which is its person's to do (landed QA's README.md and README.status.md).
- A deployment's build for landed QA: at each landed tip, building the box, its client, the drive tool, the deployment's engine, worker and agent and the web bundle, and handing them to `temper-qa build keep`; no deployment does it yet (builds.md and builds.status.md).
