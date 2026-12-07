use core::fmt::Write as _;
use skein_lib::Rng;
use temper_protocol_temper_dir::read_role_file;
use temper_protocol_ways::{Grant, GrantValue, GrantedValue, read_grant, read_hears, write_hears};

const VALUES: &[(&str, GrantValue, bool)] = &[
    ("ci", GrantValue::Ci, true), ("up_to_date", GrantValue::UpToDate, true), ("approvals", GrantValue::Approvals, true),
    ("llm", GrantValue::Llm, false), ("producer", GrantValue::Producer, false), ("priority", GrantValue::Priority, false),
    ("deadline", GrantValue::Deadline, false),
];

#[test]
fn bounded_role_words_read_back_to_their_grant_and_topics() {
    for seed in 0..128 {
        let mut rng = Rng::new(seed);
        let ways: Vec<_> = (0..rng.below(17)).map(|n| format!("way-{}-{n}", rng.below(1000))).collect();
        let mut may_set = Vec::new();
        let mut may_tighten = Vec::new();
        if !ways.is_empty() {
            let start = usize::try_from(rng.below(7)).unwrap();
            for &(word, value, can_tighten) in VALUES.iter().cycle().skip(start).take(7) {
                match rng.below(3) {
                    0 => (),
                    1 if can_tighten => may_tighten.push((word, GrantedValue { value, tighten: true })),
                    _ => may_set.push((word, GrantedValue { value, tighten: false })),
                }
            }
        }
        let topics: Vec<_> = (0..rng.below(5)).map(|n| match rng.below(4) {
            0 => format!("landings acme/repo-{n} main src/ include/"),
            1 => format!("ci acme/repo-{n} {:040x}", rng.next_u64()),
            2 => format!("pull acme/repo-{n} {}", rng.next_u64()),
            _ => format!("participation acme/repo-{n} {}", rng.next_u64()),
        }).collect();
        let whole = rng.below(1000);
        let fraction = 1 + rng.below(99);
        let hours = 1 + rng.below(8_784);
        let tail = "\\n".repeat(usize::try_from(rng.below(4)).unwrap());
        let source = [
            format!("brief = \"Triage {seed} including résumé.{tail}\"\ncharter = 'triager'\nbudget = '{whole}.{fraction:02}'\ncadence = '2024-02-29T12:15Z/{hours}h'\n"),
            field("ways", ways.iter().map(String::as_str).collect()),
            field("may_set", may_set.iter().map(|(name, _)| *name).collect()),
            field("may_tighten", may_tighten.iter().map(|(name, _)| *name).collect()),
            field("hears", topics.iter().map(String::as_str).collect()),
        ].concat();
        let role = read_role_file(b"triager", source.as_bytes()).unwrap_or_else(|faults| panic!("seed {seed}: {faults:?}"));
        assert_eq!(role.budget, whole * 100 + fraction, "seed {seed}");
        assert_eq!(role.cadence.unwrap().period, skein_lib::Duration::from_secs(hours * 3_600), "seed {seed}");
        let expected = if ways.is_empty() { None } else {
            Some(Grant {
                ways: ways.iter().map(|way| way.as_bytes().into()).collect::<Box<[_]>>(),
                values: may_set.iter().chain(&may_tighten).map(|(_, value)| *value).collect::<Box<[_]>>(),
            })
        };
        assert_eq!(role.grant, expected, "seed {seed}");
        assert_eq!(read_grant(&role.spec).unwrap(), expected, "seed {seed}");
        let hears = read_hears(&role.spec);
        assert!(hears.fault.is_none(), "seed {seed}: {hears:?}");
        let mut expected = String::new();
        for topic in &topics {
            writeln!(expected, "Hears: {topic}").unwrap();
        }
        assert_eq!(write_hears(&role.hears).as_ref(), expected.as_bytes(), "seed {seed}");
        assert_eq!(write_hears(&hears.topics).as_ref(), expected.as_bytes(), "seed {seed}");
    }
}

fn field(key: &str, values: Vec<&str>) -> String {
    if values.is_empty() {
        String::new()
    } else {
        format!("{key} = ['{}']\n", values.join("', '"))
    }
}
