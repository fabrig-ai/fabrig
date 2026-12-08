//! Real to-hand turns for the reader walk (temper/docs/design/client/web/handed-preview.md, 3).
use crate::{Tier, configuration, scripted};
use serde_json::{Value, json};
use std::net::SocketAddr;

pub const FIRST: &str = "Draw the first preview card";
pub const SECOND: &str = "Draw the revised preview card";
pub const OVERFLOW: [&str; 2] = ["Hand four small notes", "Hand three more notes"];
pub const NAME: &str = "card.HTML";
pub const SENTINEL: &str = "/static-card-sentinel";
pub const BODY: u32 = 0x0018_2028;
pub const INLINE: u32 = 0x00ad_65d0;
pub const RASTER: u32 = 0x0020_9060;
pub const BANDS: [u32; 2] = [0x0077_4433, 0x0033_77aa];
pub const LABELS: [&str; 2] = ["Amber card", "Blue card"];
pub const WIDE_BANDS: [u32; 2] = [160, 192];
pub const NARROW_BANDS: [u32; 2] = [80, 96];

// One opaque RGBA pixel. The CSS scales it into a tile; its pixels are different
// from the background, the heading and the swatch made with inline style.
const PNG: &str =
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAAEElEQVR4AQEFAPr/ACCQYP8D9AIQTmO9/QAAAABJRU5ErkJggg==";

/// The stock demo with a scripted model; no changes to the store or retention limits.
/// Returns the service address and the distinct loopback origin for the inert controls.
#[must_use]
pub fn tier() -> (Tier, SocketAddr, SocketAddr) {
    let tier = Tier::demo("handed-preview-snapshots");
    let file = configuration::read_init(tier.scratch.path()).file;
    let service = file.listen.expect("demo listener");
    let webhook = file.webhooks.expect("demo webhook listener");
    let [watch] = temper_fixtures::ports::addresses::<1>(&[service, webhook]);
    scripted::write(tier.scratch.path(), &scripts(watch));
    (tier, service, watch)
}

fn card(version: usize, watch: SocketAddr) -> String {
    let (label, band, wide, narrow) = (LABELS[version], BANDS[version], WIDE_BANDS[version], NARROW_BANDS[version]);
    let local = format!("http://{watch}{SENTINEL}");
    // The script's only effect would be to change a swatch on this card.
    // All other controls name a harmless endpoint in the story, not a temper route.
    format!(
        r#"<!doctype html><html><head><style>
body {{ margin: 0; background-color: #{BODY:06x}; color: white; }}
.band {{ width: {wide}px; height: 40px; background-color: #{band:06x}; }}
.tile {{ display: block; width: 40px; height: 40px; }}
@media (max-width: 480px) {{ .band {{ width: {narrow}px; }} }}
</style></head><body><div class="band">{label}</div>
<div id="swatch" style="background-color: #{INLINE:06x}; width: 160px; height: 40px"></div>
<img class="tile" alt="Green tile" src="data:image/png;base64,{PNG}">
<script>document.getElementById('swatch').style.backgroundColor = 'orange';</script>
<p><a href="{local}">Sample destination</a></p>
<form action="{local}"><button>Sample submit</button></form>
<img src="{local}" alt="Sample remote tile">
</body></html>"#
    )
}

fn scripts(watch: SocketAddr) -> Value {
    // The copy's opening brief selects the script on every turn. Fresh person
    // messages select the version; a real write's tool answer ends that run.
    json!({
        "asked":[], "otherwise":["scripted model"],
        "cued":[{
            "cue": format!("## Task\n\n{FIRST}\n"),
            "turns":[
                write_turn([write(NAME, &card(0, watch))]),
                write_turn([write(NAME, &card(1, watch))]),
                write_turn(notes(1..=4)),
                write_turn(notes(5..=7)),
                "Done handing the files."
            ],
            "inputs":[
                {"cue":"file created", "turn":4},
                {"cue":SECOND, "turn":1},
                {"cue":OVERFLOW[0], "turn":2},
                {"cue":OVERFLOW[1], "turn":3},
                {"cue":"", "turn":0}
            ]
        }]
    })
}

fn write_turn(calls: impl IntoIterator<Item = Value>) -> Value {
    let lines: Vec<_> = calls.into_iter().collect();
    json!({"lines": lines, "finish":"tool_calls", "tokens":32})
}

fn notes(numbers: std::ops::RangeInclusive<u8>) -> impl Iterator<Item = Value> {
    // Two plus seven notes cross the stock eight-file bound by exactly one.
    numbers.map(|n| write(&format!("card-note-{n}.txt"), "A small note.\n"))
}

fn write(name: &str, content: &str) -> Value {
    json!({"call":"write", "arguments":{"path":format!("to-hand/{name}"), "content":content}})
}
