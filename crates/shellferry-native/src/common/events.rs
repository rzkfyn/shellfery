//! Core events, delivered to the UI.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use gpui_kit::{App, AppContext as _, Entity, EventEmitter, Global};
use shellferry_core::events::{Event, EventSink};
use shellferry_core::models::TransferProgress;

use super::bus::Bus;
use super::state;

#[derive(Clone, Debug)]
pub enum AppEvent {
    /// The session's output handler took new data since the last `output_drawn`.
    Output(String),
    /// The connection dropped; a reconnect is already scheduled.
    Closed(String),
    Transfer(TransferProgress),
}

/// Takes one session's terminal output on the SSH reader thread. Parse there.
pub type Output = Box<dyn FnMut(String) + Send>;

struct Route {
    output: Mutex<Output>,
    /// Set while the UI has an `Output` event it has not drawn yet.
    dirty: AtomicBool,
}

type Routes = Arc<Mutex<HashMap<String, Arc<Route>>>>;

/// Subscribe to this entity with `cx.subscribe(&events::hub(cx), ..)`.
pub struct Hub {
    routes: Routes,
    sink: EventSink,
}

impl EventEmitter<AppEvent> for Hub {}

struct GlobalHub(Entity<Hub>);

impl Global for GlobalHub {}

pub fn init(cx: &mut App) {
    let bus: Bus<AppEvent> = Bus::new();
    let routes = Routes::default();
    let sink = sink_for(routes.clone(), bus.clone());
    let hub = cx.new(|_| Hub { routes, sink });
    cx.set_global(GlobalHub(hub.clone()));
    cx.spawn(async move |cx| loop {
        for event in bus.recv().await {
            cx.update(|cx| {
                if let AppEvent::Closed(id) = &event {
                    state::connection_lost(id, cx);
                }
                hub.update(cx, |_, cx| cx.emit(event));
            });
        }
    })
    .detach();
}

fn sink_for(routes: Routes, bus: Bus<AppEvent>) -> EventSink {
    Arc::new(move |event| match event {
        Event::SshData { session_id, data } => {
            let route = lock(&routes).get(&session_id).cloned();
            let Some(route) = route else { return };
            (*lock(&route.output))(data);
            if !route.dirty.swap(true, Ordering::SeqCst) {
                bus.send(AppEvent::Output(session_id));
            }
        }
        Event::SshClosed { session_id } => bus.send(AppEvent::Closed(session_id)),
        Event::TransferProgress(update) => bus.send(AppEvent::Transfer(update)),
    })
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn hub(cx: &App) -> Entity<Hub> {
    cx.global::<GlobalHub>().0.clone()
}

/// The sink to hand to any core call that reports events.
pub fn sink(cx: &App) -> EventSink {
    hub(cx).read(cx).sink.clone()
}

/// Puts a message of the app's own into a session's terminal, through the same handler.
pub fn write(session_id: &str, text: String, cx: &App) {
    sink(cx)(Event::SshData {
        session_id: session_id.to_string(),
        data: text,
    });
}

/// Sends a session's output to `output`, replacing any earlier handler. Do this before
/// connecting, or the first bytes are lost.
pub fn register_output(session_id: &str, output: Output, cx: &App) {
    let route = Route {
        output: Mutex::new(output),
        dirty: AtomicBool::new(false),
    };
    lock(&hub(cx).read(cx).routes).insert(session_id.to_string(), Arc::new(route));
}

pub fn unregister_output(session_id: &str, cx: &App) {
    lock(&hub(cx).read(cx).routes).remove(session_id);
}

/// Call at the start of the terminal's render, before reading its content. Until then no further
/// `Output` event is sent, which caps redraws at one per frame.
pub fn output_drawn(session_id: &str, cx: &App) {
    if let Some(route) = lock(&hub(cx).read(cx).routes).get(session_id) {
        route.dirty.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::pin::pin;
    use std::sync::atomic::Ordering;
    use std::sync::{Arc, Mutex};
    use std::task::{Context, Poll, Waker};

    use shellferry_core::events::Event;

    use super::{lock, sink_for, AppEvent, Bus, Route, Routes};

    fn queued(bus: &Bus<AppEvent>) -> usize {
        match pin!(bus.recv()).poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(events) => events.len(),
            Poll::Pending => 0,
        }
    }

    #[test]
    fn output_wakes_the_ui_once_until_drawn() {
        let routes = Routes::default();
        let bus = Bus::new();
        let text = Arc::new(Mutex::new(String::new()));
        let seen = text.clone();
        lock(&routes).insert(
            "a".into(),
            Arc::new(Route {
                output: Mutex::new(Box::new(move |data| lock(&seen).push_str(&data))),
                dirty: Default::default(),
            }),
        );
        let sink = sink_for(routes.clone(), bus.clone());
        let send = |data: &str| {
            sink(Event::SshData {
                session_id: "a".into(),
                data: data.into(),
            })
        };

        send("x");
        send("y");
        assert_eq!(queued(&bus), 1);
        lock(&routes)["a"].dirty.store(false, Ordering::SeqCst);
        send("z");
        assert_eq!(queued(&bus), 1);
        assert_eq!(*lock(&text), "xyz");
    }
}
