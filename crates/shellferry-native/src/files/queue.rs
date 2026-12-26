//! The transfer list: batches run one item at a time. No UI here.

use std::collections::HashSet;

use shellferry_core::models::{TransferProgress, TransferStatus};

pub fn finished(status: &TransferStatus) -> bool {
    matches!(
        status,
        TransferStatus::Completed | TransferStatus::Failed | TransferStatus::Cancelled
    )
}

pub struct Item {
    pub id: String,
    pub batch: u64,
    pub upload: bool,
    pub source: String,
    pub dest: String,
    pub name: String,
    pub is_dir: bool,
    pub bytes: u64,
    pub total: u64,
    pub percent: f32,
    pub status: TransferStatus,
    pub error: Option<String>,
}

pub struct Batch {
    pub id: u64,
    pub session: String,
    pub upload: bool,
    /// How many files were asked for, including those that never made it into the queue.
    pub asked: usize,
    /// "name (why)" for each failure.
    pub failed: Vec<String>,
    /// Whether anything was handed to the backend, so the destination needs a refresh.
    pub attempted: bool,
}

#[derive(Default)]
pub struct Queue {
    pub items: Vec<Item>,
    batches: Vec<Batch>,
    /// Items handed to the backend and not finished.
    running: HashSet<String>,
    cancelling: HashSet<String>,
}

pub enum Cancel {
    /// Was only waiting; already marked.
    Done,
    /// Ask the backend.
    Backend,
    Nothing,
}

impl Queue {
    pub fn add(&mut self, batch: Batch, items: impl IntoIterator<Item = Item>) {
        self.batches.push(batch);
        self.items.extend(items);
    }

    /// Ids of the items to start now: the next one of every batch that has none running.
    pub fn start_next(&mut self) -> Vec<String> {
        let mut busy: HashSet<u64> = self
            .items
            .iter()
            .filter(|i| self.running.contains(&i.id))
            .map(|i| i.batch)
            .collect();
        let mut start = Vec::new();
        for item in &self.items {
            if item.status == TransferStatus::Pending
                && !self.running.contains(&item.id)
                && busy.insert(item.batch)
            {
                start.push(item.id.clone());
            }
        }
        for id in &start {
            self.running.insert(id.clone());
            if let Some(batch) = self.item(id).map(|i| i.batch) {
                if let Some(batch) = self.batches.iter_mut().find(|b| b.id == batch) {
                    batch.attempted = true;
                }
            }
        }
        start
    }

    pub fn item(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|i| i.id == id)
    }

    pub fn session_of(&self, id: &str) -> Option<&str> {
        let batch = self.item(id)?.batch;
        self.batches
            .iter()
            .find(|b| b.id == batch)
            .map(|b| b.session.as_str())
    }

    pub fn running(&self) -> impl Iterator<Item = &String> {
        self.running.iter()
    }

    pub fn is_cancelling(&self, id: &str) -> bool {
        self.cancelling.contains(id)
    }

    /// Takes a report from the backend, or one made up for a lost session or a failed start.
    pub fn progress(&mut self, mut update: TransferProgress) {
        let id = update.transfer_id.clone();
        // The backend reports a cancel as "cancelled" or "failed"; trust what the user asked for.
        if update.status == TransferStatus::Failed && self.cancelling.contains(&id) {
            update.status = TransferStatus::Cancelled;
            update.error = None;
        }
        let Some(item) = self.items.iter_mut().find(|i| i.id == id) else {
            return;
        };
        if finished(&item.status) {
            return;
        }
        // Terminal reports carry zero bytes, so keep what is already known.
        if update.total_bytes > 0 {
            item.total = update.total_bytes;
        }
        if update.status == TransferStatus::Completed {
            (item.bytes, item.percent) = (item.total, 100.);
        } else {
            if update.bytes_transferred > 0 {
                item.bytes = update.bytes_transferred;
            }
            if update.percentage > 0. {
                item.percent = update.percentage;
            }
        }
        item.status = update.status;
        item.error = update.error;
        if !finished(&item.status) {
            return;
        }
        self.running.remove(&id);
        self.cancelling.remove(&id);
        if item.status == TransferStatus::Failed {
            let why = item.error.as_deref().unwrap_or("Transfer failed");
            let text = format!("{} ({why})", item.name);
            let batch = item.batch;
            if let Some(batch) = self.batches.iter_mut().find(|b| b.id == batch) {
                batch.failed.push(text);
            }
        }
    }

    pub fn cancel(&mut self, id: &str) -> Cancel {
        let Some(item) = self.items.iter_mut().find(|i| i.id == id) else {
            return Cancel::Nothing;
        };
        if finished(&item.status) {
            Cancel::Nothing
        } else if self.running.contains(id) {
            self.cancelling.insert(id.to_string());
            Cancel::Backend
        } else {
            item.status = TransferStatus::Cancelled;
            Cancel::Done
        }
    }

    pub fn clear_finished(&mut self) {
        self.items.retain(|i| !finished(&i.status));
    }

    /// Removes and returns the batches with nothing left to do.
    pub fn take_done(&mut self) -> Vec<Batch> {
        let open: HashSet<u64> = self
            .items
            .iter()
            .filter(|i| !finished(&i.status))
            .map(|i| i.batch)
            .collect();
        let (done, keep) = std::mem::take(&mut self.batches)
            .into_iter()
            .partition(|b| !open.contains(&b.id));
        self.batches = keep;
        done
    }

    pub fn active(&self) -> usize {
        self.items.iter().filter(|i| !finished(&i.status)).count()
    }

    /// "n of m files" completed (plus cancelled, failed, and bytes when every size is known) for the batches still running.
    pub fn summary(&self) -> String {
        let open: HashSet<u64> = self
            .items
            .iter()
            .filter(|i| !finished(&i.status))
            .map(|i| i.batch)
            .collect();
        let scope = || {
            self.items
                .iter()
                .filter(|i| open.is_empty() || open.contains(&i.batch))
        };
        let count = |status| scope().filter(|i| i.status == status).count();
        let done = count(TransferStatus::Completed);
        let mut text = format!("{done} of {} files", scope().count());
        for (status, word) in [
            (TransferStatus::Cancelled, "cancelled"),
            (TransferStatus::Failed, "failed"),
        ] {
            let n = count(status);
            if n > 0 {
                text += &format!(" · {n} {word}");
            }
        }
        if scope().all(|i| !i.is_dir && i.total > 0) {
            text += &format!(
                " · {} of {}",
                super::format::bytes(scope().map(|i| i.bytes).sum()),
                super::format::bytes(scope().map(|i| i.total).sum())
            );
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, batch: u64) -> Item {
        Item {
            id: id.into(),
            batch,
            upload: true,
            source: id.into(),
            dest: id.into(),
            name: id.into(),
            is_dir: false,
            bytes: 0,
            total: 10,
            percent: 0.,
            status: TransferStatus::Pending,
            error: None,
        }
    }

    fn batch(id: u64) -> Batch {
        Batch {
            id,
            session: "s".into(),
            upload: true,
            asked: 2,
            failed: Vec::new(),
            attempted: false,
        }
    }

    fn report(id: &str, status: TransferStatus) -> TransferProgress {
        TransferProgress {
            transfer_id: id.into(),
            file_name: id.into(),
            bytes_transferred: 0,
            total_bytes: 0,
            percentage: 0.,
            status,
            error: None,
        }
    }

    #[test]
    fn a_batch_runs_one_at_a_time_and_cancel_wins_over_failed() {
        let mut queue = Queue::default();
        queue.add(batch(1), [item("a", 1), item("b", 1)]);
        queue.add(batch(2), [item("c", 2)]);
        assert_eq!(queue.start_next(), ["a", "c"]);
        assert!(queue.start_next().is_empty());
        assert!(matches!(queue.cancel("a"), Cancel::Backend));
        queue.progress(report("a", TransferStatus::Failed));
        assert_eq!(queue.item("a").unwrap().status, TransferStatus::Cancelled);
        assert_eq!(queue.start_next(), ["b"]);
        queue.progress(report("b", TransferStatus::Failed));
        queue.progress(report("c", TransferStatus::Completed));
        assert_eq!(queue.item("c").unwrap().bytes, 10);
        let done = queue.take_done();
        assert_eq!(done.len(), 2);
        assert_eq!(done[0].failed, ["b (Transfer failed)"]);
        assert!(queue.take_done().is_empty());
    }

    #[test]
    fn a_cancelled_file_is_not_counted_as_done() {
        let mut queue = Queue::default();
        queue.add(batch(1), [item("a", 1)]);
        queue.start_next();
        queue.cancel("a");
        queue.progress(report("a", TransferStatus::Cancelled));
        assert!(queue.summary().starts_with("0 of 1 files · 1 cancelled"));
    }
}
