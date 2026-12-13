//! Costs measured by smith, supplied as facts to the domain
//! (temper/docs/design/domain/agent/room.md, 4.4).

use crate::calls::{STATUS_CHARTER, STATUS_FAMILY};
use alloc::boxed::Box;
use jig_domain_core::settings::charter_room::{self, DeclarationOverride};
use jig_domain_core::tasks::Tools;
use skein_lib::{Duration, List};
use smith_domain_run as run;
use smith_protocol_translate::{Endpoint, Endpoints};
use temper_engine_domain::room::{Cost, HostPart};

/// Measure the frame, models and declarations independently of either receiving bound.
#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "the room table measures generic, status and copy-chat declarations together"
)]
pub fn host_part(
    limits: Option<&run::Limits>,
    allowance: u64,
    endpoints: &Endpoints,
    budgets: &jig_domain_core::CoreBriefBudgets,
) -> HostPart {
    let mut longest = b"".as_slice();
    for endpoint in endpoints.entries() {
        if endpoint.name.len() > longest.len() {
            longest = &endpoint.name;
        }
    }
    let mut entries = List::with_capacity(1);
    entries.push(Endpoint { name: longest.into(), number: 1, dialect: 1 }).expect("one measurement endpoint");
    let endpoints = Endpoints::new(entries);
    let mut charter = measurement_charter();
    let fixed = measure(&charter, limits, &endpoints);
    charter.models = Box::new([charter.llm.clone()]);
    let model = difference(measure(&charter, limits, &endpoints), fixed);
    charter.models = Box::new([]);
    // As for the model's base prices, measure the cache-write rate present.
    charter.llm.speed =
        Some(run::charter::Speed { name: Box::new([]), also: Box::new([]), prices: charter.llm.prices });
    let with_speed = measure(&charter, limits, &endpoints);
    let speed = difference(with_speed, fixed);
    if let Some(speed) = &mut charter.llm.speed {
        speed.also = Box::new([Box::new([])]);
    }
    let speed_alias = difference(measure(&charter, limits, &endpoints), with_speed);
    charter.llm.speed = None;
    let mut sections = List::with_capacity(6);
    for (kind, budget) in [
        (jig_domain_core::brief::Core::Task, budgets.task),
        (jig_domain_core::brief::Core::TranscriptTail, budgets.tail),
        (jig_domain_core::brief::Core::Results, budgets.dependencies),
        (jig_domain_core::brief::Core::Attempts, budgets.attempts),
        (jig_domain_core::brief::Core::Plan, budgets.plan),
        (jig_domain_core::brief::Core::NotesIndex, budgets.notes),
    ] {
        let section = crate::section(&temper_engine_domain::BriefSection {
            kind: temper_engine_domain::BriefKind::Core(kind),
            body: temper_engine_domain::BriefBody::Text(skein_lib::bytes::zeroed(
                usize::try_from(budget).expect("brief budget fits usize"),
            )),
        });
        sections.push(section).expect("six floor sections");
    }
    charter.brief.sections = sections.into_boxed();
    let mut floor = difference(measure(&charter, limits, &endpoints), fixed);
    floor.rendered = 0;
    charter.brief.sections = Box::new([]);
    let more = measure_more(&mut charter, limits, &endpoints);
    let mut table = HostPart { allowance, fixed, model, more, speed, speed_alias, floor, ..HostPart::EMPTY };
    if let Some(limits) = limits {
        table.bound = Some(limits.host_part);
    }
    let families = jig_domain_core::ToolFamilies::JIG;
    let asking = Tools(families.ask.0 | families.settings);
    for tool in crate::calls::tools_for(Duration::from_secs(1), asking, asking, crate::calls::WorkTools::None, false) {
        let settings = tool.name.as_ref() == b"propose_settings";
        charter.grants.host_tools = Box::new([tool]);
        let cost = difference(measure(&charter, limits, &endpoints), fixed);
        if settings {
            table.asking_settings = table.asking_settings.plus(cost);
        } else {
            table.asking = table.asking.plus(cost);
        }
    }
    let status_family = Tools(STATUS_FAMILY);
    charter.grants.host_tools = crate::calls::tools_for_charter(
        STATUS_CHARTER,
        Duration::from_secs(1),
        status_family,
        status_family,
        crate::calls::WorkTools::None,
        false,
    );
    let status = difference(measure(&charter, limits, &endpoints), fixed);
    table.declaration_override = Some(DeclarationOverride {
        charter: STATUS_CHARTER,
        family: STATUS_FAMILY,
        cost: charter_room::Cost { rendered: status.rendered, owned: status.owned, encoded: status.encoded },
    });
    let message = Tools(jig_domain_core::ToolFamilies::JIG.message.0);
    for tool in
        crate::calls::copy_chat_tools(Duration::from_secs(1), message, message, crate::calls::WorkTools::None, false)
    {
        if tool.name.as_ref() == b"decided" {
            charter.grants.host_tools = Box::new([tool]);
            table.copy_answer = difference(measure(&charter, limits, &endpoints), fixed);
        }
    }
    let widest = temper_engine_domain::RunPolicy::EVERY_FAMILY;
    for spec in crate::calls::SPECS {
        use crate::calls::Offer;
        if !spec.offer.allows(widest, widest, false, true) {
            continue;
        }
        let family = match spec.offer {
            Offer::Every => None,
            Offer::Family(family) => Some(family.0),
            Offer::Work => Some(families.delegate.0),
            Offer::Settings { asking: _ } => Some(jig_domain_core::ToolFamilies::JIG.settings),
            Offer::Asking | Offer::More | Offer::Kept => {
                unreachable!("conditional tools are not in the family measurement")
            }
        };
        // The full start schema bounds both caller-specific projections.
        let mut tool = crate::calls::declaration(spec, Duration::from_secs(1), true, false);
        let decided = tool.name.as_ref() == b"decided";
        if tool.name.as_ref() == b"delegate" {
            tool.description = crate::calls::START_DELEGATE.into();
        }
        charter.grants.host_tools = Box::new([tool]);
        let mut cost = difference(measure(&charter, limits, &endpoints), fixed);
        if decided {
            // Control offers one form of `decided`, so reserve the larger form, not both.
            cost = Cost {
                rendered: cost.rendered.max(table.copy_answer.rendered),
                owned: cost.owned.max(table.copy_answer.owned),
                encoded: cost.encoded.max(table.copy_answer.encoded),
            };
        }
        match family {
            Some(family) => {
                let index = usize::try_from(family.trailing_zeros()).expect("JIG family bit index");
                let slot = table.families.get_mut(index).expect("JIG family slot");
                *slot = slot.plus(cost);
            }
            None => table.always = table.always.plus(cost),
        }
    }
    table
}

fn measure_more(charter: &mut run::Charter, limits: Option<&run::Limits>, endpoints: &Endpoints) -> Cost {
    charter.grants.agents = true;
    let base = measure(charter, limits, endpoints);
    charter.more = Some(crate::MORE_LINE.into());
    let mut tools = List::with_capacity(u32::try_from(crate::calls::SPECS.len()).expect("fixed tool list"));
    for spec in crate::calls::SPECS {
        if let crate::calls::Offer::More = spec.offer {
            tools.push(crate::calls::declaration(spec, Duration::from_secs(1), true, false)).expect("fixed tool list");
        }
    }
    charter.grants.host_tools = tools.into_boxed();
    let more = difference(measure(charter, limits, endpoints), base);
    charter.grants.host_tools = Box::new([]);
    charter.more = None;
    charter.grants.agents = false;
    more
}

fn difference(whole: Cost, base: Cost) -> Cost {
    Cost {
        rendered: whole.rendered.checked_sub(base.rendered).expect("additive rendered cost"),
        owned: whole.owned.checked_sub(base.owned).expect("additive ownership"),
        encoded: whole.encoded.checked_sub(base.encoded).expect("additive encoding"),
    }
}

fn measure(charter: &run::Charter, limits: Option<&run::Limits>, endpoints: &Endpoints) -> Cost {
    let mut rendered = 0;
    if let Some(limits) = limits {
        let measuring = run::Limits { host_part: u64::from(u32::MAX), ..*limits };
        rendered = measuring
            .host_part
            .checked_sub(u64::from(run::brief_room(charter, None, &measuring).expect("bounded measurement charter")))
            .expect("measured room");
    }
    Cost {
        rendered,
        owned: charter.owned_bytes().expect("bounded measurement ownership"),
        encoded: skein_lib::len_u64(
            smith_protocol_translate::encode_charter(charter, &smith_charter::CEILINGS, endpoints)
                .expect("bounded measurement encoding")
                .len(),
        ),
    }
}

/// Measure the largest translated Change contract, including mid-run delivery.
fn measurement_charter() -> run::Charter {
    use jig_protocol_charter as charter;
    let max = charter::CONTRACT_TEXT_MAX;
    let charter = charter::Charter {
        mode: run::Mode::Finite,
        conversation: false,
        instructions: Box::new([]),
        brief: Box::new([]),
        tools: Box::new([]),
        wait: charter::WAIT_GRANTED,
        waiting: Duration::ZERO,
        resumes: false,
        budget: charter::Budget {
            turns: 1,
            spend: 1,
            time: Duration::from_secs(1),
            reserve: charter::Reserve { turns: 1, time: Duration::from_secs(1) },
        },
        model: charter::Llm {
            grant: Some(1),
            speed: None,
            model: charter::Model {
                prices: charter::Prices { input: 1, cached: 1, cache_write: Some(1), output: 1, unit: 1 },
                dialect: 1,
                endpoint: 1,
                name: Box::new([]),
                window: 1,
                output: 1,
                effort: Some(Box::new([])),
            },
        },
        models: Box::new([]),
        workspace: charter::WorkspaceTools { inspect: false, modify: false, shell: false },
        delivers: false,
        agents: false,
        conventions: Some(charter::Conventions {
            guide: b"AGENTS.md".as_slice().into(),
            hooks: Some(b".temper/hooks".as_slice().into()),
        }),
        words: u32::MAX,
        contract: charter::Contract {
            report: None,
            failure: Some(charter::TextRule { max, fields: Box::new([]) }),
            verdicts: Box::new([charter::VerdictRule {
                name: Box::from(b"no_change".as_slice()),
                text_max: max,
                fields: Box::new([]),
                items: charter::Items { min: 0, max: 0, kinds: Box::new([]) },
            }]),
            change: Some(charter::ChangeRule {
                checks_must_pass: charter::CONTRACT_CHECKS_MUST_PASS,
                fields: Box::new([
                    charter::FieldRule { name: Box::from(b"title".as_slice()), max },
                    charter::FieldRule { name: Box::from(b"body".as_slice()), max: u32::MAX },
                ]),
            }),
        },
    };
    // Optional model fields are present, effort empty: absent fields in stock models
    // make this encoded sum conservative (room.md, 4.4), never an underestimate.
    let mut measured = jig_protocol_charter::charter(charter).expect("measurement charter's bounded contract");
    crate::start::offer_fields(&mut measured);
    measured.grants.contract = crate::wire::VERSION;
    // The project may supply a delivery-check bound, whose optional payload also belongs to the frame.
    measured.check_timeout = Some(Duration::from_secs(86_400));
    measured
}
