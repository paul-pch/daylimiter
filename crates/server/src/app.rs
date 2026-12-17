use std::sync::{Arc, Mutex, MutexGuard};

use chrono::NaiveDate;
use daylimiter_core::{
    Clock, DayView, LaterView, NewTask, Overview, Result, Store, Task, TaskPatch,
};
use tokio::sync::broadcast;

/// Point d'entrée unique vers le `Store`, partagé par REST, SSE et MCP.
///
/// Chaque opération prend le lock, applique le rollover si la date a changé,
/// puis exécute l'opération. Toute écriture réussie publie un événement
/// `changed` (date concernée).
#[derive(Clone)]
pub struct App {
    store: Arc<Mutex<Store>>,
    clock: Arc<dyn Clock>,
    events: broadcast::Sender<NaiveDate>,
}

impl App {
    pub fn new(store: Store, clock: Arc<dyn Clock>) -> Self {
        let (events, _) = broadcast::channel(64);
        Self {
            store: Arc::new(Mutex::new(store)),
            clock,
            events,
        }
    }

    pub fn today(&self) -> NaiveDate {
        self.clock.today()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<NaiveDate> {
        self.events.subscribe()
    }

    /// Rollover si nécessaire. Retourne `true` si le jour a été créé.
    /// Appelé par la tâche de fond toutes les minutes.
    pub fn tick(&self) -> Result<bool> {
        self.with_store(|_, _| Ok(())).map(|(_, rolled)| rolled)
    }

    pub fn overview(&self) -> Result<Overview> {
        self.with_store(|store, today| Ok(store.overview(today)))
            .map(|(v, _)| v)
    }

    /// Jour `date`, ou `today` si `None`.
    pub fn day(&self, date: Option<NaiveDate>) -> Result<DayView> {
        self.with_store(|store, today| store.day(today, date.unwrap_or(today)))
            .map(|(v, _)| v)
    }

    pub fn add_task(&self, new: NewTask) -> Result<Task> {
        self.mutate(|store, today| store.add_task(today, new))
    }

    pub fn update_task(&self, id: &str, patch: TaskPatch) -> Result<Task> {
        self.mutate(|store, today| store.update_task(today, id, patch))
    }

    pub fn later(&self) -> Result<LaterView> {
        self.with_store(|store, _| Ok(store.later()))
            .map(|(v, _)| v)
    }

    pub fn defer_task(&self, id: &str) -> Result<Task> {
        self.mutate(|store, today| store.defer_task(today, id))
    }

    pub fn restore_task(&self, id: &str) -> Result<Task> {
        self.mutate(|store, today| store.restore_task(today, id))
    }

    pub fn delete_task(&self, id: &str) -> Result<Task> {
        self.mutate(|store, today| store.delete_task(today, id))
    }

    fn mutate<T>(&self, f: impl FnOnce(&mut Store, NaiveDate) -> Result<T>) -> Result<T> {
        let (out, rolled) = self.with_store(f)?;
        if !rolled {
            self.publish(self.today());
        }
        Ok(out)
    }

    /// Lock + rollover + `f`. Sections courtes, aucun `await` sous lock.
    fn with_store<T>(
        &self,
        f: impl FnOnce(&mut Store, NaiveDate) -> Result<T>,
    ) -> Result<(T, bool)> {
        let today = self.today();
        let mut store = self.lock();
        let rolled = store.ensure_today(today)?;
        if rolled {
            self.publish(today);
        }
        let out = f(&mut store, today)?;
        Ok((out, rolled))
    }

    fn publish(&self, date: NaiveDate) {
        // Aucun abonné : rien à faire.
        let _ = self.events.send(date);
    }

    fn lock(&self) -> MutexGuard<'_, Store> {
        // Le Store n'est jamais laissé incohérent (mutation sur copie) : un
        // poison n'invalide pas l'état.
        self.store.lock().unwrap_or_else(|e| e.into_inner())
    }
}
