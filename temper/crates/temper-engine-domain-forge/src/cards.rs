//! The forge's durable judgement of each card (temper/docs/design/domain/copies/following.md, 5).
use crate::{ChatCard, Domain};
use jig_domain_core_vocabulary::tasks;
use skein_lib::{List, Map};

#[derive(Debug, Hash)]
pub(crate) struct Cards {
    rows: Map<(u64, u64), ChatCard>,
    by_asker: Map<(u64, u64, u64), ()>,
}

impl Cards {
    pub(crate) fn new() -> Self {
        // Jig admits the questions that bound the standing rows, including ended cards.
        Self { rows: Map::uncapped(), by_asker: Map::uncapped() }
    }
}

impl Domain {
    pub fn keep_chat_card(&mut self, row: ChatCard) {
        self.cards.rows.insert((row.chat, row.card), row).expect("bounded by open questions");
        self.cards.by_asker.insert((row.asker, row.chat, row.card), ()).expect("one index entry per card");
    }

    pub fn forget_chat_card(&mut self, row: ChatCard) {
        self.cards.rows.remove(&(row.chat, row.card));
        self.cards.by_asker.remove(&(row.asker, row.chat, row.card));
    }

    #[must_use]
    pub fn chat_card(&self, chat: u64, card: u64) -> Option<&ChatCard> {
        self.cards.rows.get(&(chat, card))
    }

    #[must_use]
    pub fn judged_question(&self, chat: u64, question: u64) -> bool {
        for (_, row) in self.cards.rows.range((chat, 0)..=(chat, u64::MAX)) {
            if row.question == question {
                return true;
            }
        }
        false
    }

    #[must_use]
    pub fn chat_cards(&self, chat: u64) -> List<ChatCard> {
        let mut cards = List::uncapped();
        for (_, row) in self.cards.rows.range((chat, 0)..=(chat, u64::MAX)) {
            cards.push(*row).expect("bounded by the chat's open questions");
        }
        cards
    }

    /// Whether this person task serves one of the asker's questions.
    #[must_use]
    pub fn is_card_for(&self, asker: u64, task: u64) -> bool {
        for ((_, _, card), ()) in self.cards.by_asker.range((asker, 0, 0)..=(asker, u64::MAX, u64::MAX)) {
            if *card == task {
                return true;
            }
        }
        false
    }

    /// The asker's emitted task rows own its open question credits.
    #[must_use]
    pub fn settled_cards(&self, asker: u64, open: &[tasks::QuestionCredit]) -> List<ChatCard> {
        let mut cards = List::uncapped();
        for ((_, chat, card), ()) in self.cards.by_asker.range((asker, 0, 0)..=(asker, u64::MAX, u64::MAX)) {
            let row = self.chat_card(*chat, *card).expect("indexed card");
            if !still_open(row.question, open) {
                cards.push(*row).expect("subset of the asker's cards");
            }
        }
        cards
    }
}

fn still_open(question: u64, credits: &[tasks::QuestionCredit]) -> bool {
    for credit in credits {
        if credit.number != question {
            continue;
        }
        // A moved asker keeps the number, but now asks its person instead.
        if let tasks::Party::Person(_) = credit.asked
            && credit.offer.is_none()
        {
            return false;
        }
        return true;
    }
    false
}
