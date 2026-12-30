//! The key that this host signs its pushes with, and the signature (RFC 8292).
//!
//! - **A phone gets its address for this key alone:** the push service takes a push there only if it
//!   is signed with it. So an address that somebody comes by is of no use without the key, and a new
//!   key makes every address before it useless ([`SigningKey::mark`]).
//! - **It says nothing of whose it is.** Google sees the public half with every push, and knows by it
//!   that two come from the same Mac. The contact that the standard asks for leads nowhere
//!   ([`CONTACT`]).
//! - **It is kept as the host key is** (`key_file.rs`), in a file that only the user can read, and is
//!   as far out of an agent's reach: in no tool, event, log or `Debug`.
//! - **A signature is of the push service and a time, and not of what is sent,** and counts for
//!   [`SIGNED_FOR`] seconds. It is made anew for every push, so there is none to keep.

use std::fmt;
use std::path::Path;

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use ring::error::Unspecified;
use ring::rand::{SecureRandom, SystemRandom};
use ring::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair};
use serde::Serialize;
use swarmed_protocol::PushKey;

use crate::error::{Error, Result};
use crate::key_file::{self, Held};
use crate::pairing::hashed;

/// How long a signature counts, in seconds. The push service takes a day at most.
const SIGNED_FOR: i64 = 12 * 60 * 60;

/// Whom the push service may turn to about these pushes, which the standard has to be an address.
/// This one is set aside for examples: whose Mac it is is nobody's business there.
const CONTACT: &str = "https://example.com";

/// The first part of every signature: what it is, and how it was made.
const HEAD: &str = r#"{"typ":"JWT","alg":"ES256"}"#;

/// More bytes than a key's file has, which is PKCS#8 with both halves.
const LONGEST_FILE: usize = 512;

/// The key that this host signs its pushes with.
pub(super) struct SigningKey {
    pair: EcdsaKeyPair,
    public: PushKey,
}

/// What is signed.
#[derive(Serialize)]
struct Claims<'a> {
    /// The push service that it is for, by its origin.
    aud: &'a str,
    /// Until when it counts, in seconds since 1970.
    exp: i64,
    sub: &'a str,
}

impl SigningKey {
    /// The key in the file at `path`, or none if there is no file. Anything else that is there is
    /// [`Error::PushKeyUnusable`].
    pub(super) fn read(path: &Path) -> Result<Option<Self>> {
        key_file::read(path, LONGEST_FILE, Self::of).map_err(|reason| unusable(path, reason))
    }

    /// The key in the file at `path`, made now if there is none.
    pub(super) fn read_or_made(path: &Path) -> Result<Self> {
        if let Some(key) = Self::read(path)? {
            return Ok(key);
        }
        let random = SystemRandom::new();
        let made = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &random)
            .map_err(|Unspecified| no_randomness())?;
        key_file::put_if_none(path, made.as_ref())?;
        let gone = || unusable(path, "it was gone again as soon as it was made".to_string());
        Self::read(path)?.ok_or_else(gone)
    }

    /// The key that a file holds, or why it holds none.
    fn of(held: &[u8]) -> Held<Self> {
        let random = SystemRandom::new();
        EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, held, &random)
            .ok()
            .and_then(|pair| {
                let public = pair.public_key().as_ref().try_into().ok()?;
                Some(Self {
                    pair,
                    public: PushKey::new(public),
                })
            })
            .ok_or_else(|| "it is not a key".to_string())
    }

    /// The public half, for which a phone gets its address.
    pub(super) const fn public(&self) -> &PushKey {
        &self.public
    }

    /// By what the store knows which key an address belongs to.
    pub(super) fn mark(&self) -> String {
        hashed(self.public.bytes())
    }

    /// The `Authorization` of a push to the service with this `origin`, signed at `now`, in seconds
    /// since 1970.
    pub(super) fn authorization(
        &self,
        origin: &str,
        now: i64,
        random: &dyn SecureRandom,
    ) -> Result<String> {
        let claims = serde_json::to_vec(&Claims {
            aud: origin,
            exp: now + SIGNED_FOR,
            sub: CONTACT,
        })?;
        let (head, claims) = (URL_SAFE_NO_PAD.encode(HEAD), URL_SAFE_NO_PAD.encode(claims));
        let signed = format!("{head}.{claims}");
        let signature = self
            .pair
            .sign(random, signed.as_bytes())
            .map_err(|Unspecified| no_randomness())?;
        let signature = URL_SAFE_NO_PAD.encode(signature);
        let public = self.public.written();
        Ok(format!("vapid t={signed}.{signature}, k={public}"))
    }
}

impl fmt::Debug for SigningKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SigningKey(..)")
    }
}

fn unusable(path: &Path, reason: String) -> Error {
    Error::PushKeyUnusable {
        path: path.to_path_buf(),
        reason,
    }
}

/// The system gave no random bytes, the one thing that signing and encrypting can fail for once the
/// keys were seen to be keys.
pub(super) fn no_randomness() -> Error {
    let said = "the system gave no random bytes to encrypt a push with";
    Error::Io(std::io::Error::other(said))
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use ring::signature::{ECDSA_P256_SHA256_FIXED, UnparsedPublicKey};
    use serde_json::{Value, json};

    use super::*;

    const ORIGIN: &str = "https://fcm.googleapis.com";

    fn decoded(part: &str) -> Vec<u8> {
        URL_SAFE_NO_PAD.decode(part).expect("is base64url")
    }

    #[test]
    fn a_push_is_signed_for_its_service_alone_and_for_twelve_hours() {
        let dir = tempfile::tempdir().expect("temp dir");
        let key = SigningKey::read_or_made(&dir.path().join("push.key")).expect("makes one");
        let signed = key.authorization(ORIGIN, 1_800_000_000, &SystemRandom::new());
        let signed = signed.expect("signs");
        let (token, public) = signed
            .strip_prefix("vapid t=")
            .and_then(|parts| parts.split_once(", k="))
            .expect("has both parts");
        assert_eq!(decoded(public), key.public().bytes());

        let (said, signature) = token.rsplit_once('.').expect("has a signature");
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, decoded(public))
            .verify(said.as_bytes(), &decoded(signature))
            .expect("the signature is the key's own");
        let parts: Vec<Value> = said
            .split('.')
            .map(|part| serde_json::from_slice(&decoded(part)).expect("is JSON"))
            .collect();
        let claims = json!({ "aud": ORIGIN, "exp": 1_800_043_200, "sub": "https://example.com" });
        assert_eq!(parts, [json!({ "typ": "JWT", "alg": "ES256" }), claims]);
    }

    #[test]
    fn a_key_is_made_once_and_is_the_users_alone() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("data").join("phone-push.key");
        assert!(SigningKey::read(&path).expect("reads").is_none());
        let first = SigningKey::read_or_made(&path).expect("makes one").mark();
        let mode = || {
            let file = std::fs::metadata(&path).expect("is there");
            file.permissions().mode() & 0o777
        };
        assert_eq!(mode(), 0o600);
        let again = SigningKey::read_or_made(&path).expect("reads it");
        assert_eq!(again.mark(), first);
        // Put back from a backup that others can read, it is the user's alone as it was read.
        let shared = std::fs::Permissions::from_mode(0o644);
        std::fs::set_permissions(&path, shared).expect("sets");
        assert!(SigningKey::read(&path).expect("reads").is_some());
        assert_eq!(mode(), 0o600);
        assert_eq!(format!("{again:?}"), "SigningKey(..)");
    }

    #[test]
    fn a_file_that_is_no_key_is_said_to_be_none_and_stays_as_it_is() {
        let dir = tempfile::tempdir().expect("temp dir");
        let path = dir.path().join("phone-push.key");
        let held = "not a key, and told to nobody";
        std::fs::write(&path, held).expect("writes");
        for tried in [
            SigningKey::read(&path).map(drop),
            SigningKey::read_or_made(&path).map(drop),
        ] {
            let said = tried.expect_err("is none").to_string();
            assert!(said.contains("it is not a key"), "{said}");
            assert!(!said.contains("told to nobody"), "{said}");
        }
        assert_eq!(std::fs::read_to_string(&path).expect("reads"), held);
    }
}
