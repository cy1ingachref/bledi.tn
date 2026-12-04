use std::sync::OnceLock;

use async_trait::async_trait;
use bledi_application::ports::{PasswordHasher, Result};
use bledi_application::AppError;

/// bcrypt on the blocking pool: one check costs tens of milliseconds of CPU, which would
/// otherwise stall every request sharing the runtime thread.
pub struct BcryptPasswordHasher;

/// Checked when the email is unknown, so that path costs as much as a wrong password.
fn dummy_hash() -> &'static str {
    static DUMMY: OnceLock<String> = OnceLock::new();
    DUMMY.get_or_init(|| {
        bcrypt::hash("timing-equalisation-placeholder", bcrypt::DEFAULT_COST)
            .expect("bcrypt can hash a constant")
    })
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(AppError::internal)
}

#[async_trait]
impl PasswordHasher for BcryptPasswordHasher {
    async fn hash(&self, password: &str) -> Result<String> {
        let password = password.to_owned();
        blocking(move || bcrypt::hash(password, bcrypt::DEFAULT_COST))
            .await?
            .map_err(AppError::internal)
    }

    async fn verify(&self, password: &str, hash: Option<&str>) -> Result<bool> {
        let password = password.to_owned();
        let (hash, known) = match hash {
            Some(hash) => (hash.to_owned(), true),
            None => (dummy_hash().to_owned(), false),
        };
        let matches = blocking(move || match bcrypt::verify(password, &hash) {
            Ok(matches) => matches,
            // A malformed hash or an invalid cost is an error, not a wrong
            // password. Keep the same false result but make it diagnosable.
            Err(e) => {
                tracing::warn!(error = %e, "bcrypt verify failed");
                false
            }
        })
        .await?;
        Ok(known && matches)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Generated with bcrypt 0.15.1 (pre-0.19) at cost 12 for "test123456".
    // Keeps verification of already-stored $2b$ hashes covered by a real vector.
    const OLD_HASH: &str = "$2b$12$4A6wtldnnZwEN46QUq.zYe/rCK9nyIv4P5.SR7hELhgbqCuR4niKC";

    #[tokio::test]
    async fn verifies_a_pre_019_hash_and_rejects_a_wrong_password() {
        let hasher = BcryptPasswordHasher;
        assert!(hasher.verify("test123456", Some(OLD_HASH)).await.unwrap());
        assert!(!hasher
            .verify("wrong-password", Some(OLD_HASH))
            .await
            .unwrap());
    }

    #[tokio::test]
    async fn over_72_byte_password_documents_truncation() {
        let prefix = "x".repeat(72);
        let long = format!("{}SUFFIX", prefix);
        let hasher = BcryptPasswordHasher;
        let hash = hasher.hash(&long).await.unwrap();
        // The default API still truncates at 72 bytes: the suffix is ignored.
        assert!(hasher.verify(&prefix, Some(&hash)).await.unwrap());
        // The 0.16+ non-truncating API rejects the same input explicitly.
        assert!(matches!(
            bcrypt::non_truncating_verify(&long, &hash),
            Err(bcrypt::BcryptError::Truncation(n)) if n > 72
        ));
    }

    #[tokio::test]
    async fn verifies_its_own_hashes_only() {
        let hasher = BcryptPasswordHasher;
        let hash = hasher.hash("test123456").await.unwrap();
        assert!(hasher.verify("test123456", Some(&hash)).await.unwrap());
        assert!(!hasher.verify("wrong", Some(&hash)).await.unwrap());
        assert!(!hasher
            .verify("test123456", Some("not-a-hash"))
            .await
            .unwrap());
        assert!(!hasher
            .verify("timing-equalisation-placeholder", None)
            .await
            .unwrap());
    }
}
