use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use futures_util::future::join_all;
use tokio::task::JoinHandle;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

use crate::ingress::platform::EventSink;
use crate::platform::PlatformCredentialService;
use model::platform::{PlatformCredentialRepository, PlatformId};

const INGRESS_STOP_GRACE: Duration = Duration::from_secs(5);

#[derive(Clone, Copy)]
enum SpawnReason {
    Started,
    Restarted,
}

struct RunningIngress {
    join: JoinHandle<()>,
    token: CancellationToken,
}

async fn stop_ingress(platform: PlatformId, mut ingress: RunningIngress, grace: Duration) {
    ingress.token.cancel();
    if timeout(grace, &mut ingress.join).await.is_err() {
        tracing::warn!(?platform, "ingress graceful stop timed out; aborting");
        ingress.join.abort();
    }
}

#[non_exhaustive]
pub struct IngressSupervisor<C>
where
    C: PlatformCredentialRepository,
{
    credentials: Arc<PlatformCredentialService<C>>,
    sink: EventSink,
    platforms: &'static [PlatformId],
}

impl<C> IngressSupervisor<C>
where
    C: PlatformCredentialRepository,
{
    pub fn new(
        credentials: Arc<PlatformCredentialService<C>>,
        sink: EventSink,
        platforms: &'static [PlatformId],
    ) -> Self {
        Self {
            credentials,
            sink,
            platforms,
        }
    }

    /// Reconciles once at startup, then on every lifecycle signal.
    /// Cancelling `shutdown` stops the supervisor and every managed ingress.
    pub async fn run<F>(self, spawn: F, shutdown: CancellationToken)
    where
        F: Fn(
                PlatformId,
                Arc<PlatformCredentialService<C>>,
                EventSink,
                CancellationToken,
            ) -> Option<JoinHandle<()>>
            + Send
            + Sync
            + 'static,
    {
        let mut running: HashMap<PlatformId, RunningIngress> = HashMap::new();
        let mut lifecycle = self.credentials.subscribe_lifecycle();

        self.reconcile(&spawn, &shutdown, &mut running).await;

        loop {
            tokio::select! {
                _ = shutdown.cancelled() => break,
                changed = lifecycle.changed() => {
                    if changed.is_err() {
                        break;
                    }
                }
            }
            self.reconcile(&spawn, &shutdown, &mut running).await;
        }

        join_all(running.into_iter().map(|(platform, ingress)| async move {
            stop_ingress(platform, ingress, INGRESS_STOP_GRACE).await;
            tracing::info!(?platform, "ingress supervisor: stopped");
        }))
        .await;
    }

    async fn reconcile<F>(
        &self,
        spawn: &F,
        shutdown: &CancellationToken,
        running: &mut HashMap<PlatformId, RunningIngress>,
    ) where
        F: Fn(
                PlatformId,
                Arc<PlatformCredentialService<C>>,
                EventSink,
                CancellationToken,
            ) -> Option<JoinHandle<()>>
            + Send
            + Sync,
    {
        let loaded = join_all(self.platforms.iter().map(|&platform| async move {
            let result = self.credentials.load_credential(platform).await;
            (platform, result)
        }))
        .await;

        let mut to_stop = Vec::new();
        let mut to_start = Vec::new();
        for (platform, result) in loaded {
            let configured = match result {
                Ok(Some(credential)) if !credential.is_empty() => Some(true),
                Ok(_) => Some(false),
                Err(error) => {
                    tracing::warn!(
                        ?platform,
                        %error,
                        "ingress supervisor: credential load failed; keeping current state"
                    );
                    None
                }
            };
            let Some(configured) = configured else {
                continue;
            };
            let running = running.remove(&platform);
            if let Some(ingress) = running {
                to_stop.push((platform, ingress));
                if configured {
                    to_start.push((platform, SpawnReason::Restarted));
                }
            } else if configured {
                to_start.push((platform, SpawnReason::Started));
            }
        }

        join_all(to_stop.into_iter().map(|(platform, ingress)| async move {
            stop_ingress(platform, ingress, INGRESS_STOP_GRACE).await;
            tracing::info!(?platform, "ingress supervisor: stopped");
        }))
        .await;

        for (platform, reason) in to_start {
            let token = shutdown.child_token();
            if let Some(join) = spawn(
                platform,
                Arc::clone(&self.credentials),
                self.sink.clone(),
                token.clone(),
            ) {
                running.insert(platform, RunningIngress { join, token });
                match reason {
                    SpawnReason::Started => {
                        tracing::info!(?platform, "ingress supervisor: started");
                    }
                    SpawnReason::Restarted => {
                        tracing::info!(?platform, "ingress supervisor: restarted");
                    }
                }
            } else {
                match reason {
                    SpawnReason::Started => {
                        tracing::warn!(
                            ?platform,
                            "ingress supervisor: no factory for configured platform"
                        );
                    }
                    SpawnReason::Restarted => {
                        tracing::warn!(
                            ?platform,
                            "ingress supervisor: factory no longer returns an ingress"
                        );
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "supervisor.test.rs"]
mod tests;
