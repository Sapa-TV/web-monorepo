use std::collections::HashSet;
use std::hash::Hash;
use std::mem;
use std::sync::Arc;
use std::sync::nonpoison::Mutex;

use chrono::{DateTime, NaiveDate, Utc};
use tokio::sync::Mutex as AsyncMutex;

use crate::error::SheetsError;
use crate::orders::service::{
    GameOrderFilter, GameOrderService, MovieOrderFilter, MovieOrderService, VipRecordFilter,
    VipService,
};
use crate::sheets::client::{SheetRangeValues, SheetsClient};
use crate::sheets::parse;
use crate::sheets::settings::SheetsSettings;
use model::orders::game::{GameOrder, GameOrderKind, NewGameOrder, OrderSource};
use model::orders::movie::{MovieKind, MovieOrder, NewMovieOrder};
use model::orders::repository::{OrderRepository, VipRecordRepository};
use model::orders::status::OrderStatus;
use model::orders::vip::{NewVipRecord, VipKind, VipRecord, VipStatus};

const GAMES_RANGE: &str = "'Игры'!A1:H1000";
const MOVIES_RANGE: &str = "'Фильмы'!A1:H1000";
const VIP_RANGE: &str = "'VIP\\Unvip'!A1:H1000";

fn split_import_ranges(
    ranges: Vec<SheetRangeValues>,
) -> Result<[Vec<Vec<String>>; 3], SheetsError> {
    if ranges.len() != 3 {
        return Err(SheetsError::Api(format!(
            "expected 3 range responses, got {}",
            ranges.len()
        )));
    }
    let mut slots: [Option<Vec<Vec<String>>>; 3] = [None, None, None];
    for item in ranges {
        let index = match item.range.as_str() {
            GAMES_RANGE => 0,
            MOVIES_RANGE => 1,
            VIP_RANGE => 2,
            other => {
                return Err(SheetsError::Api(format!(
                    "unexpected range in response: {other}"
                )));
            }
        };
        if slots[index].replace(item.values).is_some() {
            return Err(SheetsError::Api(format!(
                "duplicate range in response: {}",
                item.range
            )));
        }
    }
    let [games, movies, vip] = slots;
    Ok([
        games
            .ok_or_else(|| SheetsError::Api(format!("missing range in response: {GAMES_RANGE}")))?,
        movies.ok_or_else(|| {
            SheetsError::Api(format!("missing range in response: {MOVIES_RANGE}"))
        })?,
        vip.ok_or_else(|| SheetsError::Api(format!("missing range in response: {VIP_RANGE}")))?,
    ])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct ImportCount {
    pub imported: u32,
    pub skipped: u32,
}

impl ImportCount {
    pub fn new(imported: u32, skipped: u32) -> Self {
        Self { imported, skipped }
    }
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct ImportReport {
    pub spreadsheet_id: String,
    pub games: ImportCount,
    pub movies: ImportCount,
    pub vip: ImportCount,
    _sealed: (),
}

impl ImportReport {
    pub fn new(
        spreadsheet_id: String,
        games: ImportCount,
        movies: ImportCount,
        vip: ImportCount,
    ) -> Self {
        Self {
            spreadsheet_id,
            games,
            movies,
            vip,
            _sealed: (),
        }
    }
}

#[derive(Debug, Hash, PartialEq, Eq)]
struct OrderKey {
    title: String,
    customer: String,
}

impl OrderKey {
    fn new(title: Option<&str>, customer: &str) -> Self {
        Self {
            title: title.unwrap_or_default().to_lowercase(),
            customer: customer.to_lowercase(),
        }
    }
}

#[derive(Debug, Hash, PartialEq, Eq)]
struct VipKey {
    customer: String,
    kind: VipKind,
    date: NaiveDate,
}

impl VipKey {
    fn new(customer: &str, kind: VipKind, date: NaiveDate) -> Self {
        Self {
            customer: customer.to_lowercase(),
            kind,
            date,
        }
    }
}

fn fresh_only<K, T>(
    existing: impl IntoIterator<Item = K>,
    parsed: Vec<T>,
    key: impl Fn(&T) -> K,
) -> Vec<T>
where
    K: Hash + Eq,
{
    let mut seen: HashSet<K> = existing.into_iter().collect();
    let mut fresh = Vec::new();
    for item in parsed {
        if seen.insert(key(&item)) {
            fresh.push(item);
        }
    }
    fresh
}

struct SyncState {
    dirty: bool,
    last_sync: Option<DateTime<Utc>>,
}

#[non_exhaustive]
pub struct SheetsService<C, G, M, V, S>
where
    G: OrderRepository<Order = GameOrder, New = NewGameOrder, Kind = GameOrderKind>,
    M: OrderRepository<Order = MovieOrder, New = NewMovieOrder, Kind = MovieKind>,
    V: VipRecordRepository,
    C: SheetsClient,
    S: SheetsSettings,
{
    client: Option<C>,
    pub game_service: Arc<GameOrderService<G>>,
    pub movie_service: Arc<MovieOrderService<M>>,
    pub vip_service: Arc<VipService<V>>,
    settings: Arc<S>,
    state: Mutex<SyncState>,
    sync_lock: AsyncMutex<()>,
}

impl<C, G, M, V, S> SheetsService<C, G, M, V, S>
where
    G: OrderRepository<Order = GameOrder, New = NewGameOrder, Kind = GameOrderKind>,
    M: OrderRepository<Order = MovieOrder, New = NewMovieOrder, Kind = MovieKind>,
    V: VipRecordRepository,
    C: SheetsClient,
    S: SheetsSettings,
{
    pub fn new(
        client: Option<C>,
        game_service: Arc<GameOrderService<G>>,
        movie_service: Arc<MovieOrderService<M>>,
        vip_service: Arc<VipService<V>>,
        settings: Arc<S>,
    ) -> Self {
        Self {
            client,
            game_service,
            movie_service,
            vip_service,
            settings,
            state: Mutex::new(SyncState {
                dirty: false,
                last_sync: None,
            }),
            sync_lock: AsyncMutex::new(()),
        }
    }

    pub fn configured(&self) -> bool {
        self.client.is_some()
    }

    pub fn spreadsheet_id(&self) -> String {
        self.settings.sheets_spreadsheet_id()
    }

    pub fn mark_dirty(&self) {
        self.state.lock().dirty = true;
    }

    pub fn last_synced_at(&self) -> Option<DateTime<Utc>> {
        self.state.lock().last_sync
    }

    pub async fn import(&self, spreadsheet_url: &str) -> Result<ImportReport, SheetsError> {
        let client = self.client.as_ref().ok_or(SheetsError::NotConfigured)?;
        let spreadsheet_id = parse::parse_spreadsheet_id(spreadsheet_url)
            .ok_or(SheetsError::InvalidSpreadsheetUrl)?;
        let _guard = self.sync_lock.lock().await;

        let ranges = client
            .get_ranges(&spreadsheet_id, &[GAMES_RANGE, MOVIES_RANGE, VIP_RANGE])
            .await?;
        let [games_values, movies_values, vip_values] = split_import_ranges(ranges)?;

        let parsed_games = parse::parse_game_rows(&games_values);
        let parsed_movies = parse::parse_movie_rows(&movies_values);
        let parsed_vip = parse::parse_vip_rows(&vip_values);

        let games = self.import_games(parsed_games).await?;
        let movies = self.import_movies(parsed_movies).await?;
        let vip = self.import_vip(parsed_vip).await?;

        self.settings
            .set_sheets_spreadsheet_id(&spreadsheet_id)
            .await
            .map_err(|e| SheetsError::Config(e.to_string()))?;

        Ok(ImportReport::new(spreadsheet_id, games, movies, vip))
    }

    pub async fn import_games(
        &self,
        parsed: Vec<NewGameOrder>,
    ) -> Result<ImportCount, SheetsError> {
        let total = parsed.len() as u32;
        let existing = self.game_service.list(GameOrderFilter::default()).await?;
        let fresh = fresh_only(
            existing
                .iter()
                .map(|o| OrderKey::new(o.title.as_deref(), &o.customer_name)),
            parsed,
            |o| OrderKey::new(o.title.as_deref(), &o.customer_name),
        );
        let imported = fresh.len() as u32;
        for order in fresh {
            self.game_service.create(order).await?;
        }
        Ok(ImportCount::new(imported, total - imported))
    }

    pub async fn import_movies(
        &self,
        parsed: Vec<NewMovieOrder>,
    ) -> Result<ImportCount, SheetsError> {
        let total = parsed.len() as u32;
        let existing = self.movie_service.list(MovieOrderFilter::default()).await?;
        let fresh = fresh_only(
            existing
                .iter()
                .map(|o| OrderKey::new(o.title.as_deref(), &o.customer_name)),
            parsed,
            |o| OrderKey::new(o.title.as_deref(), &o.customer_name),
        );
        let imported = fresh.len() as u32;
        for order in fresh {
            self.movie_service.create(order).await?;
        }
        Ok(ImportCount::new(imported, total - imported))
    }

    pub async fn import_vip(&self, parsed: Vec<NewVipRecord>) -> Result<ImportCount, SheetsError> {
        let total = parsed.len() as u32;
        let existing = self.vip_service.list(VipRecordFilter::default()).await?;
        let fresh = fresh_only(
            existing
                .iter()
                .map(|r| VipKey::new(&r.customer_name, r.kind, r.roulette_date)),
            parsed,
            |r| VipKey::new(&r.customer_name, r.kind, r.roulette_date),
        );
        let imported = fresh.len() as u32;
        let today = chrono::Utc::now().date_naive();
        for record in fresh {
            let mut created = self.vip_service.create(record).await?;
            if created.end_date < today {
                created.status = VipStatus::Done;
                self.vip_service.update(created).await?;
            }
        }
        Ok(ImportCount::new(imported, total - imported))
    }
}

const GAMES_CLEAR_RANGE: &str = "'Игры'!A1:H2000";
const MOVIES_CLEAR_RANGE: &str = "'Фильмы'!A1:G2000";
const VIP_CLEAR_RANGE: &str = "'VIP\\Unvip'!A1:G2000";

pub const SYNC_FULL_INTERVAL_SECS: u64 = 24 * 60 * 60;
pub const SYNC_CHECK_INTERVAL_SECS: u64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub struct SyncReport {
    pub games: u32,
    pub movies: u32,
    pub vip: u32,
    pub synced_at: DateTime<Utc>,
    _sealed: (),
}

impl SyncReport {
    pub fn new(games: u32, movies: u32, vip: u32, synced_at: DateTime<Utc>) -> Self {
        Self {
            games,
            movies,
            vip,
            synced_at,
            _sealed: (),
        }
    }
}

fn game_kind_label(kind: GameOrderKind) -> &'static str {
    match kind {
        GameOrderKind::Stream => "стрим",
        GameOrderKind::Playthrough => "прохождение",
        _ => "",
    }
}

fn movie_kind_label(kind: MovieKind) -> &'static str {
    match kind {
        MovieKind::Movie => "фильм",
        MovieKind::Series => "сериал",
        MovieKind::Anime => "аниме",
        MovieKind::Youtube => "ютуб",
        _ => "",
    }
}

fn source_label(source: OrderSource) -> &'static str {
    match source {
        OrderSource::Donate => "донат",
        OrderSource::Points => "баллы",
        OrderSource::Roulette => "рулетка",
        OrderSource::Other => "",
        _ => "",
    }
}

fn order_status_label(status: OrderStatus, completed: &str) -> &str {
    match status {
        OrderStatus::Pending => "ожидает",
        OrderStatus::Completed => completed,
        OrderStatus::Cancelled => "отмена",
        _ => "",
    }
}

fn vip_kind_label(kind: VipKind) -> &'static str {
    match kind {
        VipKind::Vip => "VIP",
        VipKind::Unvip => "UnVIP",
        _ => "",
    }
}

fn vip_status_label(status: VipStatus) -> &'static str {
    match status {
        VipStatus::Active => "активна",
        VipStatus::Done => "завершена",
        VipStatus::Cancelled => "отменена",
        _ => "",
    }
}

fn opt_str(value: &Option<String>) -> String {
    value.clone().unwrap_or_default()
}

pub fn build_game_rows(orders: &[GameOrder]) -> Vec<Vec<String>> {
    let mut rows = vec![vec![
        "№".into(),
        "Игра".into(),
        "Заказчик".into(),
        "Тип".into(),
        "Источник".into(),
        "Статус".into(),
        "Дата окончания".into(),
        "Комментарий".into(),
    ]];
    for o in orders {
        rows.push(vec![
            o.id.get().to_string(),
            opt_str(&o.title),
            o.customer_name.clone(),
            game_kind_label(o.kind).into(),
            source_label(o.source).into(),
            order_status_label(o.status, "пройдена").into(),
            o.completed_at.map(|d| d.to_string()).unwrap_or_default(),
            opt_str(&o.comment),
        ]);
    }
    rows
}

pub fn build_movie_rows(orders: &[MovieOrder]) -> Vec<Vec<String>> {
    let mut rows = vec![vec![
        "№".into(),
        "Название".into(),
        "Заказчик".into(),
        "Тип".into(),
        "Источник".into(),
        "Статус".into(),
        "Комментарий".into(),
    ]];
    for o in orders {
        rows.push(vec![
            o.id.get().to_string(),
            opt_str(&o.title),
            o.customer_name.clone(),
            movie_kind_label(o.kind).into(),
            source_label(o.source).into(),
            order_status_label(o.status, "просмотрен").into(),
            opt_str(&o.comment),
        ]);
    }
    rows
}

pub fn build_vip_rows(records: &[VipRecord]) -> Vec<Vec<String>> {
    let mut rows = vec![vec![
        "№".into(),
        "Тип".into(),
        "Заказчик".into(),
        "Дата рулетки".into(),
        "Дата окончания".into(),
        "Статус".into(),
        "Заметка".into(),
    ]];
    for r in records {
        rows.push(vec![
            r.id.get().to_string(),
            vip_kind_label(r.kind).into(),
            r.customer_name.clone(),
            r.roulette_date.to_string(),
            r.end_date.to_string(),
            vip_status_label(r.status).into(),
            opt_str(&r.note),
        ]);
    }
    rows
}

impl<C, G, M, V, S> SheetsService<C, G, M, V, S>
where
    G: OrderRepository<Order = GameOrder, New = NewGameOrder, Kind = GameOrderKind>,
    M: OrderRepository<Order = MovieOrder, New = NewMovieOrder, Kind = MovieKind>,
    V: VipRecordRepository,
    C: SheetsClient,
    S: SheetsSettings,
{
    async fn client_and_spreadsheet(&self) -> Result<(&C, String), SheetsError> {
        let client = self.client.as_ref().ok_or(SheetsError::NotConfigured)?;
        let spreadsheet_id = self.spreadsheet_id();
        if spreadsheet_id.is_empty() {
            return Err(SheetsError::MissingSpreadsheetId);
        }
        Ok((client, spreadsheet_id))
    }

    async fn sync_locked(&self) -> Result<SyncReport, SheetsError> {
        let (client, spreadsheet_id) = self.client_and_spreadsheet().await?;
        let was_dirty = mem::take(&mut self.state.lock().dirty);

        let result: Result<SyncReport, SheetsError> = async {
            let games = self
                .game_service
                .list(GameOrderFilter::default())
                .await?
                .into_iter()
                .rev()
                .collect::<Vec<_>>();
            let movies = self
                .movie_service
                .list(MovieOrderFilter::default())
                .await?
                .into_iter()
                .rev()
                .collect::<Vec<_>>();
            let vip = self
                .vip_service
                .list(VipRecordFilter::default())
                .await?
                .into_iter()
                .rev()
                .collect::<Vec<_>>();

            let (games_result, movies_result, vip_result) = tokio::join!(
                async {
                    client
                        .clear_values(&spreadsheet_id, GAMES_CLEAR_RANGE)
                        .await?;
                    client
                        .update_values(&spreadsheet_id, GAMES_CLEAR_RANGE, build_game_rows(&games))
                        .await?;
                    Ok::<(), SheetsError>(())
                },
                async {
                    client
                        .clear_values(&spreadsheet_id, MOVIES_CLEAR_RANGE)
                        .await?;
                    client
                        .update_values(
                            &spreadsheet_id,
                            MOVIES_CLEAR_RANGE,
                            build_movie_rows(&movies),
                        )
                        .await?;
                    Ok::<(), SheetsError>(())
                },
                async {
                    client
                        .clear_values(&spreadsheet_id, VIP_CLEAR_RANGE)
                        .await?;
                    client
                        .update_values(&spreadsheet_id, VIP_CLEAR_RANGE, build_vip_rows(&vip))
                        .await?;
                    Ok::<(), SheetsError>(())
                },
            );
            let mut first_error = None;
            for result in [games_result, movies_result, vip_result] {
                if let Err(error) = result {
                    if first_error.is_none() {
                        first_error = Some(error);
                    } else {
                        tracing::warn!(%error, "additional sheet sync failed");
                    }
                }
            }
            if let Some(error) = first_error {
                return Err(error);
            }

            let synced_at = Utc::now();
            Ok(SyncReport::new(
                games.len() as u32,
                movies.len() as u32,
                vip.len() as u32,
                synced_at,
            ))
        }
        .await;

        match result {
            Ok(report) => {
                self.state.lock().last_sync = Some(report.synced_at);
                Ok(report)
            }
            Err(error) => {
                if was_dirty {
                    self.state.lock().dirty = true;
                }
                Err(error)
            }
        }
    }

    pub async fn sync(&self) -> Result<SyncReport, SheetsError> {
        let _guard = self.sync_lock.lock().await;
        self.sync_locked().await
    }

    /// Background hook: syncs when data changed or the last sync is older than a day.
    pub async fn sync_if_due(&self) -> Result<bool, SheetsError> {
        if !self.configured() {
            return Ok(false);
        }
        let _guard = self.sync_lock.lock().await;
        let due = {
            let state = self.state.lock();
            state.dirty
                || state.last_sync.is_some_and(|t| {
                    (Utc::now() - t).num_seconds() as u64 >= SYNC_FULL_INTERVAL_SECS
                })
        };
        if !due {
            return Ok(false);
        }
        self.sync_locked().await?;
        Ok(true)
    }
}
