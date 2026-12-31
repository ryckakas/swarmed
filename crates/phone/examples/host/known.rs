//! What this host knows of phones, for as long as it runs: who may call, and what is said to them.

use std::collections::{HashMap, HashSet};

use iroh::SecretKey;
use swarmed_protocol::Claim;

use crate::Key;
use crate::pushes::Pushes;

#[derive(Default)]
pub(crate) struct Known {
    /// The key in the code that nobody has used yet.
    pub(crate) code: Option<Key>,
    /// Those in the codes that were used, each with the phone that did. That phone may use it again,
    /// as when it lost the answer or its user went back.
    used: HashMap<Key, Key>,
    /// The phone that used the last code and has no answer yet.
    asks: Option<Asking>,
    /// The paired phones, by what they call themselves.
    paired: HashMap<Key, String>,
    /// Those that got a no, and hear it again when they ask how it went.
    refused: HashSet<Key>,
    unpaired: HashSet<Key>,
    /// How notices stand, for the paired ones.
    pub(crate) pushes: Pushes,
}

#[derive(Clone)]
pub(crate) struct Asking {
    pub(crate) key: Key,
    pub(crate) name: String,
    pub(crate) number: String,
}

/// Whose a key is.
pub(crate) enum Who {
    Paired(String),
    Asks(Asking),
    HasCode,
    Refused,
    Unpaired,
}

impl Known {
    pub(crate) fn who(&self, key: &Key) -> Option<Who> {
        if let Some(name) = self.paired.get(key) {
            return Some(Who::Paired(name.clone()));
        }
        if let Some(asking) = self.asks.as_ref().filter(|asking| asking.key == *key) {
            return Some(Who::Asks(asking.clone()));
        }
        if self.code.as_ref() == Some(key) || self.used.contains_key(key) {
            return Some(Who::HasCode);
        }
        if self.refused.contains(key) {
            return Some(Who::Refused);
        }
        self.unpaired.contains(key).then_some(Who::Unpaired)
    }

    /// What the phone with this key calls itself, if it is paired.
    pub(crate) fn name_of(&self, key: &Key) -> Option<&str> {
        self.paired.get(key).map(String::as_str)
    }

    pub(crate) fn is_paired(&self, key: &Key) -> bool {
        self.paired.contains_key(key)
    }

    pub(crate) fn is_asked_by(&self, key: &Key) -> bool {
        self.asks.as_ref().is_some_and(|asking| asking.key == *key)
    }

    /// Uses the code up for the phone with this claim. False if another phone was first.
    pub(crate) fn claimed(&mut self, code: &Key, claim: Claim) -> bool {
        if self.code.take_if(|waits| waits == code).is_none() {
            return self.used.get(code) == Some(&claim.key);
        }
        let [high, low, ..] = SecretKey::generate().to_bytes();
        let number = u16::from_be_bytes([high, low]) % 10_000;
        self.used.insert(*code, claim.key);
        self.refused.remove(&claim.key);
        self.asks = Some(Asking {
            key: claim.key,
            name: claim.name,
            number: format!("{number:04}"),
        });
        true
    }

    /// Takes the answer to the phone that asks. False if none does.
    pub(crate) fn answered(&mut self, yes: bool) -> bool {
        let Some(asking) = self.asks.take() else {
            return false;
        };
        if yes {
            self.unpaired.remove(&asking.key);
            self.paired.insert(asking.key, asking.name);
        } else {
            self.refused.insert(asking.key);
        }
        true
    }

    /// Has the phone with this key, which asked for it, paired no more, and gives what it calls
    /// itself. It is told so then and never again: from then on nobody knows it.
    pub(crate) fn leaves(&mut self, key: &Key) -> Option<String> {
        self.pushes.forgets(key);
        self.paired.remove(key)
    }

    /// Has no phone paired any more.
    pub(crate) fn unpairs(&mut self) {
        let phones = self.paired.drain().map(|(key, _name)| key);
        self.unpaired.extend(phones);
        self.pushes.forgets_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pushes::registration;

    const CODE: Key = [1; 32];
    const PHONE: Key = [2; 32];

    fn is_paired(known: &mut Known) {
        known.code = Some(CODE);
        let claim = Claim {
            key: PHONE,
            name: "Test phone".to_owned(),
        };
        assert!(known.claimed(&CODE, claim) && known.answered(true));
    }

    /// Whether the phone is registered for notices.
    fn is_registered(known: &mut Known) -> bool {
        let standing = known.pushes.standing(&PHONE).ok();
        standing.expect("how they stand").registered
    }

    /// Paired again, it registers anew, as with a real host.
    #[test]
    fn a_phone_that_is_paired_no_more_has_no_notices_either() {
        let leaves = |known: &mut Known| drop(known.leaves(&PHONE));
        for goes in [leaves, Known::unpairs] {
            let mut known = Known::default();
            is_paired(&mut known);
            let standing = known.pushes.standing(&PHONE).ok();
            let signer = standing.and_then(|standing| standing.key).expect("a key");
            let registers = known.pushes.registers(PHONE, registration(&signer, "a"));
            assert!(registers.is_ok() && is_registered(&mut known));
            goes(&mut known);
            is_paired(&mut known);
            assert!(!is_registered(&mut known));
        }
    }
}
