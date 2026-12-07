//! Bounded model panels (client/ctl/areas.md area 5).
//! Text and JSON retain the same model selection, omissions and digest.
use super::Text;
use skein_json::{Document, document::Kind};
use skein_lib::List;

pub(super) fn text(bytes: &[u8], now: skein_lib::Wall, parts: &dyn super::super::Parts, out: &mut Text) {
    let length = u32::try_from(bytes.len()).expect("bounded model projection");
    let tokens = skein_json::tokenizer::Limits { depth: 32, string: length, number: 20, chunk: length, length };
    let retained = skein_json::document::Limits { tokens: length, text: length };
    let panel = Panel { document: skein_json::parse(bytes, &tokens, &retained).expect("encoded model projection") };
    for project in &panel.rows(0, b"models") {
        out.put(b"models for project ");
        panel.print(*project, b"project", out);
        out.put(b"\n");
        for provider in &panel.rows(*project, b"providers") {
            out.put(b"provider ");
            panel.print(*provider, b"provider", out);
            out.put(b" \xc2\xb7 ");
            panel.print(*provider, b"provider_name", out);
            out.put(b"\n");
            let models = panel.rows(*provider, b"models");
            if models.is_empty() {
                out.put(b"  models: none\n");
            }
            for model in &models {
                panel.model(*model, now, out);
            }
        }
    }
    super::account_text::text(bytes, None, parts, out);
}

struct Panel {
    document: Document,
}
impl Panel {
    fn rows(&self, object: u32, name: &[u8]) -> List<u32> {
        let array = self.document.member(object, name).expect("projected array");
        let end = self.document.value_end(array).expect("complete array").checked_sub(1).expect("array close");
        let first = array.checked_add(1).expect("first element");
        let mut at = first;
        let mut rows = List::with_capacity(end.checked_sub(first).expect("array span"));
        for cursor in first..end {
            if cursor == at {
                rows.push(cursor).expect("array span bounds rows");
                at = self.document.value_end(cursor).expect("projected element");
            }
        }
        rows
    }
    fn word(&self, at: u32, out: &mut Text) {
        let at = if self.document.token(at).expect("projected value").kind == Kind::ObjectStart {
            self.document.member(at, b"bytes").expect("projected document text")
        } else {
            at
        };
        let token = self.document.token(at).expect("projected scalar");
        if token.kind == Kind::Null {
            out.put(b"unknown");
        } else if token.kind == Kind::True {
            out.put(b"true");
        } else if token.kind == Kind::False {
            out.put(b"false");
        } else {
            out.words(self.document.text(token).expect("projected text or number"));
        }
    }
    fn print(&self, object: u32, name: &[u8], out: &mut Text) {
        self.word(self.document.member(object, name).expect("projected field"), out);
    }
    fn model(&self, model: u32, now: skein_lib::Wall, out: &mut Text) {
        out.put(b"  model ");
        self.print(model, b"name", out);
        let until = self.document.member(model, b"new_until").expect("projected new deadline");
        let token = self.document.token(until).expect("new deadline");
        if token.kind != Kind::Null {
            let bytes = self.document.text(token).expect("deadline number");
            if let Some(until) = skein_lib::bytes::decimal(bytes)
                && until > now.as_nanos()
            {
                out.put(b" \xc2\xb7 new");
            }
        }
        out.put(b"\n    shown: ");
        let shown = self.document.member(model, b"shown").expect("projected shown name");
        if self.document.token(shown).expect("shown name").kind == Kind::Null {
            self.print(model, b"name", out);
        } else {
            self.word(shown, out);
        }
        out.put(b"\n    description: ");
        self.print(model, b"description", out);
        out.put(b"\n    window: ");
        self.print(model, b"window", out);
        out.put(b" tokens \xc2\xb7 output: ");
        self.print(model, b"output", out);
        out.put(b" tokens\n    efforts:");
        let efforts = self.rows(model, b"efforts");
        if efforts.is_empty() {
            out.put(b" none listed");
        }
        for effort in &efforts {
            out.put(b" ");
            self.word(*effort, out);
        }
        out.put(b"\n    default effort: ");
        let effort = self.document.member(model, b"effort").expect("projected default effort");
        if self.document.token(effort).expect("default effort").kind == Kind::Null {
            out.put(b"none");
        } else {
            self.word(effort, out);
        }
        self.speeds(model, out);
        out.put(b"\n    accounts:");
        let accounts = self.rows(model, b"accounts");
        if accounts.is_empty() {
            out.put(b" none");
        }
        for account in &accounts {
            out.put(b" ");
            self.word(*account, out);
        }
        out.put(b"\n    picker: ");
        self.print(model, b"picker", out);
        out.put(b"\n");
        self.prices(self.document.member(model, b"prices").expect("projected prices"), out);
    }
    fn speeds(&self, model: u32, out: &mut Text) {
        let speeds = self.rows(model, b"speeds");
        if speeds.is_empty() {
            return;
        }
        out.put(b"\n    speeds:");
        for speed in &speeds {
            out.put(b" ");
            self.word(*speed, out);
        }
        out.put(b"\n    default speed: ");
        let speed = self.document.member(model, b"speed").expect("projected default speed");
        if self.document.token(speed).expect("default speed").kind == Kind::Null {
            out.put(b"standard");
        } else {
            self.word(speed, out);
        }
    }
    fn prices(&self, prices: u32, out: &mut Text) {
        out.put(b"    prices (per ");
        self.print(prices, b"unit", out);
        out.put(b" tokens), deployment spend units:\n");
        for (key, label) in [
            (b"input".as_slice(), b"input".as_slice()),
            (b"cached", b"cached input"),
            (b"cache_write", b"cache write"),
            (b"output", b"output"),
        ] {
            out.put(b"      ");
            out.put(label);
            out.put(b": ");
            self.print(prices, key, out);
            out.put(b"\n");
        }
    }
}
