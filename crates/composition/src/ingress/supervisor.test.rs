use std::collections::HashMap;
use std::future::pending;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use tokio::sync::{Barrier, mpsc};
use tokio::task::{AbortHandle, JoinHandle};
use tokio::time::{sleep, timeout};
use tokio_util::sync::CancellationToken;

use crate::ingress::platform::EventSink;
use crate::ingress::supervisor::IngressSupervisor;
use crate::platform::PlatformCredentialService;
use model::error::RepositoryError;
use model::event::PlatformEvent;
use model::platform::{PlatformCredentialRepository, PlatformId};
use storage_inmemory::inmemory_platform_credential::InMemoryPlatformCredentialRepository;

type TestRepo = InMemoryPlatformCredentialRepository;

fn test_service() -> Arc<PlatformCredentialService<TestRepo>> {
    Arc::new(PlatformCredentialService::new(Arc::new(
        InMemoryPlatformCredentialRepository::new(),
    )))
}

fn test_sink() -> EventSink {
    let (sink, _rx) = mpsc::channel::<PlatformEvent>(16);
    sink
}

struct Stub {
    spawns: Arc<Mutex<Vec<PlatformId>>>,
    handles: Arc<Mutex<Vec<AbortHandle>>>,
}

impl Stub {
    fn new() -> Self {
        Self {
            spawns: Arc::new(Mutex::new(Vec::new())),
            handles: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn factory<C>(
        &self,
    ) -> impl Fn(
        PlatformId,
        Arc<PlatformCredentialService<C>>,
        EventSink,
        CancellationToken,
    ) -> Option<JoinHandle<()>>
    + Send
    + Sync
    + 'static
    where
        C: PlatformCredentialRepository,
    {
        let spawns = Arc::clone(&self.spawns);
        let handles = Arc::clone(&self.handles);
        move |platform, _credentials, _sink, token| {
            spawns.lock().unwrap().push(platform);
            let handle = tokio::spawn(async move {
                token.cancelled().await;
            });
            let abort = handle.abort_handle();
            handles.lock().unwrap().push(abort);
            Some(handle)
        }
    }
}

async fn wait_for_finished(expected_finished: usize, handles: &Mutex<Vec<AbortHandle>>) {
    for _ in 0..100 {
        let finished = handles
            .lock()
            .unwrap()
            .iter()
            .filter(|h| h.is_finished())
            .count();
        if finished == expected_finished {
            return;
        }
        sleep(Duration::from_millis(10)).await;
    }
    let finished = handles
        .lock()
        .unwrap()
        .iter()
        .filter(|h| h.is_finished())
        .count();
    assert_eq!(
        finished, expected_finished,
        "expected {expected_finished} aborted tasks"
    );
}

async fn wait_for_spawns(expected: usize, spawns: &Mutex<Vec<PlatformId>>) {
    for _ in 0..100 {
        if spawns.lock().unwrap().len() == expected {
            return;
        }
        sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(
        spawns.lock().unwrap().len(),
        expected,
        "unexpected number of spawns"
    );
}

#[tokio::test]
async fn reconcile_starts_on_new_credential() {
    let credentials = test_service();
    let supervisor =
        IngressSupervisor::new(credentials.clone(), test_sink(), &[PlatformId::TWITCH]);
    let stub = Stub::new();
    let factory = stub.factory();
    let mut running = HashMap::new();

    supervisor
        .reconcile(&factory, &CancellationToken::new(), &mut running)
        .await;
    assert!(running.is_empty());

    credentials
        .save_credential(PlatformId::TWITCH, "tok-1")
        .await
        .unwrap();
    supervisor
        .reconcile(&factory, &CancellationToken::new(), &mut running)
        .await;

    assert_eq!(
        stub.spawns.lock().unwrap().as_slice(),
        &[PlatformId::TWITCH]
    );
    assert!(running.contains_key(&PlatformId::TWITCH));
}

#[tokio::test]
async fn reconcile_restarts_on_replaced_credential() {
    let credentials = test_service();
    let supervisor =
        IngressSupervisor::new(credentials.clone(), test_sink(), &[PlatformId::TWITCH]);
    let stub = Stub::new();
    let factory = stub.factory();
    let mut running = HashMap::new();

    credentials
        .save_credential(PlatformId::TWITCH, "tok-1")
        .await
        .unwrap();
    supervisor
        .reconcile(&factory, &CancellationToken::new(), &mut running)
        .await;
    assert_eq!(stub.handles.lock().unwrap().len(), 1);

    credentials
        .save_credential(PlatformId::TWITCH, "tok-2")
        .await
        .unwrap();
    supervisor
        .reconcile(&factory, &CancellationToken::new(), &mut running)
        .await;

    assert_eq!(
        stub.spawns.lock().unwrap().len(),
        2,
        "replacing credentials must spawn a fresh ingress"
    );
    assert!(running.contains_key(&PlatformId::TWITCH));
    wait_for_finished(1, &stub.handles).await;
}

#[tokio::test]
async fn reconcile_stops_on_revoked_credential() {
    let credentials = test_service();
    let supervisor =
        IngressSupervisor::new(credentials.clone(), test_sink(), &[PlatformId::TWITCH]);
    let stub = Stub::new();
    let factory = stub.factory();
    let mut running = HashMap::new();

    credentials
        .save_credential(PlatformId::TWITCH, "tok-1")
        .await
        .unwrap();
    supervisor
        .reconcile(&factory, &CancellationToken::new(), &mut running)
        .await;
    assert_eq!(stub.handles.lock().unwrap().len(), 1);

    credentials
        .clear_credential(PlatformId::TWITCH)
        .await
        .unwrap();
    supervisor
        .reconcile(&factory, &CancellationToken::new(), &mut running)
        .await;

    assert!(
        running.is_empty(),
        "revoked credentials must stop the ingress"
    );
    assert_eq!(
        stub.spawns.lock().unwrap().len(),
        1,
        "stopping must not spawn again"
    );
    wait_for_finished(1, &stub.handles).await;
}

#[tokio::test]
async fn reconcile_ignores_unconfigured_platform() {
    let credentials = test_service();
    let supervisor =
        IngressSupervisor::new(credentials.clone(), test_sink(), &[PlatformId::YOUTUBE]);
    let stub = Stub::new();
    let factory = stub.factory();
    let mut running = HashMap::new();

    let supervisor2 = IngressSupervisor::new(
        credentials.clone(),
        test_sink(),
        &[PlatformId::VK_VIDEO_LIVE],
    );
    let stub2 = Stub::new();
    let factory2 = stub2.factory();
    let mut running2 = HashMap::new();

    credentials
        .save_credential(PlatformId::TWITCH, "tok-1")
        .await
        .unwrap();
    supervisor
        .reconcile(&factory, &CancellationToken::new(), &mut running)
        .await;
    supervisor2
        .reconcile(&factory2, &CancellationToken::new(), &mut running2)
        .await;

    assert!(
        running.is_empty(),
        "youtube without credentials must not start"
    );
    assert!(
        running2.is_empty(),
        "vkv without credentials must not start"
    );
    assert!(stub.spawns.lock().unwrap().is_empty());
    assert!(stub2.spawns.lock().unwrap().is_empty());
}

#[tokio::test]
async fn run_loop_drives_start_stop_rotation() {
    let credentials = test_service();
    let supervisor =
        IngressSupervisor::new(credentials.clone(), test_sink(), &[PlatformId::TWITCH]);
    let stub = Stub::new();
    let spawns = Arc::clone(&stub.spawns);
    let handles = Arc::clone(&stub.handles);

    let shutdown = CancellationToken::new();
    let task = tokio::spawn(supervisor.run(stub.factory(), shutdown));

    credentials
        .save_credential(PlatformId::TWITCH, "tok-1")
        .await
        .unwrap();
    wait_for_spawns(1, &spawns).await;

    credentials
        .save_rotated(PlatformId::TWITCH, "tok-rotated")
        .await
        .unwrap();
    sleep(Duration::from_millis(50)).await;
    assert_eq!(
        spawns.lock().unwrap().len(),
        1,
        "rotation must not restart the ingress"
    );
    assert_eq!(handles.lock().unwrap().len(), 1, "no restart on rotation");

    credentials
        .clear_credential(PlatformId::TWITCH)
        .await
        .unwrap();
    wait_for_finished(1, &handles).await;
    assert_eq!(spawns.lock().unwrap().len(), 1, "stop must not spawn");

    task.abort();
}

#[tokio::test]
async fn run_loop_startup_reconciles_existing_credentials() {
    let credentials = Arc::new(PlatformCredentialService::new(Arc::new(
        InMemoryPlatformCredentialRepository::seeded([(PlatformId::TWITCH, "tok-seeded")]),
    )));
    let supervisor =
        IngressSupervisor::new(credentials.clone(), test_sink(), &[PlatformId::TWITCH]);
    let stub = Stub::new();
    let spawns = Arc::clone(&stub.spawns);
    let handles = Arc::clone(&stub.handles);

    let shutdown = CancellationToken::new();
    let task = tokio::spawn(supervisor.run(stub.factory(), shutdown.clone()));

    wait_for_spawns(1, &spawns).await;

    credentials
        .clear_credential(PlatformId::TWITCH)
        .await
        .unwrap();
    wait_for_finished(1, &handles).await;

    shutdown.cancel();
    timeout(Duration::from_secs(2), task)
        .await
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn stop_ingress_aborts_task_that_ignores_cancellation() {
    let join = tokio::spawn(async {
        pending::<()>().await;
    });
    let ingress = super::RunningIngress {
        join,
        token: CancellationToken::new(),
    };

    let start = Instant::now();
    super::stop_ingress(PlatformId::TWITCH, ingress, Duration::from_millis(50)).await;

    assert!(
        start.elapsed() >= Duration::from_millis(50),
        "stop must wait out the grace period before aborting"
    );
}

struct ControlledRepo {
    inner: InMemoryPlatformCredentialRepository,
    load_barrier: Option<Arc<Barrier>>,
    fail_load: AtomicBool,
}

impl PlatformCredentialRepository for ControlledRepo {
    async fn load_credential(
        &self,
        platform: PlatformId,
    ) -> Result<Option<String>, RepositoryError> {
        if let Some(barrier) = &self.load_barrier {
            barrier.wait().await;
        }
        if self.fail_load.load(Ordering::SeqCst) {
            return Err(RepositoryError::Database("load failed".to_string()));
        }
        self.inner.load_credential(platform).await
    }

    async fn save_credential(
        &self,
        platform: PlatformId,
        credential: &str,
    ) -> Result<(), RepositoryError> {
        self.inner.save_credential(platform, credential).await
    }

    async fn clear_credential(&self, platform: PlatformId) -> Result<(), RepositoryError> {
        self.inner.clear_credential(platform).await
    }
}

fn controlled_service(repo: ControlledRepo) -> Arc<PlatformCredentialService<ControlledRepo>> {
    Arc::new(PlatformCredentialService::new(Arc::new(repo)))
}

impl ControlledRepo {
    fn new(load_barrier: Option<Arc<Barrier>>) -> Self {
        Self {
            inner: InMemoryPlatformCredentialRepository::new(),
            load_barrier,
            fail_load: AtomicBool::new(false),
        }
    }
}

#[tokio::test]
async fn reconcile_loads_platform_credentials_concurrently() {
    let credentials = controlled_service(ControlledRepo::new(Some(Arc::new(Barrier::new(2)))));
    credentials
        .save_credential(PlatformId::TWITCH, "tok-1")
        .await
        .unwrap();
    credentials
        .save_credential(PlatformId::VK_VIDEO_LIVE, "tok-2")
        .await
        .unwrap();
    let supervisor = IngressSupervisor::new(
        Arc::clone(&credentials),
        test_sink(),
        &[PlatformId::TWITCH, PlatformId::VK_VIDEO_LIVE],
    );
    let stub = Stub::new();
    let mut running = HashMap::new();

    timeout(
        Duration::from_secs(1),
        supervisor.reconcile(&stub.factory(), &CancellationToken::new(), &mut running),
    )
    .await
    .expect("credential loads must overlap");

    assert!(running.contains_key(&PlatformId::TWITCH));
    assert!(running.contains_key(&PlatformId::VK_VIDEO_LIVE));
}

#[tokio::test]
async fn reconcile_stops_revoked_platforms_concurrently() {
    let credentials = controlled_service(ControlledRepo::new(None));
    credentials
        .save_credential(PlatformId::TWITCH, "tok-1")
        .await
        .unwrap();
    credentials
        .save_credential(PlatformId::VK_VIDEO_LIVE, "tok-2")
        .await
        .unwrap();
    let supervisor = IngressSupervisor::new(
        Arc::clone(&credentials),
        test_sink(),
        &[PlatformId::TWITCH, PlatformId::VK_VIDEO_LIVE],
    );
    let spawns = Arc::new(Mutex::new(Vec::new()));
    let handles = Arc::new(Mutex::new(Vec::new()));
    let stop_barrier = Arc::new(Barrier::new(2));
    let spawns_for_factory = Arc::clone(&spawns);
    let handles_for_factory = Arc::clone(&handles);
    let barrier_for_factory = Arc::clone(&stop_barrier);
    let factory = move |platform: PlatformId,
                        _credentials: Arc<PlatformCredentialService<ControlledRepo>>,
                        _sink: EventSink,
                        token: CancellationToken| {
        spawns_for_factory.lock().unwrap().push(platform);
        let barrier = Arc::clone(&barrier_for_factory);
        let handle = tokio::spawn(async move {
            token.cancelled().await;
            barrier.wait().await;
        });
        handles_for_factory
            .lock()
            .unwrap()
            .push(handle.abort_handle());
        Some(handle)
    };
    let mut running = HashMap::new();
    supervisor
        .reconcile(&factory, &CancellationToken::new(), &mut running)
        .await;
    assert_eq!(running.len(), 2);

    credentials
        .clear_credential(PlatformId::TWITCH)
        .await
        .unwrap();
    credentials
        .clear_credential(PlatformId::VK_VIDEO_LIVE)
        .await
        .unwrap();
    timeout(
        Duration::from_secs(1),
        supervisor.reconcile(&factory, &CancellationToken::new(), &mut running),
    )
    .await
    .expect("ingress stops must overlap");

    assert!(running.is_empty());
    wait_for_finished(2, &handles).await;
}

#[tokio::test]
async fn credential_load_error_keeps_running_ingress() {
    let repository = Arc::new(ControlledRepo::new(None));
    let credentials = Arc::new(PlatformCredentialService::new(Arc::clone(&repository)));
    credentials
        .save_credential(PlatformId::TWITCH, "tok-1")
        .await
        .unwrap();
    let supervisor =
        IngressSupervisor::new(Arc::clone(&credentials), test_sink(), &[PlatformId::TWITCH]);
    let stub = Stub::new();
    let factory = stub.factory();
    let mut running = HashMap::new();
    supervisor
        .reconcile(&factory, &CancellationToken::new(), &mut running)
        .await;
    assert_eq!(stub.spawns.lock().unwrap().len(), 1);

    repository.fail_load.store(true, Ordering::SeqCst);
    supervisor
        .reconcile(&factory, &CancellationToken::new(), &mut running)
        .await;

    assert!(running.contains_key(&PlatformId::TWITCH));
    assert_eq!(stub.spawns.lock().unwrap().len(), 1);
}
