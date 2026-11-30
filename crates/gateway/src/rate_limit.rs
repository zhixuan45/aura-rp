use std::num::NonZeroU32;
use std::sync::Arc;

use mellowlight_core_types::{CoreError, CoreResult};
use governor::clock::DefaultClock;
use governor::state::{InMemoryState, NotKeyed};
use governor::{Quota, RateLimiter as GovLimiter};

type DirectLimiter = GovLimiter<NotKeyed, InMemoryState, DefaultClock>;

#[derive(Clone)]
pub struct RateLimiter {
    rpm: Option<Arc<DirectLimiter>>,
    tpm: Option<Arc<DirectLimiter>>,
    tpm_limit: u32,
}

impl RateLimiter {
    pub fn new(rpm_limit: u32, tpm_limit: u32) -> Self {
        let rpm = NonZeroU32::new(rpm_limit).map(|n| Arc::new(GovLimiter::direct(Quota::per_minute(n))));
        let tpm = NonZeroU32::new(tpm_limit).map(|n| Arc::new(GovLimiter::direct(Quota::per_minute(n))));
        Self {
            rpm,
            tpm,
            tpm_limit,
        }
    }

    pub fn try_acquire(&self, estimated_tokens: u32) -> CoreResult<()> {
        if let Some(rpm) = &self.rpm {
            rpm.check()
                .map_err(|_| CoreError::RateLimited("RPM token bucket exhausted".to_string()))?;
        }

        if let Some(tpm) = &self.tpm {
            let clamped = estimated_tokens.clamp(1, self.tpm_limit.max(1));
            if let Some(n) = NonZeroU32::new(clamped) {
                match tpm.check_n(n) {
                    Ok(Ok(())) => {}
                    Ok(Err(_)) | Err(_) => {
                        return Err(CoreError::RateLimited(
                            "TPM token bucket exhausted".to_string(),
                        ))
                    }
                }
            }
        }

        Ok(())
    }

    pub async fn acquire(&self, estimated_tokens: u32) -> CoreResult<()> {
        if let Some(rpm) = &self.rpm {
            rpm.until_ready().await;
        }

        if let Some(tpm) = &self.tpm {
            let clamped = estimated_tokens.clamp(1, self.tpm_limit.max(1));
            if let Some(n) = NonZeroU32::new(clamped) {
                tpm.until_n_ready(n)
                    .await
                    .map_err(|e| CoreError::RateLimited(e.to_string()))?;
            }
        }

        Ok(())
    }
}
