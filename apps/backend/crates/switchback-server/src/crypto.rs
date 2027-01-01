//! AES-256-GCM DEK/KEK envelope encryption with mandatory tenant/provider/KEK AAD binding.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

use aes_gcm::Aes256Gcm;
use aes_gcm::aead::{Aead as _, KeyInit as _, Payload};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use rand::RngCore as _;
use switchback_domain::validate_doc_id;
use zeroize::Zeroizing;

/// Canonical AAD format version defined in `db_contracts.md` §2.2.
pub const AAD_VERSION_V1: i64 = 1;
/// Length of a 256-bit DEK or KEK in bytes.
pub const KEY_LEN: usize = 32;
/// Length of a 96-bit AES-GCM nonce in bytes.
pub const NONCE_LEN: usize = 12;

/// Serialized envelope stored inside `/users/{uid}/secrets/{provider}`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncryptedEnvelope {
    /// Base64-encoded encrypted 32-byte DEK (includes 16-byte GCM tag).
    pub wrapped_dek_b64: String,
    /// Base64-encoded 12-byte nonce used for DEK wrapping.
    pub dek_nonce_b64: String,
    /// Base64-encoded ciphertext payload (includes 16-byte GCM tag).
    pub ciphertext_b64: String,
    /// Base64-encoded 12-byte nonce used for payload encryption.
    pub data_nonce_b64: String,
    /// Canonical AAD format version (currently `1`).
    pub aad_version: i64,
    /// Master KEK version identifier (e.g., `"kek-v1"`).
    pub kek_id: String,
}

/// Errors returned by envelope encryption and key-source operations.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CryptoError {
    /// Caller supplied an invalid tenant or provider identifier for AAD binding.
    #[error("invalid AAD binding identifier: {0}")]
    InvalidBinding(String),
    /// Requested KEK version is not loaded in the key source.
    #[error("unknown KEK version '{0}'")]
    UnknownKek(String),
    /// Envelope carries an unsupported AAD format version.
    #[error("unsupported envelope aad_version: {0}")]
    UnsupportedAadVersion(i64),
    /// Envelope fields failed base64 or length validation.
    #[error("malformed encrypted envelope: {0}")]
    MalformedEnvelope(String),
    /// Encryption operation failed.
    #[error("envelope encryption failed")]
    EncryptFailed,
    /// Decryption or GCM authentication failed (tampered data or mismatched AAD).
    #[error("envelope decryption failed")]
    DecryptFailed,
}

/// Key provider abstraction supporting KEK rotation and future Secret Manager integration.
///
/// Production deployments can swap [`InMemoryKeySource`] for a `SecretManagerKekProvider`
/// implementation backed by Google Cloud Secret Manager without altering encryption logic.
pub trait KeySource: Send + Sync {
    /// Returns the active KEK version identifier used for new encryptions.
    fn active_kek_id(&self) -> &str;

    /// Retrieves the 32-byte KEK matching `kek_id`, zeroized on drop.
    ///
    /// # Errors
    /// Returns [`CryptoError::UnknownKek`] if `kek_id` is unavailable.
    fn get_kek(&self, kek_id: &str) -> Result<Zeroizing<[u8; KEY_LEN]>, CryptoError>;
}

/// In-memory KEK ring sourced from `MASTER_KEK_BASE64` (or ephemeral local CSPRNG key).
pub struct InMemoryKeySource {
    active_id: String,
    keys: BTreeMap<String, Zeroizing<[u8; KEY_LEN]>>,
}

impl fmt::Debug for InMemoryKeySource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InMemoryKeySource")
            .field("active_id", &self.active_id)
            .field("loaded_key_count", &self.keys.len())
            .finish()
    }
}

impl InMemoryKeySource {
    /// Creates a key source with a single active KEK.
    #[must_use]
    pub fn single(active_id: impl Into<String>, key: Zeroizing<[u8; KEY_LEN]>) -> Self {
        let id = active_id.into();
        let mut keys = BTreeMap::new();
        keys.insert(id.clone(), key);
        Self {
            active_id: id,
            keys,
        }
    }

    /// Registers an additional historical KEK to support decryption during rotation.
    pub fn add_key(&mut self, kek_id: impl Into<String>, key: Zeroizing<[u8; KEY_LEN]>) {
        self.keys.insert(kek_id.into(), key);
    }
}

impl KeySource for InMemoryKeySource {
    fn active_kek_id(&self) -> &str {
        &self.active_id
    }

    fn get_kek(&self, kek_id: &str) -> Result<Zeroizing<[u8; KEY_LEN]>, CryptoError> {
        self.keys
            .get(kek_id)
            .map(|k| Zeroizing::new(**k))
            .ok_or_else(|| CryptoError::UnknownKek(kek_id.to_owned()))
    }
}

/// Envelope encryption contract abstracting secret protection from business services.
pub trait EnvelopeCrypto: Send + Sync {
    /// Encrypts `plaintext` bound to `(uid, provider, active_kek_id)`.
    ///
    /// # Errors
    /// Returns [`CryptoError`] if binding identifiers are invalid or AEAD fails.
    fn encrypt(
        &self,
        uid: &str,
        provider: &str,
        plaintext: &[u8],
    ) -> Result<EncryptedEnvelope, CryptoError>;

    /// Decrypts `envelope`, verifying AAD binding to `(uid, provider, envelope.kek_id)`.
    ///
    /// # Errors
    /// Returns [`CryptoError`] on unknown KEK, malformed envelope, or tag mismatch.
    fn decrypt(
        &self,
        uid: &str,
        provider: &str,
        envelope: &EncryptedEnvelope,
    ) -> Result<Zeroizing<Vec<u8>>, CryptoError>;
}

/// AES-256-GCM DEK+KEK envelope encryption implementation.
#[derive(Debug)]
pub struct AesGcmEnvelopeCrypto {
    key_source: Arc<dyn KeySource>,
}

impl AesGcmEnvelopeCrypto {
    /// Constructs a new cipher using the supplied [`KeySource`].
    #[must_use]
    pub fn new(key_source: Arc<dyn KeySource>) -> Self {
        Self { key_source }
    }
}

impl EnvelopeCrypto for AesGcmEnvelopeCrypto {
    fn encrypt(
        &self,
        uid: &str,
        provider: &str,
        plaintext: &[u8],
    ) -> Result<EncryptedEnvelope, CryptoError> {
        validate_binding_ids(uid, provider)?;
        let kek_id = self.key_source.active_kek_id().to_owned();
        let kek = self.key_source.get_kek(&kek_id)?;

        let mut dek = Zeroizing::new([0u8; KEY_LEN]);
        let mut dek_nonce = [0u8; NONCE_LEN];
        let mut data_nonce = [0u8; NONCE_LEN];
        let mut rng = rand::rng();
        rng.fill_bytes(dek.as_mut());
        rng.fill_bytes(&mut dek_nonce);
        rng.fill_bytes(&mut data_nonce);

        let dek_aad = wrap_aad(uid, provider, &kek_id);
        let data_aad = secret_aad(uid, provider, &kek_id);

        let data_cipher = Aes256Gcm::new((&*dek).into());
        let ciphertext = data_cipher
            .encrypt(
                (&data_nonce).into(),
                Payload {
                    msg: plaintext,
                    aad: data_aad.as_bytes(),
                },
            )
            .map_err(|_| CryptoError::EncryptFailed)?;

        let kek_cipher = Aes256Gcm::new((&*kek).into());
        let wrapped_dek = kek_cipher
            .encrypt(
                (&dek_nonce).into(),
                Payload {
                    msg: dek.as_ref(),
                    aad: dek_aad.as_bytes(),
                },
            )
            .map_err(|_| CryptoError::EncryptFailed)?;

        Ok(EncryptedEnvelope {
            wrapped_dek_b64: BASE64_STANDARD.encode(wrapped_dek),
            dek_nonce_b64: BASE64_STANDARD.encode(dek_nonce),
            ciphertext_b64: BASE64_STANDARD.encode(ciphertext),
            data_nonce_b64: BASE64_STANDARD.encode(data_nonce),
            aad_version: AAD_VERSION_V1,
            kek_id,
        })
    }

    fn decrypt(
        &self,
        uid: &str,
        provider: &str,
        envelope: &EncryptedEnvelope,
    ) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
        validate_binding_ids(uid, provider)?;
        if envelope.aad_version != AAD_VERSION_V1 {
            return Err(CryptoError::UnsupportedAadVersion(envelope.aad_version));
        }
        let kek = self.key_source.get_kek(&envelope.kek_id)?;
        let dek_nonce = decode_nonce(&envelope.dek_nonce_b64)?;
        let data_nonce = decode_nonce(&envelope.data_nonce_b64)?;
        let wrapped_dek = decode_b64(&envelope.wrapped_dek_b64, "wrapped_dek_b64")?;
        let ciphertext = decode_b64(&envelope.ciphertext_b64, "ciphertext_b64")?;

        let dek_aad = wrap_aad(uid, provider, &envelope.kek_id);
        let data_aad = secret_aad(uid, provider, &envelope.kek_id);

        let kek_cipher = Aes256Gcm::new((&*kek).into());
        let raw_dek = Zeroizing::new(
            kek_cipher
                .decrypt(
                    (&dek_nonce).into(),
                    Payload {
                        msg: &wrapped_dek,
                        aad: dek_aad.as_bytes(),
                    },
                )
                .map_err(|_| CryptoError::DecryptFailed)?,
        );
        let dek: [u8; KEY_LEN] = raw_dek.as_slice().try_into().map_err(|_| {
            CryptoError::MalformedEnvelope("unwrapped DEK must be 32 bytes".to_owned())
        })?;
        let dek = Zeroizing::new(dek);

        let data_cipher = Aes256Gcm::new((&*dek).into());
        let plaintext = data_cipher
            .decrypt(
                (&data_nonce).into(),
                Payload {
                    msg: &ciphertext,
                    aad: data_aad.as_bytes(),
                },
            )
            .map_err(|_| CryptoError::DecryptFailed)?;
        Ok(Zeroizing::new(plaintext))
    }
}

impl fmt::Debug for dyn KeySource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeySource")
            .field("active_kek_id", &self.active_kek_id())
            .finish()
    }
}

fn validate_binding_ids(uid: &str, provider: &str) -> Result<(), CryptoError> {
    validate_doc_id(uid).map_err(|err| CryptoError::InvalidBinding(err.to_string()))?;
    validate_doc_id(provider).map_err(|err| CryptoError::InvalidBinding(err.to_string()))?;
    Ok(())
}

fn wrap_aad(uid: &str, provider: &str, kek_id: &str) -> String {
    format!("switchback:dek:v1:{uid}:{provider}:{kek_id}")
}

fn secret_aad(uid: &str, provider: &str, kek_id: &str) -> String {
    format!("switchback:secret:v1:{uid}:{provider}:{kek_id}")
}

fn decode_nonce(encoded: &str) -> Result<[u8; NONCE_LEN], CryptoError> {
    let bytes = decode_b64(encoded, "nonce")?;
    bytes
        .as_slice()
        .try_into()
        .map_err(|_| CryptoError::MalformedEnvelope("nonce must decode to 12 bytes".to_owned()))
}

fn decode_b64(encoded: &str, field: &str) -> Result<Vec<u8>, CryptoError> {
    BASE64_STANDARD
        .decode(encoded.as_bytes())
        .map_err(|_| CryptoError::MalformedEnvelope(format!("{field} is not valid base64")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_crypto() -> AesGcmEnvelopeCrypto {
        let mut ks = InMemoryKeySource::single("kek-v1", Zeroizing::new([42u8; KEY_LEN]));
        ks.add_key("kek-v2", Zeroizing::new([99u8; KEY_LEN]));
        AesGcmEnvelopeCrypto::new(Arc::new(ks))
    }

    #[test]
    fn test_encrypt_decrypt_roundtrip_succeeds() {
        let crypto = test_crypto();
        let secret = br#"{"api_key":"sk-super-secret-value-123456"}"#;
        let env = crypto.encrypt("dev-athlete-001", "gemini", secret).unwrap();

        assert_eq!(env.aad_version, 1);
        assert_eq!(env.kek_id, "kek-v1");
        let plaintext = crypto.decrypt("dev-athlete-001", "gemini", &env).unwrap();
        assert_eq!(plaintext.as_slice(), secret);
    }

    #[test]
    fn test_decrypt_fails_on_wrong_uid_provider_kek_or_tampered_ciphertext() {
        let crypto = test_crypto();
        let env = crypto
            .encrypt(
                "user-a",
                "garmin_personal_api",
                br#"{"api_key":"token-12345678"}"#,
            )
            .unwrap();

        assert_eq!(
            crypto
                .decrypt("user-b", "garmin_personal_api", &env)
                .unwrap_err(),
            CryptoError::DecryptFailed
        );
        assert_eq!(
            crypto.decrypt("user-a", "gemini", &env).unwrap_err(),
            CryptoError::DecryptFailed
        );

        let mut wrong_kek = env.clone();
        wrong_kek.kek_id = "kek-v2".to_owned();
        assert_eq!(
            crypto
                .decrypt("user-a", "garmin_personal_api", &wrong_kek)
                .unwrap_err(),
            CryptoError::DecryptFailed
        );

        let mut tampered = env;
        let mut bytes = BASE64_STANDARD.decode(&tampered.ciphertext_b64).unwrap();
        bytes[0] ^= 0x01;
        tampered.ciphertext_b64 = BASE64_STANDARD.encode(bytes);
        assert_eq!(
            crypto
                .decrypt("user-a", "garmin_personal_api", &tampered)
                .unwrap_err(),
            CryptoError::DecryptFailed
        );
    }

    #[test]
    fn test_in_memory_key_source_debug_never_leaks_bytes() {
        let ks = InMemoryKeySource::single("kek-v1", Zeroizing::new([0xAAu8; KEY_LEN]));
        let dbg = format!("{ks:?}");
        assert!(!dbg.contains("170"));
        assert!(!dbg.contains("aa"));
    }
}
