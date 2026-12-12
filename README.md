# fabrig

*Reliable, scalable and flexible agent-based software factory: write, prove, run.*

See [fabrig.ai](https://fabrig.ai) for more information.

The source code on GitHub is a read-only mirror of the
[fabrig repository on Forgejo](https://git.fabrig.ai/fabrig-ai/fabrig).
You can still [file issues on GitHub](https://github.com/fabrig-ai/fabrig/issues).

**fabrig** is a software factory for fully automated development, where AI
agents can work mostly unattended, from writing code to QA testing to
production rollout and operations.

Its first part, called **temper**, is an application you can use today for
the "writing code" part of the factory.

## Status

Temper is already fairly usable and stable, but still lacks the polish of
a v1.0.0 release, so expect rough edges, especially around documentation
and user experience. Help around those areas is welcome.

## Try it

Follow the instructions at [fabrig.ai/#start](https://fabrig.ai/#start). Or
[try the playground](https://fabrig.ai/temper/playground) in your browser.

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
  temper TUI     web client     your coding agent
      |              |                  |
      +--------------+------------------+
                     |
                     v
                +---------+         +-------+
                | engine  |<------->| forge |
                +---------+         +-------+
                     |                  ^
                     v                  |
                +---------+             |
                | workers |<------------+
                +---------+
                     |
                     v
                +---------+
                | agents  |
                +---------+
                     |
                     v
             +---------------+
             | LLM providers |
             +---------------+
```

You reach the **engine** through the temper TUI, the web client or your own
coding agent. The engine keeps every chat, task and setting, and does
everything it can as code: checks, merges, updates, retries. It sends work to
**workers**, where **agents** run in their own copies of your code and call
your LLM provider. The engine talks to your **forge** to open pull requests,
read your CI and land commits. See
[fabrig.ai/overview](https://fabrig.ai/overview/) for more.
