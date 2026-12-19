# The UI kit

## Purpose

skein-ui shows an application's state as a semantic tree, carries a person's acts on it back to the tree's owners, and sends each shell the diff between the last tree and the next. Its shells are the text shell, the full-screen shell and the browser parts ([web](web/README.md)). It serves temper's and jig's clients.

## Ideas

- **State in, tree out, no framework:** a view is step code, a function from its owner's state to nodes through a builder, one node a call, no macros. A kit that builds part of a tree is an owner like the application.
- **A semantic tree:** each node says what it is (a landmark, a list, a button, a field, a log, a menu), as an accessibility tree does, never how it looks or where it goes. Roles, states, properties and acts are closed sets, so an addition breaks the build at every place that must map it.
- **The vocabulary grows by one rule:** a feature in the accessibility APIs of two platforms (the web, iOS, Android, the desktops) is vocabulary, and one that maps one to one joins by a single skein change. Completed and a list's order are in by exception, since they must reach every person in words; anything else is a style token, a component or an effect.
- **Owners, numbered:** keys, style tokens, region names, bindings, slots, drawing kinds, pictures and phrases name their owner, an opaque `u32`, so several owners' views build one tree; the application's root routes each by number, exhaustively. skein-ui owns one number, `flow::OWNER`, for flows and code languages.
- **Slots:** a node left for another owner's nodes, spliced in a later pass, two deep at most; an empty one shows as loading.
- **Bindings are tokens:** a node a person acts on carries its owner's token, never a closure. A shell reports an act with the node's id; the view resolves it in its last tree into a `BoundAct` for the owner to decode. The acts are `Press`, `Input`, `Submit`, `Toggle`, `Drawing` and `Near` (a log's edge, or a continuing list's foot, near the view). A shortcut is a `Press` by key; a link's address is its binding, resolved without acting.
- **The view and its diff:** `View` keeps the last tree, a spare and splicing's room; it builds only when the application's count of what is shown moved. Children match by key, else by position among their role; a matched node keeps its id, so the platform keeps focus, caret, selection and scroll.
- **Hints, not facts:** style tokens and region names are hints each shell interprets or ignores; regions are placed by name, never by order. The look (names, pictures, drawing code, components) is given to a shell at start.
- **Words:** facts in, words out. A view says typed facts through its owner's phrases with typed holes; a phrasebook, loaded and checked at start, holds each language's words. Names are copied in, never translated; skein-ui holds no phrase.
- **Components render; effects ask:** a component is a shell's native rendering of a node that stays in the tree for everyone else; an effect is a request to the platform outside the tree, answered by exactly one report through the loop.
- **One outline:** `outline::check` holds every tree to one page root, landmarks or dialogs under it, one main, each shortcut once, Escape only in a dialog or a form.
- **Limits:** `Limits` bounds a tree, a diff and a scene; an owner derives the numbers, skein-ui holds none, and `valid` checks them. Callers write `..Limits::EMPTY`; `Tree::used` gives what a tree holds.
- **Markdown:** a bounded reader of a fixed subset into nodes; `read_growing` reads a reply as it arrives, closed blocks as `read` reads them. Anything outside the subset shows as its characters. A fenced block's language becomes a style token, and a cheap lexer classes its lines for the full-screen shell's paints.
- **Drawings and scenes:** a drawing is an owner's kind and bytes plus a fallback in words; its owner's drawing code turns kind, data and box size into a scene of marks, drawn by each shell that draws. A `mermaid` fence in a one-path subset of Mermaid's flowchart is a flow, skein-ui's own drawing, laid out left to right or top to bottom by fixed rules.
- **Shells:** the only impure code; one platform callback is one step. The text shell prints the whole tree as lines and numbers what a person acts on; the full-screen shell lays the tree out as frames of cells in the application's `Theme` and reads keys. Other platforms' shells are the application's.
- **The fake person** finds nodes by role, name and text alone: one it cannot find is the tree's defect.

## Invariants

- skein-ui, the renderers, the command and key readers and drawing code are step code, bounded from the limits; skein-ui builds for wasm32 and forbids `unsafe`.
- Building past a limit, an attribute off its roles, or a binding on a role no person acts on is the owner's bug: the builder asserts before it allocates.
- Ids are never reused; id zero is the shell's container. A field's value is written only when its owner's write count moved. A diff emits at most four patches a node.
- The view refuses an act on a disabled node or one its role does not take, and drops a stale act; neither is an error.
- Nothing a person must know is said by style alone. Text is never read as markup; terminal shells print no control byte, and never a secret's value.
- The same drawing inputs give the same scene; a flow past the subset or its bound stays fenced code; a closed Markdown block reads the same whatever follows.
- The full-screen terminal is left as it was found on every way out, a panic's included.

## Edges

- **Reads** `skein-lib` (tokens, decimal, the calendar); the terminals ride `skein-io`, skein-shell's startup keeps the terminal's modes, skein-fail-stop's hook leaves the screen at a panic.
- **Read by** temper's and jig's client views and shells, and the browser parts ([web](web/README.md)), which map the same tree to HTML and ARIA.

## Decisions

- **Tokens, not closures:** step code holds no closures, and a token survives the diff and the wire.
- **No layout in the tree:** a phone and a terminal lay one tree out differently.
- **Accessibility semantics, not HTML's elements,** as the vocabulary's source, so the set converges.
- **Diffed, never replaced** while a node can be updated, to keep the platform's state across a patch.
- **Mermaid's syntax for flows:** models already write it and a forge renders it; the layout measures no text (a fixed width per character).
- **A progress's or meter's words are runs of its own:** platform progress bars present no children. The builder still takes a text child on a progress without a fraction, so no fixture moves.
- **The full-screen shell keeps Left and Right for the caret** and Escape treats every form alike; the pager shortcuts and folding-form fallback are the web's. Its primary modifier is Control everywhere, since a terminal gives no Command key.
- **The theme is given whole, no defaults;** a colour of none is the terminal's own.
- **The text shell prints the whole page, never a diff.**

## In the code

- `skein-ui`: `Builder`, `View`, `Act`, `BoundAct`, `Patch`, `Limits`, `Tree`; modules `markdown`, `flow`, `highlight`, `scene`, `phrases`, `outline`, `look`, `date`.
- `skein-ui-text`: `render`, `command`, `Terminal`. `skein-ui-screen`: `Theme`, `Frame`, `Focus`, `render`. `skein-ui-screen-terminal`: `Decoder`, `command`, `draw`, `Terminal`. `skein-ui-css`: the browser stylesheet.
- `testing/skein-fake-person` (`Person`, `Find`); `testing/skein-ui-fixtures`, the shared Markdown and flow cases; a flow's fallbacks and the case that stays code are in skein-ui's flow tests, its narrower SVGs in skein-ui-web's goldens.
- Worlds `tests/ui`, `tests/ui-text`, `tests/ui-screen`; the notes example under `examples/ui/`.

## Contracts

None: the code and its tests are the contract. The Markdown and flow forms models write are held by skein-ui's tests and `skein-ui-fixtures`; [programming-model.md](../../foundation/programming-model.md) holds the subset the step code keeps.

## Open questions

- Asked and not built, and the questions that awaited the user: [`unbuilt.md`](unbuilt.md).
