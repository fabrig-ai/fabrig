# fabrig

*Reliable, scalable and flexible agent-based software factory: write, prove, run.*

See [fabrig.ai](https://fabrig.ai) for more information.

**fabrig** is a software factory for fully automated development, where AI
agents can work mostly unattended, from writing code to QA testing to
production rollout and operations.

Its first part, called **temper**, is an application you can use today for
the "writing code" part of the factory.

## In a nutshell

temper has a TUI that you can use as a "structured" coding agent: each chat
(session) starts with a fresh checkout of your main branch and works in that
copy.

You can ask for small changes or bug fixes, which temper lands mechanically
once CI passes (the agent has no direct access to git or landing tools). Or
you can ask for bigger changes, such as a design for a new feature, and the
agent will offer you the best way to implement it, possibly as a goal or a
milestone with several agents working in parallel.

You can define your own ways by writing a `.temper/` configuration directory
in your repository. For example, you may want to require reviews or human
approvals, or use certain models for certain tasks. You can just describe to
a temper agent what you want your workflow to look like, and it will write
the `.temper/` directory for you, offered as a regular code change in your
repository, with its pull request.

The web interface lets you see what's going on and check the status of your
work.

You can also connect your own coding agent, through a skill using
`temper ctl`, or over MCP.

## Architecture

```
temper TUI             web client             your coding agent
direct, in your        decide and know,       through temper ctl
terminal               in a browser           or MCP
     |                      |                      |
     +----------------------+----------------------+
                            |
                            v
  +-------------------------------------+     changes,  +---------------------+
  | engine                              |<------------->| forge               |
  |   keeps every chat, task, setting   |    CI, landing| GitHub or Forgejo:  |
  |   runs your ways and rules as code  |               | your repositories,  |
  |   wakes an agent for judgement      |               | pull requests, CI   |
  |   lands what passed its checks      |               +---------------------+
  +-------------------------------------+                          ^
                    ^                                              |
                    | work out,                                    |
                    v results back                                 |
  +-------------------------------------+             git          |
  | workers                             |<-------------------------+
  |   check out your code, build, test  |
  |                                     |      prompts  +---------------------+
  |   +-------+  +-------+  +-------+   |-------------->| LLM providers       |
  |   | agent |  | agent |  | agent |   |               | Claude or ChatGPT,  |
  |   +-------+  +-------+  +-------+   |               | your account or an  |
  |   each in its own copy of your code |               | API key             |
  +-------------------------------------+               +---------------------+
```

You reach the **engine** through the temper TUI, the web client or your own
coding agent. The engine keeps every chat, task and setting, and does
everything it can as code: checks, merges, updates, retries. It sends work to
**workers**, where **agents** run in their own copies of your code and call
your LLM provider. The engine talks to your **forge** to open pull requests,
read your CI and land commits. See
[fabrig.ai/overview](https://fabrig.ai/overview/) for more.
