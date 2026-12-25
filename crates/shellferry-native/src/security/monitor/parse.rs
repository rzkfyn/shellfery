//! One `/proc` record from `probe.sh`, and the differences between two of them.

use std::collections::HashMap;

#[derive(Default, Clone, Debug, PartialEq)]
pub struct Disk {
    pub mount: String,
    pub used_kb: u64,
    pub total_kb: u64,
}

#[derive(Default, Clone, Debug)]
pub struct Record {
    pub os: String,
    pub uptime_secs: Option<u64>,
    pub load: Option<[String; 3]>,
    /// (all ticks, idle ticks)
    pub cpu: Option<(u64, u64)>,
    /// MemTotal, MemAvailable, SwapTotal, SwapFree in kB.
    pub mem: [Option<u64>; 4],
    /// Bytes received and sent over the real interfaces.
    pub net: Option<(u64, u64)>,
    /// pid -> (name, user + system ticks)
    pub procs: HashMap<u32, (String, u64)>,
    /// Only every few records carries the disks.
    pub disks: Option<Vec<Disk>>,
}

#[derive(Default, Clone, Debug, PartialEq)]
pub struct Sample {
    pub cpu_percent: Option<f32>,
    pub net_in: Option<u64>,
    pub net_out: Option<u64>,
    /// (name, percent of the whole machine), busiest first.
    pub busiest: Vec<(String, f32)>,
}

const BUSIEST: usize = 3;

fn number(text: &str) -> Option<u64> {
    text.trim().parse().ok()
}

/// Loopback and container plumbing would count the same traffic twice.
fn real_interface(name: &str) -> bool {
    name != "lo"
        && !["veth", "docker", "br-", "virbr"]
            .iter()
            .any(|p| name.starts_with(p))
}

fn parse_proc(line: &str) -> Option<(u32, String, u64)> {
    // The name is in parentheses and may itself contain spaces and ")".
    let open = line.find('(')?;
    let close = line.rfind(')')?;
    let pid = line[..open].trim().parse().ok()?;
    let name = line.get(open + 1..close)?.to_string();
    let mut fields = line[close + 1..].split_whitespace().skip(11);
    let user: u64 = fields.next()?.parse().ok()?;
    let system: u64 = fields.next()?.parse().ok()?;
    Some((pid, name, user.saturating_add(system)))
}

fn parse_disk(line: &str) -> Option<Disk> {
    let mut fields = line.split_whitespace();
    let device = fields.next()?;
    let total_kb = fields.next()?.parse().ok()?;
    let used_kb = fields.next()?.parse().ok()?;
    let mount = fields.skip(2).collect::<Vec<_>>().join(" ");
    let real = mount == "/" || (device.starts_with("/dev/") && !device.starts_with("/dev/loop"));
    (real && total_kb > 0 && !mount.is_empty()).then_some(Disk {
        mount,
        used_kb,
        total_kb,
    })
}

impl Record {
    /// The lines between `@begin` and `@end`. Anything missing or malformed stays empty.
    pub fn parse<'a>(lines: impl IntoIterator<Item = &'a str>) -> Self {
        let mut record = Record::default();
        let mut devices = Vec::new();
        for line in lines {
            let (tag, rest) = line.split_once(' ').unwrap_or((line, ""));
            match tag {
                "os" => record.os = rest.trim().to_string(),
                "uptime" => {
                    record.uptime_secs = rest.split('.').next().and_then(number);
                }
                "load" => {
                    let mut fields = rest.split_whitespace().map(String::from);
                    if let (Some(a), Some(b), Some(c)) =
                        (fields.next(), fields.next(), fields.next())
                    {
                        record.load = Some([a, b, c]);
                    }
                }
                "cpu" => {
                    // user nice system idle iowait irq softirq steal; guest is in user already.
                    let ticks: Vec<u64> =
                        rest.split_whitespace().take(8).filter_map(number).collect();
                    if ticks.len() >= 4 {
                        let idle = ticks[3] + ticks.get(4).copied().unwrap_or(0);
                        record.cpu = Some((ticks.iter().sum(), idle));
                    }
                }
                "mem" => {
                    let mut fields = rest.split_whitespace();
                    let index = match fields.next() {
                        Some("MemTotal") => 0,
                        Some("MemAvailable") => 1,
                        Some("SwapTotal") => 2,
                        Some("SwapFree") => 3,
                        _ => continue,
                    };
                    record.mem[index] = fields.next().and_then(number);
                }
                "net" => {
                    let Some((name, counters)) = rest.split_once(':') else {
                        continue;
                    };
                    if !real_interface(name.trim()) {
                        continue;
                    }
                    let counters: Vec<&str> = counters.split_whitespace().collect();
                    let received = counters.first().and_then(|t| number(t));
                    let sent = counters.get(8).and_then(|t| number(t));
                    if let (Some(received), Some(sent)) = (received, sent) {
                        let net = record.net.get_or_insert((0, 0));
                        net.0 = net.0.saturating_add(received);
                        net.1 = net.1.saturating_add(sent);
                    }
                }
                "proc" => {
                    if let Some((pid, name, ticks)) = parse_proc(rest) {
                        record.procs.insert(pid, (name, ticks));
                    }
                }
                "df" => {
                    let device = rest.split_whitespace().next().unwrap_or_default();
                    // A device mounted twice is one disk.
                    if let Some(disk) = parse_disk(rest) {
                        if !devices.contains(&device) {
                            devices.push(device);
                            record.disks.get_or_insert_default().push(disk);
                        }
                    }
                }
                _ => {}
            }
        }
        record
    }
}

/// Rates and percentages since `before`, `seconds` ago. A counter that went backwards (reboot,
/// interface reset) gives no value rather than a wrong one.
pub fn compare(before: &Record, now: &Record, seconds: f64) -> Sample {
    let mut sample = Sample::default();
    let total = match (before.cpu, now.cpu) {
        (Some(a), Some(b)) => b.0.checked_sub(a.0).filter(|&t| t > 0).inspect(|&total| {
            sample.cpu_percent = b
                .1
                .checked_sub(a.1)
                .filter(|&idle| idle <= total)
                .map(|idle| (total - idle) as f32 * 100. / total as f32);
        }),
        _ => None,
    };
    if let (Some(a), Some(b), true) = (before.net, now.net, seconds > 0.) {
        let rate = |a: u64, b: u64| b.checked_sub(a).map(|d| (d as f64 / seconds) as u64);
        sample.net_in = rate(a.0, b.0);
        sample.net_out = rate(a.1, b.1);
    }
    if let Some(total) = total {
        sample.busiest = now
            .procs
            .iter()
            .filter_map(|(pid, (name, ticks))| {
                let (old_name, old) = before.procs.get(pid)?;
                // A reused pid is a different process.
                let used = ticks.checked_sub(*old).filter(|_| old_name == name)?;
                Some((name.clone(), used as f32 * 100. / total as f32))
            })
            .filter(|(_, percent)| *percent > 0.)
            .collect();
        sample
            .busiest
            .sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        sample.busiest.truncate(BUSIEST);
    }
    sample
}

#[cfg(test)]
mod tests {
    use super::{compare, Disk, Record};

    const FIRST: &str = "os Example Linux 1
uptime 90061.5 100.0
load 0.11 0.13 0.10
cpu  100 0 100 800 0 0 0 0 0 0
mem MemTotal       2000 kB
mem MemAvailable    500 kB
net     lo: 999 1 0 0 0 0 0 0 999 1 0 0 0 0 0 0
net   eth0: 1000 1 0 0 0 0 0 0 2000 1 0 0 0 0 0 0
proc 7 (a) (b) S 1 7 7 0 -1 0 0 0 0 0 10 10 0 0
proc 8 (idle) S 1 8 8 0 -1 0 0 0 0 0 5 5 0 0
proc garbage
df Filesystem 1024-blocks Used Available Capacity Mounted on
df /dev/vda1 1000 380 620 38% /
df /dev/vda1 1000 380 620 38% /bind
df tmpfs 500 0 500 0% /run
df /dev/loop0 10 10 0 100% /snap/x";

    const SECOND: &str = "cpu  150 0 150 900 0 0 0 0 0 0
net   eth0: 5000 1 0 0 0 0 0 0 100 1 0 0 0 0 0 0
proc 7 (a) (b) S 1 7 7 0 -1 0 0 0 0 0 50 20 0 0
proc 8 (other) S 1 8 8 0 -1 0 0 0 0 0 90 90 0 0";

    #[test]
    fn reads_a_record() {
        let record = Record::parse(FIRST.lines());
        assert_eq!(record.os, "Example Linux 1");
        assert_eq!(record.uptime_secs, Some(90061));
        assert_eq!(record.cpu, Some((1000, 800)));
        assert_eq!(record.mem, [Some(2000), Some(500), None, None]);
        assert_eq!(record.net, Some((1000, 2000)));
        assert_eq!(record.procs[&7], ("a) (b".to_string(), 20));
        assert_eq!(
            record.disks,
            Some(vec![Disk {
                mount: "/".into(),
                used_kb: 380,
                total_kb: 1000
            }])
        );
    }

    #[test]
    fn differences_skip_reset_counters_and_reused_pids() {
        let sample = compare(
            &Record::parse(FIRST.lines()),
            &Record::parse(SECOND.lines()),
            2.,
        );
        assert_eq!(sample.cpu_percent, Some(50.));
        assert_eq!(sample.net_in, Some(2000));
        // The sent counter went backwards.
        assert_eq!(sample.net_out, None);
        assert_eq!(sample.busiest, [("a) (b".to_string(), 25.)]);
    }

    #[test]
    fn missing_fields_give_no_values() {
        let empty = Record::parse(["cpu x", "mem", "net eth0"]);
        assert!(empty.cpu.is_none() && empty.net.is_none() && empty.disks.is_none());
        let sample = compare(&empty, &Record::parse(FIRST.lines()), 2.);
        assert_eq!(sample, Default::default());
    }
}
