use std::future::Future;
use std::time::Duration;

use tokio::select;
use tokio::time::sleep;
use tokio_util::sync::CancellationToken;

use domain::error::ingress::PlatformError;

pub(crate) async fn run_with_reconnect<F, Fut>(
    label: &str,
    initial_delay: Duration,
    max_delay: Duration,
    shutdown: &CancellationToken,
    mut consume: F,
) -> Result<(), PlatformError>
where
    F: FnMut(CancellationToken) -> Fut,
    Fut: Future<Output = Result<(), PlatformError>> + Send,
{
    let mut delay = initial_delay;
    loop {
        if shutdown.is_cancelled() {
            return Ok(());
        }
        select! {
            biased;
            _ = shutdown.cancelled() => return Ok(()),
            outcome = consume(shutdown.clone()) => {
                match outcome {
                    Ok(()) | Err(PlatformError::Cancelled) => return Ok(()),
                    Err(e) if e.is_retryable() => {
                        tracing::warn!("{label} stopped: {e}; reconnecting in {delay:?}");
                        select! {
                            biased;
                            _ = shutdown.cancelled() => return Ok(()),
                            _ = sleep(delay) => {},
                        }
                        delay = (delay * 2).min(max_delay);
                    }
                    Err(e) => return Err(e),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[tokio::test]
    async fn cancelled_ends_loop() {
        let shutdown = CancellationToken::new();
        let calls = AtomicUsize::new(0);
        let result = run_with_reconnect(
            "test",
            Duration::ZERO,
            Duration::ZERO,
            &shutdown,
            |_token| {
                calls.fetch_add(1, Ordering::Relaxed);
                async { Err(PlatformError::Cancelled) }
            },
        )
        .await;
        assert!(result.is_ok());
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }

    #[tokio::test]
    async fn shutdown_stops_reconnect_after_failure() {
        let shutdown = CancellationToken::new();
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_for_closure = Arc::clone(&calls);
        let shutdown_for_closure = shutdown.clone();
        let result = run_with_reconnect(
            "test",
            Duration::ZERO,
            Duration::ZERO,
            &shutdown,
            |_token| {
                let n = calls_for_closure.fetch_add(1, Ordering::Relaxed);
                let shutdown = shutdown_for_closure.clone();
                async move {
                    if n == 1 {
                        shutdown.cancel();
                    }
                    Err(PlatformError::Disconnected)
                }
            },
        )
        .await;
        assert!(result.is_ok());
        assert_eq!(calls.load(Ordering::Relaxed), 2);
    }

    #[tokio::test]
    async fn terminal_auth_ends_loop_without_retry() {
        let shutdown = CancellationToken::new();
        let calls = AtomicUsize::new(0);
        let result = run_with_reconnect(
            "test",
            Duration::ZERO,
            Duration::ZERO,
            &shutdown,
            |_token| {
                calls.fetch_add(1, Ordering::Relaxed);
                async { Err(PlatformError::Auth("expired".into())) }
            },
        )
        .await;
        assert!(matches!(result, Err(PlatformError::Auth(_))));
        assert_eq!(calls.load(Ordering::Relaxed), 1);
    }

    #[tokio::test]
    async fn transient_auth_retries_until_success() {
        let shutdown = CancellationToken::new();
        let calls = AtomicUsize::new(0);
        let result = run_with_reconnect(
            "test",
            Duration::ZERO,
            Duration::ZERO,
            &shutdown,
            |_token| {
                let n = calls.fetch_add(1, Ordering::Relaxed);
                async move {
                    if n == 0 {
                        Err(PlatformError::AuthTransient("timeout".into()))
                    } else {
                        Ok(())
                    }
                }
            },
        )
        .await;
        assert!(result.is_ok());
        assert_eq!(calls.load(Ordering::Relaxed), 2);
    }
}
