//! The Monitor side panel. A probe runs only while the panel is open, the session is connected
//! and the app is unlocked; closing its channel ends it on the server.

mod parse;

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::Sizable as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use shellferry_core::session::SessionManager;

use self::parse::{compare, Disk, Record, Sample};
use super::guard;
use super::remote::{script, Exec, Lines};
use super::widgets;
use crate::common::bus::Bus;
use crate::common::state::{self, Panel, Status};
use crate::common::theme;

const PROBE: &str = include_str!("probe.sh");
const INTERVAL: Duration = Duration::from_secs(2);
/// A probe that says nothing for this long is stuck.
const SILENCE: Duration = Duration::from_secs(60);
const HISTORY: usize = 60;

enum Message {
    Record(Box<Record>, Instant),
    Unsupported,
    Ended(Option<String>),
}

struct Running {
    session: String,
    stop: Arc<AtomicBool>,
}

#[derive(Default)]
struct Shown {
    record: Option<(Record, Instant)>,
    sample: Sample,
    disks: Vec<Disk>,
    cpu_history: VecDeque<f32>,
    unsupported: bool,
    error: Option<String>,
}

pub struct MonitorPanel {
    running: Option<Running>,
    shown: Shown,
}

fn watch(sessions: &SessionManager, id: &str, stop: &AtomicBool, bus: &Bus<Message>) {
    let result = (|| -> Result<(), String> {
        let mut exec = Exec::open(sessions, id, "sh -s")?;
        exec.send(&script(PROBE))?;
        let mut lines = Lines::default();
        let mut record = Vec::new();
        let mut heard = Instant::now();
        let mut spoke = false;
        while !stop.load(Ordering::SeqCst) {
            let open = exec.poll(&mut lines)?;
            for line in lines.take() {
                spoke = true;
                match line.as_str() {
                    "@unsupported" => {
                        bus.send(Message::Unsupported);
                        return Ok(());
                    }
                    "@begin" => record.clear(),
                    "@end" => {
                        let parsed = Record::parse(record.iter().map(String::as_str));
                        bus.send(Message::Record(Box::new(parsed), Instant::now()));
                        lines.reset_total();
                        let next = Instant::now() + INTERVAL;
                        while Instant::now() < next && !stop.load(Ordering::SeqCst) {
                            thread::sleep(Duration::from_millis(100));
                        }
                        if !stop.load(Ordering::SeqCst) {
                            exec.send(b"\n")?;
                        }
                        heard = Instant::now();
                    }
                    _ => record.push(line),
                }
            }
            if !open {
                // No `sh` there at all, as with PowerShell or cmd.
                if !spoke {
                    bus.send(Message::Unsupported);
                    return Ok(());
                }
                return Err("The monitor script stopped".into());
            }
            if heard.elapsed() > SILENCE {
                return Err("The server stopped answering".into());
            }
        }
        exec.finish().map(drop)
    })();
    bus.send(Message::Ended(result.err()));
}

impl MonitorPanel {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Self {
        cx.observe(&state::entity(cx), |view, _, cx| view.follow(cx))
            .detach();
        let security = guard::entity(cx);
        cx.observe(&security, |view, _, cx| view.follow(cx))
            .detach();
        Self {
            running: None,
            shown: Shown::default(),
        }
    }

    /// Starts or stops the probe to match what is on screen.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let state = state::read(cx);
        let wanted = (state.panel == Some(Panel::Monitor) && !guard::is_locked(cx))
            .then(|| state.active_session())
            .flatten()
            .filter(|s| s.status == Status::Connected)
            .map(|s| s.id().to_string());
        if wanted.as_deref() != self.running.as_ref().map(|r| r.session.as_str()) {
            self.stop();
            self.shown = Shown::default();
            if let Some(session) = wanted {
                self.start(session, cx);
            }
            cx.notify();
        }
    }

    fn stop(&mut self) {
        if let Some(running) = self.running.take() {
            running.stop.store(true, Ordering::SeqCst);
        }
    }

    fn start(&mut self, session: String, cx: &mut Context<Self>) {
        let stop = Arc::new(AtomicBool::new(false));
        self.running = Some(Running {
            session: session.clone(),
            stop: stop.clone(),
        });
        self.shown = Shown::default();
        let (sessions, bus) = (state::core(cx).sessions, Bus::new());
        let (sender, stopped) = (bus.clone(), stop.clone());
        thread::spawn(move || watch(&sessions, &session, &stopped, &sender));
        cx.spawn(async move |view, cx| loop {
            for message in bus.recv().await {
                let done = matches!(message, Message::Ended(_) | Message::Unsupported);
                // A stopped probe's late records belong to another session.
                if stop.load(Ordering::SeqCst)
                    || view.update(cx, |view, cx| view.take(message, cx)).is_err()
                    || done
                {
                    return;
                }
            }
        })
        .detach();
    }

    fn take(&mut self, message: Message, cx: &mut Context<Self>) {
        let shown = &mut self.shown;
        match message {
            Message::Record(record, at) => {
                if let Some((before, then)) = &shown.record {
                    shown.sample = compare(before, &record, at.duration_since(*then).as_secs_f64());
                }
                if let Some(cpu) = shown.sample.cpu_percent {
                    if shown.cpu_history.len() == HISTORY {
                        shown.cpu_history.pop_front();
                    }
                    shown.cpu_history.push_back(cpu);
                }
                if let Some(disks) = &record.disks {
                    shown.disks = disks.clone();
                }
                shown.record = Some((*record, at));
            }
            Message::Unsupported => shown.unsupported = true,
            Message::Ended(error) => shown.error = error,
        }
        cx.notify();
    }

    fn retry(&mut self, cx: &mut Context<Self>) {
        self.stop();
        self.follow(cx);
    }
}

fn uptime(seconds: u64) -> String {
    let (days, hours, minutes) = (seconds / 86400, seconds / 3600 % 24, seconds / 60 % 60);
    match (days, hours) {
        (0, 0) => format!("{minutes} min"),
        (0, _) => format!("{hours} h {minutes} min"),
        _ => format!("{days} d {hours} h"),
    }
}

fn gigabytes(kb: u64) -> String {
    format!("{:.1}", kb as f64 / (1024. * 1024.))
}

fn rate(bytes: Option<u64>) -> String {
    match bytes {
        None => "--".into(),
        Some(b) if b < 1024 => format!("{b} B/s"),
        Some(b) if b < 1 << 20 => format!("{:.0} KB/s", b as f64 / 1024.),
        Some(b) => format!("{:.1} MB/s", b as f64 / (1 << 20) as f64),
    }
}

fn pair(label: impl Into<SharedString>, value: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .flex()
        .justify_between()
        .gap_2()
        .child(widgets::muted(label, cx).min_w_0().truncate())
        .child(div().flex_shrink_0().child(value.into()))
}

fn titled(title: impl Into<SharedString>, value: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .justify_between()
        .gap_2()
        .font_weight(FontWeight::SEMIBOLD)
        .child(div().min_w_0().truncate().child(title.into()))
        .child(value.into())
}

fn bar(part: u64, whole: u64, cx: &App) -> Div {
    let share = part as f32 / whole.max(1) as f32;
    div()
        .w_full()
        .h(px(5.))
        .rounded_full()
        .bg(rgb(theme::current(cx).ui.line))
        .child(
            div()
                .h_full()
                .rounded_full()
                .w(relative(share.clamp(0., 1.)))
                .bg(rgb(if share > 0.9 {
                    theme::current(cx).ui.danger
                } else {
                    theme::current(cx).ui.accent
                })),
        )
}

fn percent(part: u64, whole: u64) -> String {
    format!("{:.0}%", part as f64 * 100. / whole.max(1) as f64)
}

fn sparkline(history: Vec<f32>, cx: &App) -> impl IntoElement {
    let line = theme::current(cx).ui.accent;
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            if history.len() < 2 {
                return;
            }
            let mut path = PathBuilder::stroke(px(1.5));
            let step = bounds.size.width / (HISTORY - 1) as f32;
            for (i, value) in history.iter().enumerate() {
                // The newest value sits at the right edge.
                let slot = (HISTORY - history.len() + i) as f32;
                let at = point(
                    bounds.left() + step * slot,
                    bounds.bottom() - bounds.size.height * (value / 100.).clamp(0., 1.),
                );
                if i == 0 {
                    path.move_to(at);
                } else {
                    path.line_to(at);
                }
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, rgb(line));
            }
        },
    )
    .w_full()
    .h(px(40.))
}

impl MonitorPanel {
    fn body(&self, cx: &mut Context<Self>) -> AnyElement {
        let shown = &self.shown;
        let note = |text: &'static str| {
            div()
                .p_3()
                .child(widgets::muted(text, cx))
                .into_any_element()
        };
        if shown.unsupported {
            return note("This server is not supported. Monitor needs Linux.");
        }
        if let Some(error) = &shown.error {
            return div()
                .p_3()
                .flex()
                .flex_col()
                .gap_2()
                .child(widgets::error_box(error.clone(), cx))
                .child(
                    Button::new("monitor-retry")
                        .small()
                        .label("Try again")
                        .on_click(cx.listener(|view, _, _, cx| view.retry(cx))),
                )
                .into_any_element();
        }
        if self.running.is_none() {
            return note("Monitoring starts when the session is connected.");
        }
        let Some((record, _)) = &shown.record else {
            return div()
                .p_3()
                .flex()
                .gap_2()
                .child(Spinner::new())
                .child("Reading the server…")
                .into_any_element();
        };
        let line = rgb(theme::current(cx).ui.line);
        let section = || {
            div()
                .flex()
                .flex_col()
                .gap_1()
                .p_3()
                .border_b_1()
                .border_color(line)
        };
        let [total, available, swap_total, swap_free] = record.mem;
        let memory = total.zip(available).map(|(t, a)| (t.saturating_sub(a), t));
        let swap = swap_total.zip(swap_free).map(|(t, f)| t.saturating_sub(f));
        let sample = &shown.sample;

        div()
            .id("monitor-body")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(
                section()
                    .child(pair("System", record.os.clone(), cx))
                    .children(record.uptime_secs.map(|s| pair("Uptime", uptime(s), cx)))
                    .children(
                        record
                            .load
                            .as_ref()
                            .map(|l| pair("Load", l.join(" / "), cx)),
                    ),
            )
            .child(
                section()
                    .child(titled(
                        "CPU",
                        sample
                            .cpu_percent
                            .map_or("--".into(), |c| format!("{c:.0}%")),
                    ))
                    .child(sparkline(shown.cpu_history.iter().copied().collect(), cx)),
            )
            .children(memory.map(|(used, total)| {
                section()
                    .child(titled("RAM", percent(used, total)))
                    .child(bar(used, total, cx))
                    .child(pair(
                        format!("{} of {} GB", gigabytes(used), gigabytes(total)),
                        swap.map_or(String::new(), |s| format!("swap {} GB", gigabytes(s))),
                        cx,
                    ))
            }))
            .when(!shown.disks.is_empty(), |body| {
                body.child(section().children(shown.disks.iter().map(|disk| {
                    let title = if shown.disks.len() == 1 {
                        "Disk".to_string()
                    } else {
                        format!("Disk {}", disk.mount)
                    };
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(titled(title, percent(disk.used_kb, disk.total_kb)))
                        .child(bar(disk.used_kb, disk.total_kb, cx))
                        .child(widgets::muted(
                            format!(
                                "{} of {} GB",
                                gigabytes(disk.used_kb),
                                gigabytes(disk.total_kb)
                            ),
                            cx,
                        ))
                })))
            })
            .child(
                section()
                    .child(titled("Network", ""))
                    .child(pair("In", rate(sample.net_in), cx))
                    .child(pair("Out", rate(sample.net_out), cx)),
            )
            .child(
                section().child(titled("Busiest", "")).children(
                    sample
                        .busiest
                        .iter()
                        .map(|(name, used)| pair(name.clone(), format!("{used:.1}%"), cx)),
                ),
            )
            .child(div().p_3().child(widgets::muted(
                "Monitoring stops when this panel is closed.",
                cx,
            )))
            .into_any_element()
    }
}

impl Render for MonitorPanel {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let line = theme::current(cx).ui.line;
        div()
            .size_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_1()
                    .border_b_1()
                    .border_color(rgb(line))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(widgets::icon(
                        IconName::Activity,
                        theme::current(cx).ui.accent,
                    ))
                    .child(div().flex_1().child("Server Monitor"))
                    .child(
                        Button::new("close-monitor")
                            .ghost()
                            .xsmall()
                            .icon(IconName::X)
                            .tooltip("Close server monitor")
                            .on_click(|_, _, cx| state::update(cx, |s| s.panel = None)),
                    ),
            )
            .child(self.body(cx))
    }
}
