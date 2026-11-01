//! Retry is the kernel's, and it is charged to the turn.
//!
//! Provider code never sleeps: it classifies with
//! [`ProviderError::is_retryable`](orrery_provider::ProviderError::is_retryable)
//! and the kernel decides whether to spend more budget. That division is what
//! makes a budget mean anything — three providers each backing off privately
//! would produce a turn that took a minute and reported nothing about why.
//!
//! So the backoff happens here, the time it takes counts against the turn's wall
//! clock (it is measured from one `Instant`, and sleeping does not stop it), and
//! every attempt is audited.

use std::time::Duration;

use orrery_provider::ProviderError;

/// How many times, and how long between.
///
/// The defaults below are what a configuration that says nothing gets.
/// `[retry] maxAttempts / baseMs / maxMs / jitter`, under a profile or bare,
/// overrides them — read by `orrery_harness::kernel_config` and handed over as
/// `KernelConfig::retry`.
///
/// Per **provider** rather than per profile is still open (plan 10's open
/// question 1): a `RetryPolicy` is one value on the kernel, and a provider that
/// wants its own would need the kernel to hold a map keyed by provider id.
/// Nothing asks for that yet, and the single value is enforced in one place,
/// which was the point of putting it here rather than in each provider.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct RetryPolicy {
    /// How many attempts in total, the first one included. One means no retry.
    pub max_attempts: u32,
    /// The first backoff.
    pub base_ms: u64,
    /// The longest backoff, however many doublings it takes.
    pub max_ms: u64,
    /// Whether to spread the backoff, so a hundred sessions rate-limited at
    /// once do not come back in lockstep.
    pub jitter: bool,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 3,
            base_ms: 250,
            max_ms: 8_000,
            jitter: true,
        }
    }
}

impl RetryPolicy {
    /// Never retry. For a test that wants the failure now.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            max_attempts: 1,
            base_ms: 0,
            max_ms: 0,
            jitter: false,
        }
    }

    /// Whether another attempt is allowed after this many have been made.
    #[must_use]
    pub const fn may_retry(&self, attempts_made: u32) -> bool {
        attempts_made < self.max_attempts
    }

    /// How long to wait before attempt number `attempt` (one-based, so the
    /// first retry is attempt 2).
    ///
    /// A provider that said `Retry-After` is obeyed rather than doubled past:
    /// it knows when it will serve us and we do not.
    #[must_use]
    pub fn backoff(&self, attempt: u32, error: &ProviderError) -> Duration {
        if let ProviderError::RateLimited {
            retry_after_ms: Some(ms),
        } = error
        {
            return Duration::from_millis((*ms).min(self.max_ms.max(*ms)));
        }
        let doublings = attempt.saturating_sub(1).min(16);
        let plain = self
            .base_ms
            .saturating_mul(1u64 << doublings)
            .min(self.max_ms);
        Duration::from_millis(if self.jitter { jitter(plain) } else { plain })
    }
}

/// The longest a provider's own "retry after" is waited out inside a turn.
/// Past it — a quota that resets in an hour — the run stops at once and
/// says when to try again, rather than sitting silent (decision 0029 §1).
pub const LONGEST_WAIT_MS: u64 = 60_000;

impl RetryPolicy {
    /// Whether a wait is one to sit out, or one to stop and report.
    #[must_use]
    pub fn too_long(&self, wait: Duration) -> bool {
        wait.as_millis() > u128::from(LONGEST_WAIT_MS.max(self.max_ms))
    }

    /// What a run that gave up says (decision 0029 §1). A rate limit names
    /// the provider, the retries and the wait —
    /// `rate-limited by gemini · retried 2× · try again in 40s`; anything
    /// else says what failed and how many attempts it took.
    #[must_use]
    pub fn gave_up(&self, provider: &str, attempts: u32, error: &ProviderError) -> String {
        match error {
            ProviderError::RateLimited { retry_after_ms } => {
                let plain = self
                    .base_ms
                    .saturating_mul(1u64 << attempts.min(16))
                    .min(self.max_ms);
                let wait_ms = retry_after_ms.unwrap_or(plain);
                let secs = wait_ms.div_ceil(1_000).max(1);
                let wait = if secs >= 120 {
                    format!("{}m", secs.div_ceil(60))
                } else {
                    format!("{secs}s")
                };
                format!(
                    "rate-limited by {provider} · retried {}× · try again in {wait}",
                    attempts.saturating_sub(1)
                )
            }
            other => format!("{other} (after {attempts} attempt(s))"),
        }
    }
}

/// Full jitter, from the clock rather than from a random-number dependency.
///
/// The requirement is "two sessions do not come back in the same millisecond",
/// not unpredictability, so the low bits of the wall clock are enough and cost
/// nothing on the dependency graph.
fn jitter(ms: u64) -> u64 {
    if ms == 0 {
        return 0;
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos() as u64);
    // Between half and all of it: still backing off, never longer than asked.
    let half = ms / 2;
    half + (nanos % (ms - half).max(1))
}

#[cfg(test)]
mod tests {
    use super::RetryPolicy;
    use orrery_provider::ProviderError;

    #[test]
    fn backoff_doubles_and_is_capped() {
        let policy = RetryPolicy {
            max_attempts: 6,
            base_ms: 100,
            max_ms: 400,
            jitter: false,
        };
        let e = ProviderError::ServerError { status: 503 };
        assert_eq!(policy.backoff(1, &e).as_millis(), 100);
        assert_eq!(policy.backoff(2, &e).as_millis(), 200);
        assert_eq!(policy.backoff(3, &e).as_millis(), 400);
        assert_eq!(policy.backoff(4, &e).as_millis(), 400, "capped");
    }

    #[test]
    fn retry_after_is_obeyed() {
        let policy = RetryPolicy::default();
        let waited = policy.backoff(
            1,
            &ProviderError::RateLimited {
                retry_after_ms: Some(1_200),
            },
        );
        assert_eq!(waited.as_millis(), 1_200);
    }

    #[test]
    fn a_rate_limit_that_ends_the_run_names_the_provider_and_the_wait() {
        let policy = RetryPolicy {
            max_attempts: 3,
            base_ms: 250,
            max_ms: 8_000,
            jitter: true,
        };
        let said = policy.gave_up(
            "gemini",
            3,
            &ProviderError::RateLimited {
                retry_after_ms: Some(40_000),
            },
        );
        assert_eq!(
            said,
            "rate-limited by gemini · retried 2× · try again in 40s"
        );
        let said = policy.gave_up(
            "gemini",
            1,
            &ProviderError::RateLimited {
                retry_after_ms: Some(3_600_000),
            },
        );
        assert_eq!(
            said,
            "rate-limited by gemini · retried 0× · try again in 60m"
        );
        let said = policy.gave_up(
            "fixture",
            2,
            &ProviderError::RateLimited {
                retry_after_ms: None,
            },
        );
        assert!(said.ends_with("try again in 1s"), "{said}");
        assert!(policy.too_long(std::time::Duration::from_secs(3_600)));
        assert!(!policy.too_long(std::time::Duration::from_secs(40)));
        let other = policy.gave_up("gemini", 1, &ProviderError::Auth("no key".into()));
        assert!(other.contains("1 attempt"), "{other}");
    }

    #[test]
    fn jitter_never_exceeds_the_plain_backoff() {
        let policy = RetryPolicy {
            max_attempts: 3,
            base_ms: 1_000,
            max_ms: 1_000,
            jitter: true,
        };
        let e = ProviderError::Timeout { elapsed_ms: 1 };
        for _ in 0..50 {
            let ms = policy.backoff(1, &e).as_millis() as u64;
            assert!((500..=1_000).contains(&ms), "jittered to {ms}ms");
        }
    }
}
