use super::*;
use temper_protocol_temper_dir::{WayLlm, WayModel, read_way};

const EXECUTOR: &str = "headline = 'Fast'\nstart = 'build'\n[tasks.build.executor]\nagent = 'implementer'\n";

fn empty() -> WayLlm {
    WayLlm { model: None, effort: None, speed: None, sub_agents: None, later: None }
}

#[test]
fn executors_read_each_model_key_or_keep_it_absent() {
    let main = WayLlm {
        model: Some(b"gpt-6.2-sol".as_slice().into()),
        effort: Some(b"high".as_slice().into()),
        speed: Some(b"ultrafast".as_slice().into()),
        ..empty()
    };
    let keys = "model = 'gpt-6.2-sol'\neffort = 'high'\nspeed = 'ultrafast'\n";
    let inline = BASE.replace(
        "agent = 'implementer'",
        "agent = 'implementer', model = 'gpt-6.2-sol', effort = 'high', speed = 'ultrafast'",
    );
    let way = read_way(b"fast", inline.as_bytes()).unwrap();
    let Executor::Agent { llm, .. } = &way.tasks[0].executor else { panic!("agent recipe") };
    assert_eq!(llm.as_ref(), Some(&main));
    let subs = [
        WayModel {
            model: "provider/α".as_bytes().into(),
            effort: Some(b"brief".as_slice().into()),
            speed: Some(b"standard".as_slice().into()),
        },
        WayModel { model: b"tiny v2".as_slice().into(), effort: None, speed: None },
    ];
    let sub_keys =
        "sub_agents = [{ model = 'provider/α', effort = 'brief', speed = 'standard' }, { model = 'tiny v2' }]\n";
    for (fields, expected) in [
        (String::new(), None),
        (keys.to_owned(), Some(main.clone())),
        ("effort = 'high'\n".to_owned(), Some(WayLlm { effort: Some(b"high".as_slice().into()), ..empty() })),
        ("sub_agents = []\n".to_owned(), Some(WayLlm { sub_agents: Some(Box::new([])), ..empty() })),
        (sub_keys.to_owned(), Some(WayLlm { sub_agents: Some(subs.as_slice().into()), ..empty() })),
        (
            format!("[tasks.build.executor.later]\n{keys}{sub_keys}"),
            Some(WayLlm {
                later: Some(Box::new(WayLlm { sub_agents: Some(subs.as_slice().into()), ..main.clone() })),
                ..empty()
            }),
        ),
        ("later = {}\n".to_owned(), Some(WayLlm { later: Some(Box::new(empty())), ..empty() })),
        (
            "later = { sub_agents = [] }\n".to_owned(),
            Some(WayLlm { later: Some(Box::new(WayLlm { sub_agents: Some(Box::new([])), ..empty() })), ..empty() }),
        ),
    ] {
        let way = read_way(b"fast", format!("{EXECUTOR}{fields}").as_bytes()).unwrap();
        assert_eq!(
            way.tasks[0].executor,
            Executor::Agent {
                charter: AgentCharter::Named(b"implementer".as_slice().into()),
                settings: None,
                llm: expected
            },
            "{fields}"
        );
    }
}

#[test]
fn judgement_accepts_model_names_not_in_a_catalogue() {
    let fields = "model = 'no-such-model'\neffort = 'whatever'\nspeed = 'warp'\n";
    let mut tree = project(format!("{EXECUTOR}{fields}").as_bytes());
    let defaults = format!(
        "offer = ['fast']\n[tasks.review]\ncontract = 'verdict'\n[tasks.review.executor]\nagent = 'reviewer'\n{fields}"
    );
    tree.file(OFFERS, defaults.as_bytes());
    let (reading, _) = tree.read(FILE_BYTES);
    assert_eq!(
        reading.judge(Home::Here, &deployment(), &LANDING_BOUNDS, Some(&reading)),
        Verdict { method: true, ci: false, faults: Box::new([]), more: 0, warnings: Box::new([]) }
    );
    let ways = read_ways_toml(defaults.as_bytes()).unwrap();
    let Executor::Agent { llm: Some(llm), .. } = &ways.tasks[0].executor else { panic!("models on the default gate") };
    assert_eq!(llm.model.as_deref(), Some(b"no-such-model".as_slice()));
}
