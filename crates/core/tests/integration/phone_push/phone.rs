//! A phone as these tests need one: what it registers with, and its reading of a push, by the
//! standard (RFC 8291) and with none of the core's own code.

use ring::aead::{AES_128_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use ring::agreement::{ECDH_P256, EphemeralPrivateKey, UnparsedPublicKey, agree_ephemeral};
use ring::hkdf::{HKDF_SHA256, KeyType, Salt};
#[expect(
    deprecated,
    reason = "ring has no other way to a key pair that is used more than once"
)]
use ring::test::rand::FixedByteRandom;
use swarmed_core::{KEY_BYTES, PhonePushMessage};
use swarmed_protocol::{Push, PushAddress, PushKey, PushRegistration, PushSecret, WaitingKind};

/// A phone, by the key it is paired with. All else of it follows from that.
#[derive(Debug, Clone, Copy)]
pub(super) struct Phone(pub(super) [u8; KEY_BYTES]);

pub(super) const PIXEL: Phone = Phone([1; KEY_BYTES]);
pub(super) const TABLET: Phone = Phone([2; KEY_BYTES]);

struct Length(usize);

impl KeyType for Length {
    fn len(&self) -> usize {
        self.0
    }
}

impl Phone {
    /// The private half of what its pushes are encrypted for.
    #[expect(
        deprecated,
        reason = "ring has no other way to a key pair that is used more than once"
    )]
    fn private(self) -> EphemeralPrivateKey {
        let random = FixedByteRandom { byte: self.0[0] };
        EphemeralPrivateKey::generate(&ECDH_P256, &random).expect("makes one")
    }

    pub(super) fn public(self) -> PushKey {
        let public = self.private().compute_public_key().expect("has one");
        PushKey::new(public.as_ref().try_into().expect("is a point"))
    }

    fn secret(self) -> PushSecret {
        PushSecret::new([self.0[0] ^ 0xff; 16])
    }

    pub(super) fn address(self) -> String {
        format!("https://fcm.googleapis.com/wp/phone-{}:APA91b", self.0[0])
    }

    /// What it registers with at a host that signs with `signer`, with these kinds off.
    pub(super) fn registration(self, signer: &PushKey, off: &[WaitingKind]) -> PushRegistration {
        PushRegistration {
            address: PushAddress::new(self.address()),
            signer: signer.clone(),
            key: self.public(),
            secret: self.secret(),
            off: off.iter().copied().collect(),
        }
    }

    /// What `message` holds, as this phone decrypts it.
    pub(super) fn opened(self, message: &PhonePushMessage) -> String {
        let body = message.body();
        assert_eq!(body.len(), 2151, "every push is as long as any other");
        let (head, record) = body.split_at(86);
        let (salt, public) = (&head[..16], &head[21..]);
        let theirs = UnparsedPublicKey::new(&ECDH_P256, public);
        let shared = agree_ephemeral(self.private(), &theirs, |shared| {
            Salt::new(HKDF_SHA256, self.secret().bytes()).extract(shared)
        });
        let own = self.public();
        let info: [&[u8]; 3] = [b"WebPush: info\0", own.bytes(), public];
        let mut material = [0; 32];
        let shared = shared.expect("they agree");
        let filled = shared
            .expand(&info, Length(32))
            .expect("is short")
            .fill(&mut material);
        filled.expect("is as long");
        let keys = Salt::new(HKDF_SHA256, salt).extract(&material);
        let key = keys
            .expand(&[b"Content-Encoding: aes128gcm\0"], &AES_128_GCM)
            .expect("is short");
        let mut nonce = [0; 12];
        let filled = keys
            .expand(&[b"Content-Encoding: nonce\0"], Length(12))
            .expect("is short")
            .fill(&mut nonce);
        filled.expect("is as long");
        let mut content = record.to_vec();
        let content = LessSafeKey::new(UnboundKey::from(key))
            .open_in_place(
                Nonce::assume_unique_for_key(nonce),
                Aad::empty(),
                &mut content,
            )
            .expect("is encrypted for this phone");
        let content = content.strip_suffix(&[2]).expect("is the last record");
        String::from_utf8(content.to_vec()).expect("is text")
    }

    /// What `message` says to this phone.
    pub(super) fn reads(self, message: &PhonePushMessage) -> Push {
        Push::read(self.opened(message).as_bytes()).expect("is one")
    }
}
