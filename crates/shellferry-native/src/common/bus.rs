//! Background threads to UI thread: a std queue plus a waker, so the UI sleeps until there is
//! something to show. No polling and no extra channel crate.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

pub struct Bus<T>(Arc<Mutex<(Vec<T>, Option<Waker>)>>);

impl<T> Clone for Bus<T> {
    fn clone(&self) -> Self {
        Bus(self.0.clone())
    }
}

impl<T> Bus<T> {
    pub fn new() -> Self {
        Bus(Arc::new(Mutex::new((Vec::new(), None))))
    }

    pub fn send(&self, item: T) {
        let waker = {
            let mut q = self.0.lock().unwrap();
            q.0.push(item);
            q.1.take()
        };
        if let Some(w) = waker {
            w.wake();
        }
    }

    /// Resolves with everything queued, as soon as there is at least one item.
    pub fn recv(&self) -> Recv<T> {
        Recv(self.clone())
    }
}

pub struct Recv<T>(Bus<T>);

impl<T> Future for Recv<T> {
    type Output = Vec<T>;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Vec<T>> {
        let mut q = self.0 .0.lock().unwrap();
        if q.0.is_empty() {
            q.1 = Some(cx.waker().clone());
            Poll::Pending
        } else {
            Poll::Ready(std::mem::take(&mut q.0))
        }
    }
}
