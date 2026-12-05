//! A fake engine's per-attempt chat-file exchanges, for checkout stories.
use std::collections::BTreeMap;
use temper_worker_domain_checkout::files::{Answer, Ask};

const PIECE: usize = 65_536;

#[derive(Default)]
pub struct Engine {
    pub waiting: BTreeMap<u64, Vec<u8>>,
    pub read: Vec<(u64, u32)>,
    pub told: Vec<Vec<u64>>,
    pub sent: Vec<(Vec<u8>, u32)>,
    pub handed: BTreeMap<Vec<u8>, Vec<u8>>,
    incoming: Vec<u8>,
    current: Vec<u8>,
}

impl Engine {
    pub fn answer(&mut self, ask: Ask, fault: Option<Answer>) -> Answer {
        match ask {
            Ask::WaitingPiece { number, offset } => {
                self.read.push((number, offset));
                if let Some(answer) = fault {
                    return answer;
                }
                let Some(bytes) = self.waiting.get(&number) else { return Answer::NotWaiting };
                let start = usize::try_from(offset).expect("piece offset");
                assert_eq!(start % PIECE, 0);
                let end = (start + PIECE).min(bytes.len());
                Answer::Piece { bytes: bytes[start..end].into() }
            }
            Ask::Received { numbers } => {
                self.told.push(numbers.to_vec());
                if let Some(answer) = fault {
                    return answer;
                }
                for number in numbers {
                    assert!(self.waiting.remove(&number).is_some());
                }
                Answer::Kept
            }
            Ask::Hand { name, size, sha256, offset, bytes } => {
                self.sent.push((name.to_vec(), offset));
                if offset == 0 {
                    self.incoming.clear();
                    self.current = name.to_vec();
                }
                assert_eq!(&*name, self.current.as_slice(), "one file being handed");
                let at = usize::try_from(offset).expect("piece offset");
                assert_eq!(at, self.incoming.len(), "pieces in order");
                assert_eq!(at % PIECE, 0, "pieces are aligned");
                let size = usize::try_from(size).expect("fixture file size");
                assert_eq!(bytes.len(), (size - at).min(PIECE), "exact piece size");
                self.incoming.extend_from_slice(&bytes);
                let last = self.incoming.len() == size;
                let answer = fault.unwrap_or(if last { Answer::Handed } else { Answer::Kept });
                if last && answer == Answer::Handed {
                    assert_eq!(skein_lib::sha256::digest(&self.incoming), sha256);
                    assert!(self.handed.insert(name.into_vec(), std::mem::take(&mut self.incoming)).is_none());
                }
                answer
            }
        }
    }
}
