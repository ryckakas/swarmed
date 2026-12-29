//! What this host knows of phones, for as long as it runs: who may call, and what is said to them.

use std::collections::{HashMap, HashSet};

use iroh::SecretKey;
use swarmed_protocol::Claim;

use crate::Key;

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
        self.paired.remove(key)
    }

    /// Has no phone paired any more.
    pub(crate) fn unpairs(&mut self) {
        let phones = self.paired.drain().map(|(key, _name)| key);
        self.unpaired.extend(phones);
    }
}
