use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::{Datelike, Local};
use mellowlight_core_types::{CoreError, CoreResult, ModelRateLimitConfig};

const MINUTE_WINDOW_MS: i64 = 60_000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RateLimitUsageSnapshot {
    pub minute_requests: u32,
    pub minute_tokens: u32,
    pub daily_requests: u32,
    pub in_cooldown: bool,
}

#[derive(Debug)]
struct RateLimiterState {
    rpm_limit: u32,
    tpm_limit: u32,
    rpd_limit: u32,
    minute_entries: VecDeque<(i64, u32)>,
    day_key: i32,
    daily_requests: u32,
    cooldown_until_ms: Option<i64>,
}

impl RateLimiterState {
    fn current_day_key() -> i32 {
        Local::now().date_naive().num_days_from_ce()
    }

    fn now_ms() -> i64 {
        chrono::Utc::now().timestamp_millis()
    }

    fn prune(&mut self, now_ms: i64, day_key: i32) {
        let cutoff = now_ms - MINUTE_WINDOW_MS;
        while let Some(&(ts, _)) = self.minute_entries.front() {
            if ts <= cutoff {
                self.minute_entries.pop_front();
            } else {
                break;
            }
        }
        if self.day_key != day_key {
            self.day_key = day_key;
            self.daily_requests = 0;
        }
        if let Some(until) = self.cooldown_until_ms {
            if now_ms >= until {
                self.cooldown_until_ms = None;
            }
        }
    }

    fn minute_tokens_sum(&self) -> u64 {
        self.minute_entries.iter().map(|&(_, t)| t as u64).sum()
    }
}

#[derive(Clone)]
pub struct RateLimiter {
    state: Arc<Mutex<RateLimiterState>>,
}

impl RateLimiter {
    pub fn new(rpm_limit: u32, tpm_limit: u32) -> Self {
        Self::with_limits(rpm_limit, tpm_limit, 0)
    }

    pub fn with_limits(rpm_limit: u32, tpm_limit: u32, rpd_limit: u32) -> Self {
        Self {
            state: Arc::new(Mutex::new(RateLimiterState {
                rpm_limit,
                tpm_limit,
                rpd_limit,
                minute_entries: VecDeque::new(),
                day_key: RateLimiterState::current_day_key(),
                daily_requests: 0,
                cooldown_until_ms: None,
            })),
        }
    }

    pub fn update_limits(&self, rpm_limit: u32, tpm_limit: u32, rpd_limit: u32) {
        if let Ok(mut guard) = self.state.lock() {
            guard.rpm_limit = rpm_limit;
            guard.tpm_limit = tpm_limit;
            guard.rpd_limit = rpd_limit;
        }
    }

    pub fn try_acquire(&self, estimated_tokens: u32) -> CoreResult<()> {
        self.try_acquire_at(
            RateLimiterState::now_ms(),
            RateLimiterState::current_day_key(),
            estimated_tokens,
        )
    }

    pub fn try_acquire_at(
        &self,
        now_ms: i64,
        day_key: i32,
        estimated_tokens: u32,
    ) -> CoreResult<()> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| CoreError::Internal("rate limiter lock poisoned".to_string()))?;

        guard.prune(now_ms, day_key);

        if let Some(until) = guard.cooldown_until_ms {
            if now_ms < until {
                return Err(CoreError::RateLimited(
                    "upstream 429 cooldown active".to_string(),
                ));
            }
        }

        if guard.rpm_limit > 0 && guard.minute_entries.len() >= guard.rpm_limit as usize {
            return Err(CoreError::RateLimited(format!(
                "RPM limit reached ({}/{})",
                guard.minute_entries.len(),
                guard.rpm_limit
            )));
        }

        let requested = estimated_tokens.max(1);
        let recorded_tokens = if guard.tpm_limit > 0 {
            let current_tokens = guard.minute_tokens_sum();
            if current_tokens == 0 {
                // Allow at least one oversized request when the minute window is empty
                requested.min(guard.tpm_limit)
            } else if current_tokens + requested as u64 > guard.tpm_limit as u64 {
                return Err(CoreError::RateLimited(format!(
                    "TPM limit reached ({}+{} > {})",
                    current_tokens, requested, guard.tpm_limit
                )));
            } else {
                requested
            }
        } else {
            requested
        };

        if guard.rpd_limit > 0 && guard.daily_requests >= guard.rpd_limit {
            return Err(CoreError::RateLimited(format!(
                "RPD daily limit reached ({}/{})",
                guard.daily_requests, guard.rpd_limit
            )));
        }

        guard.minute_entries.push_back((now_ms, recorded_tokens));
        guard.daily_requests = guard.daily_requests.saturating_add(1);
        Ok(())
    }

    pub fn record_upstream_rate_limit(&self, cooldown_ms: i64) {
        self.record_upstream_rate_limit_at(RateLimiterState::now_ms(), cooldown_ms);
    }

    pub fn record_upstream_rate_limit_at(&self, now_ms: i64, cooldown_ms: i64) {
        if let Ok(mut guard) = self.state.lock() {
            let until = now_ms.saturating_add(cooldown_ms.max(1_000));
            guard.cooldown_until_ms = Some(
                guard
                    .cooldown_until_ms
                    .map_or(until, |prev| prev.max(until)),
            );
        }
    }

    pub async fn acquire(&self, estimated_tokens: u32) -> CoreResult<()> {
        loop {
            match self.try_acquire(estimated_tokens) {
                Ok(()) => return Ok(()),
                Err(CoreError::RateLimited(msg)) if msg.contains("RPD") => {
                    return Err(CoreError::RateLimited(msg));
                }
                Err(CoreError::RateLimited(_)) => {
                    tokio::time::sleep(Duration::from_millis(250)).await;
                }
                Err(other) => return Err(other),
            }
        }
    }

    pub fn usage_snapshot(&self) -> RateLimitUsageSnapshot {
        self.usage_snapshot_at(
            RateLimiterState::now_ms(),
            RateLimiterState::current_day_key(),
        )
    }

    pub fn usage_snapshot_at(&self, now_ms: i64, day_key: i32) -> RateLimitUsageSnapshot {
        let Ok(mut guard) = self.state.lock() else {
            return RateLimitUsageSnapshot::default();
        };
        guard.prune(now_ms, day_key);
        RateLimitUsageSnapshot {
            minute_requests: guard.minute_entries.len() as u32,
            minute_tokens: guard.minute_tokens_sum().min(u32::MAX as u64) as u32,
            daily_requests: guard.daily_requests,
            in_cooldown: guard
                .cooldown_until_ms
                .is_some_and(|until| now_ms < until),
        }
    }
}

#[derive(Clone, Default)]
pub struct RateLimiterRegistry {
    limiters: Arc<Mutex<HashMap<String, RateLimiter>>>,
}

impl RateLimiterRegistry {
    pub fn new() -> Self {
        Self {
            limiters: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn key(provider_id: &str, model_id: &str) -> String {
        format!("{provider_id}::{model_id}")
    }

    pub fn get_or_create(
        &self,
        provider_id: &str,
        model_id: &str,
        limits: ModelRateLimitConfig,
    ) -> RateLimiter {
        let key = Self::key(provider_id, model_id);
        let mut guard = self
            .limiters
            .lock()
            .expect("rate limiter registry lock poisoned");
        if let Some(existing) = guard.get(&key) {
            existing.update_limits(limits.rpm_limit, limits.tpm_limit, limits.rpd_limit);
            existing.clone()
        } else {
            let limiter =
                RateLimiter::with_limits(limits.rpm_limit, limits.tpm_limit, limits.rpd_limit);
            guard.insert(key, limiter.clone());
            limiter
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn enforces_rpm_tpm_and_rpd_with_sliding_window_and_day_rollover() {
        let limiter = RateLimiter::with_limits(3, 100, 2);
        let day1 = 739_500;
        let t0 = 1_000_000;

        assert!(limiter.try_acquire_at(t0, day1, 40).is_ok());
        assert!(limiter.try_acquire_at(t0 + 1_000, day1, 40).is_ok());
        // 3rd request on day1 hits RPD = 2
        let err = limiter.try_acquire_at(t0 + 2_000, day1, 10).unwrap_err();
        assert!(matches!(err, CoreError::RateLimited(_)));
        assert!(err.to_string().contains("RPD"));

        // Day rollover resets daily_requests while minute window still clears after 60s
        let day2 = day1 + 1;
        let t_next_day = t0 + 120_000;
        assert!(limiter.try_acquire_at(t_next_day, day2, 40).is_ok());
        assert!(limiter.try_acquire_at(t_next_day + 100, day2, 40).is_ok());

        // Unlimited (0) bypasses RPD/TPM/RPM checks
        let unlimited = RateLimiter::with_limits(0, 0, 0);
        for i in 0..10 {
            assert!(unlimited.try_acquire_at(t0 + i * 10, day1, 50_000).is_ok());
        }
    }

    #[test]
    fn upstream_429_cooldown_blocks_until_expiry() {
        let limiter = RateLimiter::with_limits(60, 100_000, 0);
        let t0 = 5_000_000;
        let day = 739_500;
        limiter.record_upstream_rate_limit_at(t0, 30_000);
        assert!(limiter.try_acquire_at(t0 + 5_000, day, 100).is_err());
        assert!(limiter.try_acquire_at(t0 + 30_001, day, 100).is_ok());
    }
}
