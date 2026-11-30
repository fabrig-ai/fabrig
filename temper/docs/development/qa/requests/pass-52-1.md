# QA pass 52, request 1: 2 findings at 7a36098dccad

Fix each finding, each fix with a test in the lowest world that reproduces it, starting from the finding's lines. Deliver what the cases expected and nothing past it.

## 15. An upgraded project's chat start without --template is refused 'Authority missing': its role never gains charter 17 chat

Severity: high

Surface: ctl

Page: chat

Area: ctl chat start / stock upgrade

Landings:
- goal 24002: A chat in its own copy, with ways as its exits

Setup: temper/crates/temper-qa-tool/setups/ctl-hello/

Reproduction:

```text
ctl chat start --project Hello "Show me how the repository is laid out" --as-allowed --key qa-chat-1
```

Expected: done: task N, chat, then chat: SOURCE and the notice that the chat saves its copy at each turn's end (copies/README.md, 6); on an upgraded store, a project starts one once the build is on the engine, with no step by hand (copies/README.md, 7)

Seen: 'waiting: Hello's .temper/ has not been read yet', then 'temper ctl: temper ctl: chat: Authority missing', exit 1; again after way list read Hello's stock ways, under the same key and under a new one. ctl-hello's store was made at an earlier build (2337f7645a) and upgraded on restore. ctl me shows Hello's creating authority with charters 1 2 4 5 9 11 12 13 14 15 16 and jobs 1 3 4, no charter 17 and no jobs 5, 6; project Probe, made in the same session at this build, has charter 17 and jobs 5, 6. So every project made before this build, such as dev.fabrig.ai's, cannot start the copy chat. The error is also printed with a doubled 'temper ctl: temper ctl:' prefix.

Evidence (kept beside the QA ledger):
- evidence/15/ctl-me-hello-and-probe.txt
- evidence/15/chat-start-hello.txt

Earlier goals: none

## 16. A chat with its own copy never answers: each run's checkout fails at git clean, answered with git's usage

Severity: high

Surface: ctl

Page: chat

Area: copy chat / worker checkout

Landings:
- goal 24002: A chat in its own copy, with ways as its exits

Setup: fresh

Reproduction:

```text
ctl project make Hello --key qa-hello-project
ctl forge connect forgejo-admin {forgejo.admin} --first work/hello --project Hello --api {forgejo.api} --git {forgejo.git} --git-program {git} --key qa-hello
ctl forge list --until made:1
ctl account add-key 1 {model.key} --key qa-model
ctl account list --until usable
ctl chat start --project Hello "Show me how the repository is laid out" --as-allowed --key qa-chat-1
ctl task show 1 --until replied
ctl chat show 1
```

Expected: the chat replies to its first words and chat show reads them and the fake model's reply

Seen: chat start printed 'done: task 1, chat', 'chat: stock at temper-engine 0.0.0', 'Your chat saves its copy at each turn's end.' Then task show 1 --until replied: 'not met: timeout' (exit 3); task 1 'chat · Retrying', waiting on 'account 1 source unknown: later', retry owner_failed class infrastructure count 6. chat show 1 lists only 'run N began' and 'run N ended' for runs 1 to 6, no words of the person or agent. The box's serve log: 'task 1 run 1 attempt 1 failed Unprepared(Transient): host local: check out: Broken (workspace 0, repository 0 hello, command clean, ...): usage: git [--version] [--help] [-C <path>] [-c <name>=<value>] <command> [<args>]' for every attempt. The template chat started beside it (task 2, --template chat, same model and account) replied ('Waiting for news', met). The task's shown reason keeps only the tail ('s of 60000 ms, prepare ...'), losing the stage and command.

Evidence (kept beside the QA ledger):
- evidence/16/chat-show-1.txt
- evidence/16/task-show-1.txt
- evidence/16/serve-log-task1-checkout.txt

Earlier goals: none

## Recipes

- temper/crates/temper-qa-tool/setups/ctl-copy-chat/: its files are beside this request, in pass-52-1/setups/ctl-copy-chat/, to move there
