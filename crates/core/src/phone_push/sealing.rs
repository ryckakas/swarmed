//! Encrypting a push for one phone, as Web Push has it (RFC 8291), so that the service that hands it
//! on reads nothing.
//!
//! - **Two things of the phone's go into it:** its public key and the secret it made up beside that.
//!   Whoever knows only the key can neither read a push nor write one.
//! - **Each push has a key pair and a salt of its own,** made here and forgotten, so that this host
//!   could not read an earlier one again either.
//! - **One record, and no padding.** Every push is as long as every other before it comes here
//!   (`PUSH_LENGTH`), and what is added is always the same: 103 bytes.
//! - **Encrypting makes up no random number by itself:** the salt and what makes the key pair are given
//!   in, so that the standard's own example holds it to every byte.

use ring::aead::{AES_128_GCM, Aad, LessSafeKey, NONCE_LEN, Nonce, UnboundKey};
use ring::agreement::{ECDH_P256, EphemeralPrivateKey, UnparsedPublicKey, agree_ephemeral};
use ring::error::Unspecified;
use ring::hkdf::{HKDF_SHA256, KeyType, Prk, Salt};
use ring::rand::{SecureRandom, generate};
use swarmed_protocol::{PushKey, PushSecret};

/// How many random bytes make each push's keys its own.
const SALT_LENGTH: usize = 16;

/// How long a record may be, which is said at the start of every push. One is all there is, and it
/// is shorter.
const RECORD_LENGTH: u32 = 4096;

/// What ends the last record's content, by which a reader knows that none follows.
const LAST_RECORD: u8 = 2;

/// How many bytes are asked of a key derivation.
struct Length(usize);

impl KeyType for Length {
    fn len(&self) -> usize {
        self.0
    }
}

/// Whether `key` is a point on the curve, which a phone's has to be. An error is for randomness that
/// did not come, and says nothing of the key.
pub(super) fn is_a_point(key: &PushKey, random: &dyn SecureRandom) -> Result<bool, Unspecified> {
    let own = EphemeralPrivateKey::generate(&ECDH_P256, random)?;
    let theirs = UnparsedPublicKey::new(&ECDH_P256, key.bytes());
    Ok(agree_ephemeral(own, &theirs, |_| ()).is_ok())
}

/// A salt for one push, from `random`.
pub(super) fn fresh_salt(random: &dyn SecureRandom) -> Result<[u8; SALT_LENGTH], Unspecified> {
    Ok(generate(random)?.expose())
}

/// `content` encrypted for the phone with this `key` and `secret`: the body of a push. `random` makes
/// the key pair, and is asked for nothing else.
///
/// An error is for a key that is no point on the curve, and for randomness that did not come.
pub(super) fn sealed(
    content: &[u8],
    key: &PushKey,
    secret: &PushSecret,
    salt: [u8; SALT_LENGTH],
    random: &dyn SecureRandom,
) -> Result<Vec<u8>, Unspecified> {
    let own = EphemeralPrivateKey::generate(&ECDH_P256, random)?;
    let public = own.compute_public_key()?;
    let public = public.as_ref();
    let theirs = UnparsedPublicKey::new(&ECDH_P256, key.bytes());
    let shared = agree_ephemeral(own, &theirs, |shared| {
        Salt::new(HKDF_SHA256, secret.bytes()).extract(shared)
    })?;
    let info: [&[u8]; 3] = [b"WebPush: info\0", key.bytes(), public];
    let mut material = [0; 32];
    shared
        .expand(&info, Length(material.len()))?
        .fill(&mut material)?;
    let keys = Salt::new(HKDF_SHA256, &salt).extract(&material);

    let mut record = Vec::with_capacity(content.len() + 1 + AES_128_GCM.tag_len());
    record.extend_from_slice(content);
    record.push(LAST_RECORD);
    let (key, nonce) = key_and_nonce(&keys)?;
    key.seal_in_place_append_tag(nonce, Aad::empty(), &mut record)?;

    let public_length = u8::try_from(public.len()).map_err(|_| Unspecified)?;
    Ok([
        salt.as_slice(),
        &RECORD_LENGTH.to_be_bytes(),
        &[public_length],
        public,
        &record,
    ]
    .concat())
}

/// What the one record is encrypted with. The keys are of this push alone, so the nonce is used once.
fn key_and_nonce(keys: &Prk) -> Result<(LessSafeKey, Nonce), Unspecified> {
    let key = keys.expand(&[b"Content-Encoding: aes128gcm\0"], &AES_128_GCM)?;
    let mut nonce = [0; NONCE_LEN];
    keys.expand(&[b"Content-Encoding: nonce\0"], Length(NONCE_LEN))?
        .fill(&mut nonce)?;
    let key = LessSafeKey::new(UnboundKey::from(key));
    Ok((key, Nonce::assume_unique_for_key(nonce)))
}

#[cfg(test)]
mod tests {
    use base64::Engine;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use ring::rand::SystemRandom;
    #[expect(
        deprecated,
        reason = "ring has no other way to a key pair that is known beforehand"
    )]
    use ring::test::rand::FixedSliceRandom;
    use swarmed_protocol::PUSH_LENGTH;

    use super::*;

    /// The example of RFC 8291, appendix A.
    const CONTENT: &str = "When I grow up, I want to be a watermelon";
    const PHONE_KEY: &str = "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcx\
                             aOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkN\
                             toIAiw4";
    const PHONE_SECRET: &str = "BTBZMqHH6r4Tts7J_aSIgg";
    const OWN_PRIVATE: &str = "yfWPiYE-n46HLnH0KqZOF1fJJU3MYrct3AELtAQ-oRw";
    const SALT: &str = "DGv6ra1nlYgDCS1FRnbzlw";
    const BODY: &str = "DGv6ra1nlYgDCS1FRnbzlwAAEABBBP4z9KsN6nGRTbVYI_c7VJSPQTBtkgcy27mlmlMoZIIg\
                        Dll6e3vCYLocInmYWAmS6TlzAC8wEqKK6PBru3jl7A_yl95bQpu6cVPTpK4Mqgkf1CXztLVBSt2K\
                        s3oZwbuwXPXLWyouBWLVWGNWQexSgSxsj_Qulcy4a-fN";

    fn bytes<const LENGTH: usize>(written: &str) -> [u8; LENGTH] {
        let bytes = URL_SAFE_NO_PAD.decode(written).expect("is base64url");
        bytes.try_into().expect("is as long as it is due")
    }

    #[test]
    #[expect(
        deprecated,
        reason = "ring has no other way to a key pair that is known beforehand"
    )]
    fn the_standards_own_example_comes_out_byte_for_byte() {
        let (key, secret) = (PushKey::read(PHONE_KEY), PushSecret::read(PHONE_SECRET));
        let (key, secret) = (key.expect("a key"), secret.expect("a secret"));
        let private: [u8; 32] = bytes(OWN_PRIVATE);
        let own = FixedSliceRandom { bytes: &private };
        let body = sealed(CONTENT.as_bytes(), &key, &secret, bytes(SALT), &own).expect("seals");
        assert_eq!(URL_SAFE_NO_PAD.encode(body), BODY);
    }

    #[test]
    fn every_push_is_2151_bytes_long_and_no_two_are_alike() {
        let (key, secret) = (PushKey::read(PHONE_KEY), PushSecret::read(PHONE_SECRET));
        let (key, secret) = (key.expect("a key"), secret.expect("a secret"));
        let random = SystemRandom::new();
        // The same for both, so that the key pair alone has to tell them apart.
        let salt = fresh_salt(&random).expect("random bytes");
        let body = || sealed(&[b' '; PUSH_LENGTH], &key, &secret, salt, &random);
        let (one, other) = (body().expect("seals"), body().expect("seals"));
        assert_eq!((one.len(), other.len()), (2151, 2151));
        assert_ne!(one, other);
    }

    #[test]
    fn a_key_that_is_no_point_on_the_curve_is_known_and_nothing_is_encrypted_for_it() {
        let random = SystemRandom::new();
        let good = PushKey::read(PHONE_KEY).expect("a key");
        assert_eq!(is_a_point(&good, &random), Ok(true));
        // One bit of a point changed is none, and neither is the start of a compressed one.
        let (mut moved, mut compressed) = (*good.bytes(), *good.bytes());
        moved[64] ^= 1;
        compressed[0] = 2;
        for none in [moved, compressed, [0; 65], [4; 65]] {
            let none = PushKey::new(none);
            assert_eq!(is_a_point(&none, &random), Ok(false));
            let secret = PushSecret::new([1; 16]);
            let salt = fresh_salt(&random).expect("random bytes");
            assert!(sealed(b"a", &none, &secret, salt, &random).is_err());
        }
    }
}
