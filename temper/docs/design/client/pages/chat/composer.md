# A chat's composer

## 1. Its composer

- **Where the focus stands on a chat** (the request `ui-composer-focus` of
  2026-11-06):
  - *Started by sending:* a chat a person has just started opens with its
    composer focused, as soon as its composer shows (skein's `ui/web/patches.md`, 1):
    from a new chat, its draft, `Ask` and a suggested request alike.
    A start refused stays on its page and moves nothing.
  - *Opened any other way,* its composer asks for nothing. From a list or a
    link, a new entry, the chat opens on its heading, so that a person reading
    with a screen reader or the keyboard lands on what the page is, though the
    heading is drawn after the page (`../../web/addresses.md`, 1). An address, a reload,
    Back and Forward make no new entry, and take the focus to no heading
    (skein's `ui/web/patches.md`, 1).
  - *After a send,* by Enter or by "Send", whether or not it went out, the focus
    is in the composer, on a chat's, a goal's and an agent's task's (`../task.md`, 4) alike:
    "Send" disables as the words clear, and a disabled button holds no focus.
    "Pause", "Resume" and "Write it up from this chat" send too, and ask for nothing.
  - *While the rename's form is open* it keeps the focus (`../../view-navigation.md`, 1), and a composer
    that has asked for it takes it back as the form closes.
  - *On a phone* the same acts ask the same, as a phone's messaging app does:
    the keyboard stays up after a send, and a chat opened from a list raises
    none (`../../README.md`, section 5). The terminal draws no focus.
- **The work's account and model.** The model and effort sit at the composer,
  on every chat: a new chat's, Ask temper's page's, a chat's and an Ask
  temper chat's (the look request `model-picker`). A choice is the task's LLM choice,
  from the chat's next run (jig's `domain/tasks/README.md`, section 3 and `jig/docs/design/domain/tasks/changes.md`).
  - *The picker* is on the hint's row, at the composer's right edge: a
    disclosure named "Model" (skein's `ui/README.md`, its disclosure), which folds
    away, described by its closed line. A browser shows the line and a chevron;
    the terminal and the fake person read "Model: LINE" and find its content
    whole. On a phone the hint goes and the picker stays.
  - *Its closed line* says the model, effort and speed Create or the next run would
    take, then the account, who it is (*An account*, `../accounts-words.md`, 1), where
    that model's provider has more than one account in the offer: "GPT-6.2
    Sol · high · alice@example.com" (the user's request of 2026-12-06). The
    account is the choice's, else the task's kept account, else the default
    account (below). The model is the draft's LLM choice, or with none the supplied
    `resolved_default` of the chat's template (jig's `client/domain/contract/documents.md`,
    1), an Ask temper chat's its charter's template, 5, any other's template 1;
    "the default model" where neither names one. The launchpad's and the web's
    new chat alike preview template 1, since each starts a chat in its own copy
    (`../../tui/pages/copy.md`, 1), and that chat starts on exactly this
    default, which the engine takes for a start naming none
    (`../../../domain/copies/README.md`, 6). Which source wins: the person's
    choice; else the chat template's configured choice; else the first model,
    in the order of the chat template's charter, that an account usable now
    serves, at its default effort, that charter being the project's own of its
    name where the project's charters hold one (jig's
    `domain/engine/project-charters.md`, 4). The deployment's order of models
    counts only as that charter's rest, and a project's `[chat]` model gives way
    to this default (`../../../protocol/way-file.md`, 6.1). "Claude" goes before the shown
    name of a model of the `anthropic` provider and no other provider's name
    goes before one, so "Claude Opus 5.5 · high" and "GPT-6.2 Sol · high · ultrafast". Its
    effort is the one the choice names or, where it names none, that model's
    default in the offer. Its speed, likewise the one the choice names or that
    model's default speed in the offer, follows the effort only where it isn't
    standard (the user's request of 2026-12-02). What a task holds stays its own: a model the offer
    leaves out is still named, and its wait says why (`../accounts-words.md`, 1).
  - *The default account* (the user's request of 2026-12-06: every chat
    starts on an account named, never one to be decided): of the model
    the closed line names, where its provider has more than one account in
    the offer, the first of that model's `accounts`, in the offer's order,
    that the accounts document holds usable now, a source of it `usable`
    (`../accounts-words.md`, 1), else its first; with one account, that one. A
    choice naming no account takes it. Create always sends the model, its
    effort and that account, with the speed where the choice names one:
    Ask temper's `Create` and a new chat's `StartChat` alike
    (`../../../domain/copies/README.md`, 6), so the chat's LLM choice names its
    account from the start (jig's `domain/tasks/README.md`, section 3). A
    model with no accounts, the playground's, sends none; with no model
    shown, Create sends no choice.
  - *With no composer,* a closed chat, one with a result or ended, says it in its
    bar instead, in the bar's muted form where the number was: "T2 · GPT-6 Astra ·
    high", in the closed line's shown names, in the browser and the terminal
    alike. It uses the latest named completion kept by the thread
    (jig's `client/domain/client/conversations.md`), the effort only where
    that turn asked for one. With no model read it says what its
    next run would have taken: its LLM choice, or with none its template's
    `resolved_default`, as *Its closed line* has them. "T2 · Using the default
    model" is only where neither names one, where temper can't know. A run
    with no readable named turn can leave an earlier model or this preview;
    neither proves what that run used (`../../README.md`, section 5). Until the
    conversation is read to its end the bar says the number alone, and names no
    model it would take back. A closed agent's task says the same words without
    the number, which its heading holds, in its taskbar (`../task.md`, 2), with no line or
    picker at its composer. A goal's page draws no such line. A phone's bar shows
    no byline, so a closed chat's words are left out there as its number is.
  - *The menu* rises from it, by what pays, drawn from the project's offer in
    `me` (jig's `client/domain/contract/documents.md`, 1), working nothing out, so that
    no page shows what the offer leaves out. In order:
    - A heading per account of a model's `accounts`, in the offer's order: its
      provider, "Claude" for `anthropic`, and muted what pays, "your
      subscription" for an `anthropic` plan or program, "your ChatGPT plan" for
      an OpenAI plan, "your API key" for a key. An account the accounts document
      doesn't hold takes its provider's name alone. Two headings of one provider
      that would read alike say who each account is instead (*An account*, `../accounts-words.md`, 1). A model
      with no accounts, the playground's, goes under its provider's name.
    - Under each, a button per model `picker` shows, by its shown name, pressed
      where it is the choice, which draws a tick; "default", muted, on the model
      `resolved_default` names, under the default account, the choice
      wherever the person chose none. Pressing one takes it at
      its default effort, keeping the choice's speed where the model declares it,
      and `standard` where it declares any; any other speed goes, so that the
      model's default speed is taken (the user's request of 2026-12-02). Where its provider has two accounts, it also prefers
      the account it is under. Pressing the row marked "default" returns to the
      draft's own choice where that names the same model or none.
    - A provider with no model in the offer is one line and no model, the
      stock's included: its name and "Connect a plan or key ›", a link to
      `ConnectModel` with no way chosen; or, where the person holds an account of
      it that has stopped being usable, its name and that account's own fix as
      the accounts page words it ("Sign in again ›"), a link to `Accounts`. The
      playground's provider has a line only while the playground runs.
    - "Effort", a group of the chosen model's efforts as the provider says them,
      the chosen one pressed; none where the model declares none.
    - "Speed", a group shown only while the chosen model declares speeds (the
      user's request of 2026-12-02): "standard", then the model's speeds by name in
      the offer's order. The current one is pressed: the one the choice names, else
      the model's default speed in the offer, else standard. A faster speed costs
      more, so each says, muted, what it costs:
      - "standard": "the usual price";
      - a speed: "N× the price", N its output price over the model's own, whole or
        to one decimal rounded up ("2× the price", "6× the price", "2.5× the
        price"), or "a higher price" where the model's own is zero; then, for a
        model of the `anthropic` provider whose account (the choice's, else the
        model's first) pays as "your subscription", " · from usage credits beyond
        your plan", since fast mode there is paid from those
        (`../../../draft/archive/model-speeds.md`, 9).
    - "All models" and how many the menu may hold, where the picker shows fewer.
  - *A chat that has run* (the user, 2026-12-06: carrying a conversation to
    another provider or account, above all past a subscription's limit,
    may be against the providers' terms) changes model only within its
    provider and on its account. Once its conversation holds a run or its
    task document keeps an account (`kept_account`, jig's
    `domain/accounts-uses.md`, 1.3), the menu, *All models* and the
    terminal's `/model` hold only the models of its main model's provider
    under the one heading of the account it runs on, its kept account,
    else its choice's account, and no other provider's line; with neither
    account, that provider's models under each heading of it. A row's
    model keeps its place in the offer, and a press outside them changes
    nothing. Before its first run a chat's menu holds every model and
    account, as a new chat's does. This is the clients' rule alone: jig
    still takes another provider's or account's amendment
    (jig's `domain/tasks/changes.md`, 1), a removed account's chats still
    choose again, and a limited account's still wait.
  - *All models* takes the menu's place: "‹ Models", back to it; a field "Find a
    model", matching any part of a shown name or a name, in any case; every model
    of the offer, by account as above; and "Choose what the list shows, in Deployment",
    a link to `Models { project }` for the picker's project, Deployment's tab
    (`../../view-navigation.md`, 1), the rail naming no Settings (`../../../draft/surfaces.md`,
    section 2). A model whose `new_until`
    is later than now has `.temper-model-tag`, "new", beside its shown name.
  - *A started chat:* the menu opens with "A change applies from the next turn."
    One press of a model, an effort or a speed applies it, an amendment of
    the LLM choice alone or, where the task offers only that, a proposal,
    and the closed line names the new choice at once. While it is sent that line says "Changing…";
    refused, it says why, and the choice is the chat's own again.
    An accepted amendment changing only the LLM choice sends no message,
    wakes nothing and starts no run, a chat in its own copy's as any: one
    waiting on its person's words still waits, and its conversation draws
    the change as a line of its own (`conversation.md`, 1). A turn under way keeps its choice; the person's next words
    stop a live run behind the choice and start the next on the new choice,
    with those words retained and no try spent (jig's
    `domain/tasks/changes.md`, 1).
    A model change in a resumable window keeps the window where the new
    model takes it as it is, the conversation going on as it was; only one
    the new model's would not hold first asks the saved window's model
    for a summary, then the new model for the answer.
    A changed effort alone keeps the window. Across an endpoint, dialect,
    account or backend boundary, or without the saved program session, the
    conversation's text, calls and results carry over, with opaque replay
    dropped and the summary on the new model (smith's `domain/session-context.md`,
    1.2). A provider change, before a chat's first run, chooses an account
    again (jig's `domain/tasks/changes.md`, 1). A smaller window follows the same compaction rules. If the
    conversation still cannot fit, the chat is held with its transcript kept
    and nothing cut: "the run no longer fits the model's window of N tokens"
    (jig's `client/domain/contract/documents.md`, 5). The person can choose another
    model on the held chat.
  - *A chat whose choice can't be changed:* the same words with no chevron, not a
    button. No usable model: `../accounts-words.md`, 1's "No model yet" above the composer, and no
    picker.
  - *The terminal:* the same list as lines, its headings and models in order, then
    "Effort:" and its efforts beneath, then "Speed:" and its speeds.

  A task's wait for its account and a refused next run stay
  above the composer. An agent's task's page, which keeps its
  own composer (`../task.md`, 2), keeps the line (`../accounts-words.md`, 1) and the picker together in it. A refused next run says "Next run refused
  · WHY", WHY the refusal's cause in the words of jig's reference view
  (jig's `client/domain/client/helpers.md`, 6), each sentence ending with a
  full stop: for a host's hello, "An engine host was refused at HH:MM"
  or "A worker was refused at HH:MM" (`../../view.md`, 6's clock), then its cause, in
  the words jig's reference view gives a hello's refusal. A run no worker
  can ever take, a refused hello with its figures among them, says `../accounts-words.md`, 1's
  "No worker can take this: ..." instead. A refusal is not a reply: the chat
  starts nothing, and keeps its composer, so the person can choose
  another model. The scripted model is offered where `me` serves it,
  in the playground's project alone (`../../forge/family.md`, 7). Setting a goal names its planner's model and
  effort, the template's by default. A goal's page draws no model, effort
  or account line; that presentation is deferred in `../../README.md`, section 5. An open
  agent's task's page shows them in its composer's line, as a chat's (`../task.md`, 2);
  a task waiting
  for its account
  says so, with the account's acts (`../accounts-words.md`, 1; jig's `domain/authority-checks.md`,
  1.3).

## 2. Open questions

- **A chat whose charter doesn't offer its default** (1, *Its closed line*;
  the finding of 2026-12-06): a project's `[chat]` naming another agent or
  `settings` runs by a charter the chat template's preview doesn't read, and
  where that charter doesn't offer the default, the start drops it, says so
  in its answer, and the chat takes its charter's first usable model
  (`../../../domain/copies/README.md`, 6). Previewing it would take jig the
  project's `[chat]`, its charter and models by name, with its charter set.
  Default: so, the start's answer saying it.

- **Run-wait words after landing** (`../README.md`, `../accounts-words.md`, 1; the request
  `ui-wait-words`): temper/qa checks a charter grown past its admitted
  worker's bounds on the page and in the terminal, alongside ctl's
  `next run:` explanation. Default: the fleet, core and wire tables,
  and the view tables for every bound in both shells; no browser story,
  walk or render check within the plan.
- **A closed page's latest-run model** (`../README.md`, `../task.md`, 2; the request
  `ui-model-line`): a run with no committed turn, a tail page with no turn,
  or an undecodable or nameless newest turn can leave an earlier model or
  a next-run preview. Keeping the latest run's model independently of
  readable turns is jig's `client/domain/client/README.md`, section 15. Default:
  the last named completion, then the task's choice or its template's
  `resolved_default`; until caught up, no model line. A turn's missing
  effort stays unknown, never filled from today's offer.
- **A closed page's speed** (1, *With no composer*; the user's request of
  2026-12-02 asked for the closed line alone): its bar names the model and
  effort, and no speed, since the speed that served a run is not shown
  (`../../../draft/archive/model-speeds.md`, 10). Default: none.
- **The closed model line after landing** (`../README.md`, `../task.md`, 2; the request
  `ui-model-line`): checking the muted header and taskbar in a browser and
  a real Ask temper chat remains after landing. Default: the view tables
  cover both shells and the joined client story carries smith's bytes to
  the terminal's closed header; no browser, walk or render check is a
  condition for completing the plan. A phone retains its hidden byline.

- **A press that starts a chat, on a phone** (1, *Where the focus stands on a
  chat*; the request `ui-composer-focus` of 2026-11-06): the tree has no width, so
  a suggested request's press asks for the composer's focus there too,
  and a browser that lets a press's activation outlive the answer may raise
  a keyboard the person did not ask for. Telling them apart takes a kit mechanism,
  a focus request that raises no keyboard (skein's `ui/web/patches.md`, 1). Default: the
  same focus at every width.
- **A start refused, by its press** (1, *Where the focus stands on a chat*; the
  request `ui-composer-focus` of 2026-11-06): the send arrow disables while a start
  is out, and a disabled button holds no focus, so a start refused after a press
  leaves the focus where the browser put it, and the person clicks the composer to
  try again. That request does not ask for it. Default: a refused start moves
  nothing.
- **A composer that comes back** (1, *Where the focus stands on a chat*; the
  request `ui-composer-focus` of 2026-11-06): a composer's request rides its insert
  (skein's `ui/web/patches.md`, 1), so a chat that loses Message and regains it, after a
  send or "Change something", takes the focus again, from a person typing elsewhere
  on that page at that moment. Default: not guarded.

- **The composer's selected account and source** (`../accounts-words.md`, 1): jig's
  `PayerReadiness` could carry the account and source its selection
  chose (`jig-domain-core`'s `catalogue.rs` already calls `select`).
  The view could then read jig's choice for every payer without
  translating selection over the viewer's own account slice. Default:
  name an account only in that slice, with the readiness cross-check
  and expiry fallback in `../accounts-words.md`, 1; other work names the model alone, with
  the playground provider's exception.
- **A wait said twice** (`../README.md`, `../accounts-words.md`, 1): on a chat's page the bar and the wait's own
  line both say "Waiting for an account", and with no usable account "No model yet
  · Connect a model" stands beside the wait's "Connect a model". Default: so, until
  a walk reads them.
