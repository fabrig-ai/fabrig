//! A need's push goes to each of its person's devices and to no one else's (domain/forge/being-told.md, 2).
use super::*;

const PARTY: u64 = 7;
const OTHER: u64 = 8;
const TOPIC: &[u8] = b"p1";
const ONE: &[u8] = br#"{"title":"temper","body":"1 thing needs you in project-1","project":1}"#;

fn device(party: u64, number: u32, name: &str) -> Device {
    Device {
        party,
        number,
        endpoint: format!("http://push.test:4000/push/{name}").into_bytes().into_boxed_slice(),
        p256dh: [4; 65],
        auth: [7; 16],
        label: b"phone".as_slice().into(),
        at: Wall::EPOCH,
    }
}

/// A deployment restored with these devices, whether it has push on or not.
fn with_devices(push: Option<&[u8]>, devices: &[Device]) -> Domain {
    let mut d = domain();
    let hosts = match push {
        Some(host) => {
            let list: Box<[Box<[u8]>]> = Box::new([Box::from(host)]);
            Some(list)
        }
        None => None,
    };
    d.devices = Some(Box::new(crate::devices::State::new(hosts, LIMITS.devices())));
    for row in devices {
        outputs(&mut d, Event::Restore { record: Stored::Device(row.clone()) });
    }
    d
}

#[test]
fn a_push_goes_to_each_device_of_the_party_and_carries_the_words_unchanged() {
    let d = with_devices(
        Some(b"http://push.test:4000"),
        &[device(PARTY, 1, "one"), device(PARTY, 2, "two"), device(OTHER, 1, "theirs")],
    );
    let pushes = d.pushes(PARTY, TOPIC, ONE);
    assert_eq!(pushes.len(), 2, "one per device, none for another party's");
    for (push, (number, name)) in pushes.iter().zip([(1, "one"), (2, "two")]) {
        assert_eq!((push.party, push.device), (PARTY, number));
        assert_eq!(push.endpoint.as_ref(), format!("http://push.test:4000/push/{name}").as_bytes());
        assert_eq!((push.p256dh, push.auth), ([4; 65], [7; 16]));
        assert_eq!((push.topic.as_ref(), push.payload.as_ref()), (TOPIC, ONE));
    }
}

#[test]
fn a_party_with_no_device_or_a_deployment_with_push_off_pushes_nothing() {
    let without = with_devices(Some(b"http://push.test:4000"), &[device(OTHER, 1, "theirs")]);
    assert!(without.pushes(PARTY, TOPIC, ONE).is_empty(), "no device of the party's own");
    let off = with_devices(None, &[device(PARTY, 1, "one")]);
    assert!(off.pushes(PARTY, TOPIC, ONE).is_empty(), "push is off");
    assert!(domain().pushes(PARTY, TOPIC, ONE).is_empty(), "no device state at all");
}
