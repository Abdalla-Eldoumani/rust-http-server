use crate::error::Result;
use argon2::{
    password_hash::{phc::PasswordHash, PasswordHasher as _, PasswordVerifier},
    Argon2,
};
use std::sync::Arc;
use tokio::sync::Semaphore;

/// A hash takes about 20 MB and tens of milliseconds of one core. The rest wait their turn.
const HASHES_AT_ONCE: usize = 4;

#[derive(Clone)]
pub struct PasswordHasher {
    permits: Arc<Semaphore>,
    /// Checked when the account doesn't exist, so that case takes as long as a wrong password.
    decoy: Arc<str>,
}

impl PasswordHasher {
    pub fn new() -> Result<Self> {
        Ok(Self {
            permits: Arc::new(Semaphore::new(HASHES_AT_ONCE)),
            decoy: hash("no account has this password")?.into(),
        })
    }

    pub async fn hash(&self, password: String) -> Result<String> {
        self.run(move || hash(&password)).await
    }

    /// Without a stored hash it does the same work and answers no.
    pub async fn verify(&self, password: String, stored: Option<String>) -> Result<bool> {
        let exists = stored.is_some();
        let stored = stored.unwrap_or_else(|| self.decoy.to_string());
        let matches = self
            .run(move || {
                let stored = PasswordHash::new(&stored)?;
                Ok(Argon2::default()
                    .verify_password(password.as_bytes(), &stored)
                    .is_ok())
            })
            .await?;
        Ok(matches && exists)
    }

    async fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce() -> Result<T> + Send + 'static,
    ) -> Result<T> {
        let permit = self
            .permits
            .clone()
            .acquire_owned()
            .await
            .expect("the semaphore is never closed");
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            work()
        })
        .await?
    }
}

fn hash(password: &str) -> Result<String> {
    Ok(Argon2::default()
        .hash_password(password.as_bytes())?
        .to_string())
}
