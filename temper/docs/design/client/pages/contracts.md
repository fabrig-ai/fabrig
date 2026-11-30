# Home at a glance: the contracts between its changes

Provisional, 2026-11-30. The shapes the changes building
`../../draft/home-at-a-glance.md` (its execution row H2) share and no
other area reads, binding while the goal runs; the lasting design is
`home.md`, `home-decisions.md`, `home-findings.md`,
`home-across-projects.md`, `work.md` and `../forge/parts.md`, which cite
none of this. The goal's last change deletes this document and its status.

## 1. What needs attention, joined

In `temper-client-domain-pages`, module `pages::attention`
(`src/pages/attention.rs`), re-exported as
`temper_client_domain::pages::attention` as the other pages modules are:

```
pub enum Attention {
    /// A part's fact (`../forge/parts.md`, 4), the wire's own value.
    Part(temper_client_protocol_wire::Attention),
    /// The reader's waits on you (`../forge/parts.md`, 5).
    Waits(Waits),
}
pub struct Waits {
    /// The reader's open needs naming the piece of work, each once; at least 1.
    pub needs: u32,
    /// Every need counted is a question.
    pub questions: bool,
    /// The oldest need's `at`.
    pub since: Wall,
}
```

`Wall` is the type `work::place` takes. `Attention` derives what
`work::Card` derives. Its order, for sorting, is `../forge/parts.md`, 4's
facts with `Waits` between `Repairing` and `Reds`; a function of the
module gives it, the implementer's to name.

## 2. Work's cards carry it

`temper_client_domain::pages::work::Card` gains

```
pub attention: Option<attention::Attention>,
```

set by `work::place` for every In flight card (`work.md`, 1, *What goes
where*) and none for a Drafts card; `place` orders In flight by it.

## 3. Home's Where things stand

In `temper-client-domain-pages`'s `pages::home`:

```
pub fn stand(facts: &work::Facts, placed: &work::Work, previous: Option<Wall>) -> Stand;

pub struct Stand {
    /// In flight's cards in `placed`'s order, at most 16.
    pub lines: List<Line>,
    /// In flight's cards past the 16.
    pub more: u32,
    /// What ended after `previous`, newest end first, at most 3.
    pub ended: List<Ended>,
}
pub struct Line {
    pub item: work::Item,
    pub attention: Option<attention::Attention>,
    /// "+N": its pieces that reached main after `previous` (`home.md`, 1, *Where things stand*).
    pub landed: u32,
}
pub struct Ended {
    /// `Milestone`, `Goal` or `Change`, never `Chat`.
    pub item: work::Item,
    pub at: Wall,
}
```

`previous` is the entry's kept sitting's (`home.md`, 1, *Home on any
project*); with none, every `landed` is 0 and `ended` is empty. `List` is
the one `work::Work` uses.

## 4. Its words

`temper_client_view_parts::shared::attention::reason` takes the joined
value:

```
pub fn reason(attention: &pages::attention::Attention, words: &Words, times: &mut Times) -> Option<Box<[u8]>>
```

## 5. Home's section head

The Home view's change for the intro, Needs you and Decided for you
draws every region's head after the intro as one element,
`temper-home-head`, its heading and its link at its right
(`home.md`, 1, *Needs you*), by one function of
`temper-client-view-work`'s `pages/home.rs`; the change drawing Where
things stand draws its head through that function. Its other classes
are its own: `temper-home-lines`, `temper-home-line` and
`temper-home-decided` that change's; `temper-home-stand`,
`temper-home-ended`, `temper-work-attention` and
`temper-work-attention-line` the Where things stand change's.

## 6. The chats' change part

The chats' query names `CHANGE_PART` after `CHAT_PART`; the wire's
`ChangePart` is unchanged, the engine's change of meaning being
`../forge/parts.md`, 4's.
