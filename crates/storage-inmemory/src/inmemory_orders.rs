use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::nonpoison::Mutex;

use chrono::{DateTime, NaiveDate, Utc};

use model::error::RepositoryError;
use model::orders::game::{GameOrder, GameOrderId, GameOrderKind, NewGameOrder};
use model::orders::movie::{MovieKind, MovieOrder, MovieOrderId, NewMovieOrder};
use model::orders::repository::{OrderRepository, VipRecordRepository};
use model::orders::vip::{NewVipRecord, VipRecord, VipRecordId, VipStatus};

trait Stored: Clone + Send {
    type Id: Copy + Eq + Send;
    type New;

    fn id(&self) -> Self::Id;
    fn id_from_u32(raw: u32) -> Self::Id;
    fn from_new(new: Self::New, id: Self::Id, now: DateTime<Utc>) -> Self;
    fn redate(self, existing: &Self, now: DateTime<Utc>) -> Self;
}

struct InMemoryCrud<T: Stored> {
    items: Mutex<Vec<T>>,
    next_id: AtomicU32,
}

impl<T: Stored> InMemoryCrud<T> {
    fn new() -> Self {
        Self {
            items: Mutex::new(Vec::new()),
            next_id: AtomicU32::new(1),
        }
    }

    fn create(&self, new: T::New) -> T {
        let id = T::id_from_u32(self.next_id.fetch_add(1, Ordering::Relaxed));
        let now = Utc::now();
        let item = T::from_new(new, id, now);
        self.items.lock().push(item.clone());
        item
    }

    fn get_by_id(&self, id: T::Id) -> Option<T> {
        self.items
            .lock()
            .iter()
            .find(|item| item.id() == id)
            .cloned()
    }

    fn list(&self) -> Vec<T> {
        self.items.lock().clone()
    }

    fn update(&self, item: T) -> Option<T> {
        let mut items = self.items.lock();
        let index = items.iter().position(|current| current.id() == item.id())?;
        let updated = item.redate(&items[index], Utc::now());
        items[index] = updated.clone();
        Some(updated)
    }

    fn delete(&self, id: T::Id) -> bool {
        let mut items = self.items.lock();
        let before = items.len();
        items.retain(|item| item.id() != id);
        items.len() != before
    }
}

impl Stored for GameOrder {
    type Id = GameOrderId;
    type New = NewGameOrder;

    fn id(&self) -> Self::Id {
        self.id
    }

    fn id_from_u32(raw: u32) -> Self::Id {
        GameOrderId::new(raw)
    }

    fn from_new(new: Self::New, id: Self::Id, now: DateTime<Utc>) -> Self {
        GameOrder::new(
            id,
            new.title,
            new.customer_name,
            new.user_id,
            new.kind,
            new.source,
            new.status,
            new.completed_at,
            new.comment,
            now,
            now,
        )
    }

    fn redate(self, existing: &Self, now: DateTime<Utc>) -> Self {
        GameOrder::new(
            self.id,
            self.title,
            self.customer_name,
            self.user_id,
            self.kind,
            self.source,
            self.status,
            self.completed_at,
            self.comment,
            existing.created_at,
            now,
        )
    }
}

impl Stored for MovieOrder {
    type Id = MovieOrderId;
    type New = NewMovieOrder;

    fn id(&self) -> Self::Id {
        self.id
    }

    fn id_from_u32(raw: u32) -> Self::Id {
        MovieOrderId::new(raw)
    }

    fn from_new(new: Self::New, id: Self::Id, now: DateTime<Utc>) -> Self {
        MovieOrder::new(
            id,
            new.title,
            new.customer_name,
            new.user_id,
            new.kind,
            new.source,
            new.status,
            new.comment,
            now,
            now,
        )
    }

    fn redate(self, existing: &Self, now: DateTime<Utc>) -> Self {
        MovieOrder::new(
            self.id,
            self.title,
            self.customer_name,
            self.user_id,
            self.kind,
            self.source,
            self.status,
            self.comment,
            existing.created_at,
            now,
        )
    }
}

impl Stored for VipRecord {
    type Id = VipRecordId;
    type New = (NewVipRecord, NaiveDate);

    fn id(&self) -> Self::Id {
        self.id
    }

    fn id_from_u32(raw: u32) -> Self::Id {
        VipRecordId::new(raw)
    }

    fn from_new((new, end_date): Self::New, id: Self::Id, now: DateTime<Utc>) -> Self {
        VipRecord::new(
            id,
            new.customer_name,
            new.user_id,
            new.kind,
            new.roulette_date,
            end_date,
            VipStatus::Active,
            new.note,
            now,
            now,
        )
    }

    fn redate(self, existing: &Self, now: DateTime<Utc>) -> Self {
        VipRecord::new(
            self.id,
            self.customer_name,
            self.user_id,
            self.kind,
            self.roulette_date,
            self.end_date,
            self.status,
            self.note,
            existing.created_at,
            now,
        )
    }
}

#[non_exhaustive]
pub struct InMemoryGameOrderRepository {
    store: InMemoryCrud<GameOrder>,
}

impl Default for InMemoryGameOrderRepository {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryGameOrderRepository {
    pub fn new() -> Self {
        Self {
            store: InMemoryCrud::new(),
        }
    }
}

impl OrderRepository for InMemoryGameOrderRepository {
    type Order = GameOrder;
    type New = NewGameOrder;
    type Id = GameOrderId;
    type Kind = GameOrderKind;

    async fn create(&self, order: NewGameOrder) -> Result<GameOrder, RepositoryError> {
        Ok(self.store.create(order))
    }

    async fn get_by_id(&self, id: GameOrderId) -> Result<Option<GameOrder>, RepositoryError> {
        Ok(self.store.get_by_id(id))
    }

    async fn list(&self) -> Result<Vec<GameOrder>, RepositoryError> {
        Ok(self.store.list())
    }

    async fn update(&self, order: GameOrder) -> Result<Option<GameOrder>, RepositoryError> {
        Ok(self.store.update(order))
    }

    async fn delete(&self, id: GameOrderId) -> Result<bool, RepositoryError> {
        Ok(self.store.delete(id))
    }
}

#[non_exhaustive]
pub struct InMemoryMovieOrderRepository {
    store: InMemoryCrud<MovieOrder>,
}

impl Default for InMemoryMovieOrderRepository {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryMovieOrderRepository {
    pub fn new() -> Self {
        Self {
            store: InMemoryCrud::new(),
        }
    }
}

impl OrderRepository for InMemoryMovieOrderRepository {
    type Order = MovieOrder;
    type New = NewMovieOrder;
    type Id = MovieOrderId;
    type Kind = MovieKind;

    async fn create(&self, order: NewMovieOrder) -> Result<MovieOrder, RepositoryError> {
        Ok(self.store.create(order))
    }

    async fn get_by_id(&self, id: MovieOrderId) -> Result<Option<MovieOrder>, RepositoryError> {
        Ok(self.store.get_by_id(id))
    }

    async fn list(&self) -> Result<Vec<MovieOrder>, RepositoryError> {
        Ok(self.store.list())
    }

    async fn update(&self, order: MovieOrder) -> Result<Option<MovieOrder>, RepositoryError> {
        Ok(self.store.update(order))
    }

    async fn delete(&self, id: MovieOrderId) -> Result<bool, RepositoryError> {
        Ok(self.store.delete(id))
    }
}

#[non_exhaustive]
pub struct InMemoryVipRecordRepository {
    store: InMemoryCrud<VipRecord>,
}

impl Default for InMemoryVipRecordRepository {
    fn default() -> Self {
        Self::new()
    }
}

impl InMemoryVipRecordRepository {
    pub fn new() -> Self {
        Self {
            store: InMemoryCrud::new(),
        }
    }
}

impl VipRecordRepository for InMemoryVipRecordRepository {
    async fn create(
        &self,
        record: NewVipRecord,
        end_date: NaiveDate,
    ) -> Result<VipRecord, RepositoryError> {
        Ok(self.store.create((record, end_date)))
    }

    async fn get_by_id(&self, id: VipRecordId) -> Result<Option<VipRecord>, RepositoryError> {
        Ok(self.store.get_by_id(id))
    }

    async fn list(&self) -> Result<Vec<VipRecord>, RepositoryError> {
        Ok(self.store.list())
    }

    async fn update(&self, record: VipRecord) -> Result<Option<VipRecord>, RepositoryError> {
        Ok(self.store.update(record))
    }

    async fn delete(&self, id: VipRecordId) -> Result<bool, RepositoryError> {
        Ok(self.store.delete(id))
    }
}
