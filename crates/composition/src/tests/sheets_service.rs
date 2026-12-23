use chrono::NaiveDate;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use chrono::Utc;
use domain::sheets::client::{SheetRangeValues, SheetsClient};
use tokio::sync::{Barrier, Notify};
use tokio::time::timeout;

use crate::config::static_config::StaticConfig;
use crate::config::store::ConfigStore;
use crate::sheets::client::GoogleSheetsClient;
use domain::error::SheetsError;
use domain::orders::service::VipRecordFilter;
use domain::orders::service::{GameOrderService, MovieOrderService, VipService};
use domain::sheets::service::*;
use model::config::runtime::RuntimeConfig;
use model::orders::game::{GameOrder, NewGameOrder};
use model::orders::game::{GameOrderId, GameOrderKind, OrderSource};
use model::orders::status::OrderStatus;
use model::orders::vip::{NewVipRecord, VipRecord, VipStatus};
use model::orders::vip::{VipKind, VipRecordId};
use storage_inmemory::inmemory_config::InMemoryConfigRepository;
use storage_inmemory::inmemory_orders::{
    InMemoryGameOrderRepository, InMemoryMovieOrderRepository, InMemoryVipRecordRepository,
};

fn game(title: Option<&str>, customer: &str) -> NewGameOrder {
    NewGameOrder::new(
        title.map(str::to_string),
        customer.to_string(),
        None,
        GameOrderKind::Stream,
        OrderSource::Other,
        OrderStatus::Pending,
        None,
        None,
    )
}

fn test_service() -> SheetsService<
    GoogleSheetsClient,
    InMemoryGameOrderRepository,
    InMemoryMovieOrderRepository,
    InMemoryVipRecordRepository,
    ConfigStore<InMemoryConfigRepository>,
> {
    let config = Arc::new(ConfigStore::new(
        Arc::new(StaticConfig::test_config()),
        RuntimeConfig::test_runtime("test-key"),
        Arc::new(InMemoryConfigRepository::new()),
    ));
    SheetsService::new(
        None,
        Arc::new(GameOrderService::new(InMemoryGameOrderRepository::new())),
        Arc::new(MovieOrderService::new(InMemoryMovieOrderRepository::new())),
        Arc::new(VipService::new(InMemoryVipRecordRepository::new())),
        config,
    )
}

#[tokio::test]
async fn import_games_counts_skipped_duplicates() {
    let svc = test_service();
    svc.import_games(vec![game(Some("Test Game"), "user_one")])
        .await
        .unwrap();

    let count = svc
        .import_games(vec![
            game(Some("test game"), "USER_ONE"),
            game(Some("Test Game"), "user_three"),
            game(Some("TEST GAME"), "User_Three"),
            game(None, "user_four"),
            game(None, "user_four"),
        ])
        .await
        .unwrap();
    assert_eq!(count, ImportCount::new(2, 3));
}

#[tokio::test]
async fn import_vip_dedupes_by_customer_kind_and_date() {
    let svc = test_service();
    let date = NaiveDate::from_ymd_opt(2026, 10, 1).unwrap();
    let other_date = NaiveDate::from_ymd_opt(2026, 10, 2).unwrap();
    let record = |customer: &str, kind: VipKind, date: NaiveDate| {
        NewVipRecord::new(customer.to_string(), None, kind, date, None, None)
    };

    let first = svc
        .import_vip(vec![
            record("vip_user", VipKind::Vip, date),
            record("VIP_USER", VipKind::Vip, date),
            record("vip_user", VipKind::Unvip, date),
            record("vip_user", VipKind::Vip, other_date),
        ])
        .await
        .unwrap();
    assert_eq!(first, ImportCount::new(3, 1));

    let second = svc
        .import_vip(vec![record("VIP_USER", VipKind::Vip, date)])
        .await
        .unwrap();
    assert_eq!(second, ImportCount::new(0, 1));
}

#[tokio::test]
async fn import_vip_marks_expired_records_done() {
    let svc = test_service();
    let past = NaiveDate::from_ymd_opt(2020, 1, 1).unwrap();
    let record = NewVipRecord::new(
        "old".to_string(),
        None,
        VipKind::Vip,
        past,
        Some(past),
        None,
    );

    svc.import_vip(vec![record]).await.unwrap();

    let all = svc
        .vip_service
        .list(VipRecordFilter::default())
        .await
        .unwrap();
    assert_eq!(all[0].status, VipStatus::Done);
}

fn sample_game() -> GameOrder {
    let now = Utc::now();
    GameOrder::new(
        GameOrderId::new(7),
        Some("Test Game".to_string()),
        "user_one".to_string(),
        None,
        GameOrderKind::Playthrough,
        OrderSource::Roulette,
        OrderStatus::Completed,
        NaiveDate::from_ymd_opt(2026, 10, 2),
        None,
        now,
        now,
    )
}

#[test]
fn build_game_rows_renders_header_and_labels() {
    let rows = build_game_rows(&[sample_game()]);

    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0][0], "№");
    assert_eq!(rows[0][6], "Дата окончания");
    assert_eq!(
        rows[1],
        vec![
            "7",
            "Test Game",
            "user_one",
            "прохождение",
            "рулетка",
            "пройдена",
            "2026-10-02",
            "",
        ]
    );
}

#[test]
fn build_vip_rows_formats_dates_and_status() {
    let now = Utc::now();
    let record = VipRecord::new(
        VipRecordId::new(3),
        "vip_user".to_string(),
        None,
        VipKind::Unvip,
        NaiveDate::from_ymd_opt(2026, 10, 1).unwrap(),
        NaiveDate::from_ymd_opt(2026, 10, 8).unwrap(),
        VipStatus::Active,
        None,
        now,
        now,
    );

    let rows = build_vip_rows(&[record]);

    assert_eq!(rows[0][1], "Тип");
    assert_eq!(
        rows[1],
        vec![
            "3",
            "UnVIP",
            "vip_user",
            "2026-10-01",
            "2026-10-08",
            "активна",
            ""
        ]
    );
}

#[tokio::test]
async fn import_without_client_is_not_configured() {
    let svc = test_service();
    let err = svc.import("whatever").await.unwrap_err();
    assert!(matches!(err, SheetsError::NotConfigured));
}

struct ClearGate {
    armed: AtomicBool,
    started: Notify,
    release: Notify,
}

impl ClearGate {
    fn new() -> Self {
        Self {
            armed: AtomicBool::new(true),
            started: Notify::new(),
            release: Notify::new(),
        }
    }
}

#[derive(Default)]
struct FakeSheetsState {
    range_calls: Mutex<Vec<Vec<String>>>,
    events: Mutex<Vec<String>>,
    barrier: Option<Arc<Barrier>>,
    clear_gate: Option<Arc<ClearGate>>,
    fail_clear: Option<&'static str>,
}

struct FakeSheetsClient {
    state: Arc<FakeSheetsState>,
}

impl SheetsClient for FakeSheetsClient {
    async fn get_ranges(
        &self,
        _spreadsheet_id: &str,
        ranges: &[&str],
    ) -> Result<Vec<SheetRangeValues>, SheetsError> {
        self.state
            .range_calls
            .lock()
            .unwrap()
            .push(ranges.iter().map(|r| (*r).to_string()).collect());
        Ok(ranges
            .iter()
            .rev()
            .map(|range| SheetRangeValues::new((*range).to_string(), Vec::new()))
            .collect())
    }

    async fn clear_values(&self, _spreadsheet_id: &str, range: &str) -> Result<(), SheetsError> {
        if let Some(gate) = &self.state.clear_gate
            && gate.armed.swap(false, Ordering::SeqCst)
        {
            gate.started.notify_one();
            gate.release.notified().await;
        }
        if let Some(barrier) = &self.state.barrier {
            barrier.wait().await;
        }
        self.state
            .events
            .lock()
            .unwrap()
            .push(format!("clear:{range}"));
        if self.state.fail_clear == Some(range) {
            return Err(SheetsError::Api("clear failed".to_string()));
        }
        Ok(())
    }

    async fn update_values(
        &self,
        _spreadsheet_id: &str,
        range: &str,
        _values: Vec<Vec<String>>,
    ) -> Result<(), SheetsError> {
        self.state
            .events
            .lock()
            .unwrap()
            .push(format!("update:{range}"));
        Ok(())
    }
}

fn fake_service(
    state: Arc<FakeSheetsState>,
) -> SheetsService<
    FakeSheetsClient,
    InMemoryGameOrderRepository,
    InMemoryMovieOrderRepository,
    InMemoryVipRecordRepository,
    ConfigStore<InMemoryConfigRepository>,
> {
    let config = Arc::new(ConfigStore::new(
        Arc::new(StaticConfig::test_config()),
        RuntimeConfig::test_runtime("test-key"),
        Arc::new(InMemoryConfigRepository::new()),
    ));
    SheetsService::new(
        Some(FakeSheetsClient { state }),
        Arc::new(GameOrderService::new(InMemoryGameOrderRepository::new())),
        Arc::new(MovieOrderService::new(InMemoryMovieOrderRepository::new())),
        Arc::new(VipService::new(InMemoryVipRecordRepository::new())),
        config,
    )
}

#[tokio::test]
async fn import_reads_all_ranges_in_one_batch_request() {
    let state = Arc::new(FakeSheetsState::default());
    let svc = fake_service(Arc::clone(&state));

    let report = svc.import("sheet-1").await.unwrap();

    assert_eq!(report.spreadsheet_id, "sheet-1");
    let calls = state.range_calls.lock().unwrap();
    assert_eq!(calls.len(), 1);
    assert_eq!(calls[0].len(), 3);
}

#[tokio::test]
async fn sync_runs_sheets_concurrently_and_clears_before_updating_each() {
    let state = Arc::new(FakeSheetsState {
        barrier: Some(Arc::new(Barrier::new(3))),
        ..FakeSheetsState::default()
    });
    let svc = fake_service(Arc::clone(&state));
    svc.import("sheet-1").await.unwrap();
    state.events.lock().unwrap().clear();

    let report = timeout(Duration::from_secs(2), svc.sync())
        .await
        .expect("sync must not wait for sheets sequentially")
        .unwrap();

    assert_eq!(report.games, 0);
    let events = state.events.lock().unwrap();
    for range in [
        "'Игры'!A1:H2000",
        "'Фильмы'!A1:G2000",
        "'VIP\\Unvip'!A1:G2000",
    ] {
        let clear = events
            .iter()
            .position(|event| event == &format!("clear:{range}"))
            .unwrap();
        let update = events
            .iter()
            .position(|event| event == &format!("update:{range}"))
            .unwrap();
        assert!(
            clear < update,
            "clear must finish before update for {range}"
        );
    }
}

#[tokio::test]
async fn sync_finishes_healthy_sheets_when_one_sheet_fails() {
    let state = Arc::new(FakeSheetsState {
        fail_clear: Some("'Игры'!A1:H2000"),
        ..FakeSheetsState::default()
    });
    let svc = fake_service(Arc::clone(&state));
    svc.import("sheet-1").await.unwrap();
    state.events.lock().unwrap().clear();

    let error = timeout(Duration::from_secs(2), svc.sync())
        .await
        .expect("sync must drain other sheets after an error")
        .unwrap_err();

    assert!(matches!(error, SheetsError::Api(message) if message == "clear failed"));
    let events = state.events.lock().unwrap();
    assert!(events.iter().any(|e| e == "update:'Фильмы'!A1:G2000"));
    assert!(events.iter().any(|e| e == "update:'VIP\\Unvip'!A1:G2000"));
    assert!(!events.iter().any(|e| e == "update:'Игры'!A1:H2000"));
}

#[tokio::test]
async fn dirty_marked_during_sync_triggers_another_sync() {
    let gate = Arc::new(ClearGate::new());
    let state = Arc::new(FakeSheetsState {
        clear_gate: Some(Arc::clone(&gate)),
        ..FakeSheetsState::default()
    });
    let svc = Arc::new(fake_service(Arc::clone(&state)));
    svc.import("sheet-1").await.unwrap();
    state.events.lock().unwrap().clear();
    svc.mark_dirty();

    let first_sync = {
        let svc = Arc::clone(&svc);
        tokio::spawn(async move { svc.sync_if_due().await })
    };
    gate.started.notified().await;
    svc.mark_dirty();
    gate.release.notify_one();
    assert!(first_sync.await.unwrap().unwrap());
    let events_after_first = state.events.lock().unwrap().len();

    let second = timeout(Duration::from_secs(2), svc.sync_if_due())
        .await
        .expect("second sync must run after dirty was marked during the first")
        .unwrap();
    assert!(second);
    assert!(state.events.lock().unwrap().len() > events_after_first);
}

#[tokio::test]
async fn failed_sync_keeps_dirty_and_retries() {
    let state = Arc::new(FakeSheetsState {
        fail_clear: Some("'Игры'!A1:H2000"),
        ..FakeSheetsState::default()
    });
    let svc = fake_service(Arc::clone(&state));
    svc.import("sheet-1").await.unwrap();
    state.events.lock().unwrap().clear();
    svc.mark_dirty();

    let first = svc.sync_if_due().await.unwrap_err();
    assert!(matches!(first, SheetsError::Api(_)));
    let first_events = state.events.lock().unwrap().len();

    let second = svc.sync_if_due().await.unwrap_err();
    assert!(matches!(second, SheetsError::Api(_)));
    assert!(state.events.lock().unwrap().len() > first_events);
}

#[tokio::test]
async fn concurrent_sync_calls_are_serialized() {
    let gate = Arc::new(ClearGate::new());
    let state = Arc::new(FakeSheetsState {
        clear_gate: Some(Arc::clone(&gate)),
        ..FakeSheetsState::default()
    });
    let svc = Arc::new(fake_service(Arc::clone(&state)));
    svc.import("sheet-1").await.unwrap();
    svc.mark_dirty();

    let first = {
        let svc = Arc::clone(&svc);
        tokio::spawn(async move { svc.sync_if_due().await })
    };
    gate.started.notified().await;

    let mut second = {
        let svc = Arc::clone(&svc);
        tokio::spawn(async move { svc.sync().await })
    };
    assert!(
        timeout(Duration::from_millis(100), &mut second)
            .await
            .is_err(),
        "concurrent sync must wait for the running one"
    );

    gate.release.notify_one();
    assert!(first.await.unwrap().unwrap());
    second.await.unwrap().unwrap();
}

#[tokio::test]
async fn import_waits_for_in_flight_sync() {
    let gate = Arc::new(ClearGate::new());
    let state = Arc::new(FakeSheetsState {
        clear_gate: Some(Arc::clone(&gate)),
        ..FakeSheetsState::default()
    });
    let svc = Arc::new(fake_service(Arc::clone(&state)));
    svc.import("sheet-1").await.unwrap();
    svc.mark_dirty();

    let sync = {
        let svc = Arc::clone(&svc);
        tokio::spawn(async move { svc.sync_if_due().await })
    };
    gate.started.notified().await;

    let mut import = {
        let svc = Arc::clone(&svc);
        tokio::spawn(async move { svc.import("sheet-1").await })
    };
    assert!(
        timeout(Duration::from_millis(100), &mut import)
            .await
            .is_err(),
        "import must wait for the running sync"
    );

    gate.release.notify_one();
    sync.await.unwrap().unwrap();
    import.await.unwrap().unwrap();
}
