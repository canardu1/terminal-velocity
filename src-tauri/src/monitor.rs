//! Monitor in tempo reale: una connessione ssh persistente che stampa
//! contatori /proc ogni 2s; qui parsing + calcolo delta.

use serde::Serialize;
use std::collections::HashMap;

/// Ciclo remoto: è un contratto con `parse_block`.
pub const REMOTE_SCRIPT: &str = r#"[ -r /proc/stat ] || { echo "@@ERR nolinux"; exit 3; }
while :; do
  echo "@@BEGIN" || exit 0
  echo "HOST $(hostname)"
  echo "NPROC $(nproc 2>/dev/null || echo 1)"
  awk '{print "UPTIME",$1}' /proc/uptime
  awk '{print "LOAD",$1,$2,$3}' /proc/loadavg
  head -1 /proc/stat
  awk '/^(MemTotal|MemAvailable|SwapTotal|SwapFree):/{print "MEM",$1,$2}' /proc/meminfo
  awk 'NR>2{gsub(":"," ");print "NET",$1,$2,$10}' /proc/net/dev
  df -P -k -x tmpfs -x devtmpfs -x overlay -x squashfs 2>/dev/null | awk 'NR>1{m=$6;for(i=7;i<=NF;i++)m=m" "$i;print "DISK",$2,$4,$5,m}'
  echo "@@PS"
  cat /proc/[0-9]*/stat 2>/dev/null
  echo "@@END" || exit 0
  sleep 2
done
"#;

/// Opzioni ssh del monitor (precedono quelle dell'host): niente port forwarding
/// dell'host su una connessione che resta aperta, e caduta rilevata in ~20s.
pub const SSH_OPTS: &[&str] = &[
    "-o", "ClearAllForwardings=yes",
    "-o", "ServerAliveInterval=10",
    "-o", "ServerAliveCountMax=2",
];

const ERR_NOLINUX: &str = "Monitor non supportato: serve un server Linux";
const PAGE_KB: u64 = 4;
const TOP_PROCS: usize = 8;

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct MonDisk {
    pub mount: String,
    pub size_kb: u64,
    pub avail_kb: u64,
    pub used_pct: u8,
}

#[derive(Serialize, Clone, Debug)]
pub struct MonProc {
    pub pid: u32,
    pub name: String,
    pub cpu_pct: f64,
    pub rss_kb: u64,
}

#[derive(Serialize, Clone, Debug)]
pub struct Sample {
    pub hostname: String,
    pub uptime_secs: u64,
    pub load: [f64; 3],
    pub nproc: u32,
    pub cpu_pct: f64,
    pub mem_total_kb: u64,
    pub mem_avail_kb: u64,
    pub swap_total_kb: u64,
    pub swap_free_kb: u64,
    pub net_rx_bps: f64,
    pub net_tx_bps: f64,
    pub disks: Vec<MonDisk>,
    pub procs: Vec<MonProc>,
}

#[derive(Clone, Debug, Default)]
pub struct Raw {
    pub hostname: String,
    pub nproc: u32,
    pub uptime: f64,
    pub load: [f64; 3],
    pub cpu_total: u64,
    pub cpu_idle: u64,
    pub mem_total_kb: u64,
    pub mem_avail_kb: u64,
    pub swap_total_kb: u64,
    pub swap_free_kb: u64,
    pub net_rx: u64,
    pub net_tx: u64,
    pub disks: Vec<MonDisk>,
    /// pid → (nome, utime+stime ticks, rss_kb)
    pub procs: HashMap<u32, (String, u64, u64)>,
}

fn num<T: std::str::FromStr + Default>(s: Option<&str>) -> T {
    s.and_then(|x| x.parse().ok()).unwrap_or_default()
}

fn parse_proc(line: &str) -> Option<(u32, String, u64, u64)> {
    let open = line.find('(')?;
    let close = line.rfind(')')?;
    if close < open {
        return None;
    }
    let pid: u32 = line[..open].trim().parse().ok()?;
    let name = line[open + 1..close].to_string();
    let rest: Vec<&str> = line[close + 1..].split_whitespace().collect();
    let utime: u64 = rest.get(11)?.parse().ok()?;
    let stime: u64 = rest.get(12)?.parse().ok()?;
    let rss: u64 = rest.get(21)?.parse().ok()?;
    Some((pid, name, utime + stime, rss * PAGE_KB))
}

pub fn parse_block(lines: &[String]) -> Result<Raw, String> {
    let mut r = Raw { nproc: 1, ..Default::default() };
    let mut in_ps = false;
    for line in lines {
        let l = line.trim_end();
        // nella sezione processi i nomi (comm) possono contenere qualsiasi testo: niente marker lì
        if !in_ps {
            if l.starts_with("@@ERR") {
                return Err(ERR_NOLINUX.into());
            }
            match l {
                "@@BEGIN" | "@@END" => continue,
                "@@PS" => {
                    in_ps = true;
                    continue;
                }
                _ => {}
            }
        }
        if in_ps {
            if l == "@@END" {
                continue;
            }
            if let Some((pid, name, ticks, rss)) = parse_proc(l) {
                r.procs.insert(pid, (name, ticks, rss));
            }
            continue;
        }
        let mut it = l.split_whitespace();
        match it.next() {
            Some("HOST") => r.hostname = it.collect::<Vec<_>>().join(" "),
            Some("NPROC") => r.nproc = num::<u32>(it.next()).max(1),
            Some("UPTIME") => r.uptime = num(it.next()),
            Some("LOAD") => {
                for i in 0..3 {
                    r.load[i] = num(it.next());
                }
            }
            Some("cpu") => {
                let v: Vec<u64> = it.take(8).map(|x| x.parse().unwrap_or(0)).collect();
                r.cpu_total = v.iter().sum();
                r.cpu_idle = v.get(3).copied().unwrap_or(0) + v.get(4).copied().unwrap_or(0);
            }
            Some("MEM") => {
                let key = it.next().unwrap_or("");
                let val: u64 = num(it.next());
                match key {
                    "MemTotal:" => r.mem_total_kb = val,
                    "MemAvailable:" => r.mem_avail_kb = val,
                    "SwapTotal:" => r.swap_total_kb = val,
                    "SwapFree:" => r.swap_free_kb = val,
                    _ => {}
                }
            }
            Some("NET") => {
                let iface = it.next().unwrap_or("");
                // formato: NET <iface> <rx_bytes> <tx_bytes>
                if iface != "lo" {
                    r.net_rx += num::<u64>(it.next());
                    r.net_tx += num::<u64>(it.next());
                }
            }
            Some("DISK") => {
                let size_kb = num(it.next());
                let avail_kb = num(it.next());
                let used_pct = num(it.next().map(|p| p.trim_end_matches('%')));
                let mount = it.collect::<Vec<_>>().join(" ");
                if !mount.is_empty() {
                    r.disks.push(MonDisk { mount, size_kb, avail_kb, used_pct });
                }
            }
            _ => {}
        }
    }
    Ok(r)
}

pub fn diff(prev: &Raw, cur: &Raw) -> Sample {
    let elapsed = cur.uptime - prev.uptime;
    let rate = |a: u64, b: u64| if elapsed > 0.0 { b.saturating_sub(a) as f64 / elapsed } else { 0.0 };
    let d_total = cur.cpu_total.saturating_sub(prev.cpu_total);
    let d_idle = cur.cpu_idle.saturating_sub(prev.cpu_idle);
    let cpu_pct = if d_total > 0 {
        100.0 * (1.0 - d_idle as f64 / d_total as f64)
    } else {
        0.0
    };
    let core_ticks = d_total as f64 / cur.nproc.max(1) as f64;
    let mut procs: Vec<MonProc> = cur
        .procs
        .iter()
        .filter_map(|(pid, (name, ticks, rss))| {
            let (_, pticks, _) = prev.procs.get(pid)?;
            let d = ticks.saturating_sub(*pticks) as f64;
            let cpu_pct = if core_ticks > 0.0 { d / core_ticks * 100.0 } else { 0.0 };
            Some(MonProc { pid: *pid, name: name.clone(), cpu_pct, rss_kb: *rss })
        })
        .collect();
    procs.sort_by(|a, b| {
        b.cpu_pct
            .partial_cmp(&a.cpu_pct)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(b.rss_kb.cmp(&a.rss_kb))
    });
    procs.truncate(TOP_PROCS);
    Sample {
        hostname: cur.hostname.clone(),
        uptime_secs: cur.uptime as u64,
        load: cur.load,
        nproc: cur.nproc,
        cpu_pct: cpu_pct.clamp(0.0, 100.0),
        mem_total_kb: cur.mem_total_kb,
        mem_avail_kb: cur.mem_avail_kb,
        swap_total_kb: cur.swap_total_kb,
        swap_free_kb: cur.swap_free_kb,
        net_rx_bps: rate(prev.net_rx, cur.net_rx),
        net_tx_bps: rate(prev.net_tx, cur.net_tx),
        disks: cur.disks.clone(),
        procs,
    }
}

// --- Processo ssh persistente ---

use crate::ops;
use crate::store::Host;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, Stdio};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter};

/// Tipo proprio (non alias): Tauri indicizza lo state per tipo e `ops::Tunnels`
/// ha la stessa forma `Arc<Mutex<HashMap<String, Child>>>`.
#[derive(Clone)]
pub struct Monitors(Arc<Mutex<HashMap<String, Child>>>);

impl std::ops::Deref for Monitors {
    type Target = Mutex<HashMap<String, Child>>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

pub fn new_monitors() -> Monitors {
    Monitors(Arc::new(Mutex::new(HashMap::new())))
}

pub enum Event {
    Sample(Sample),
    Fatal(String),
}

/// Macchina a stati sulle righe dello stream remoto. I marker contano solo nella
/// posizione attesa: i nomi dei processi (sezione @@PS) possono contenere "@@…".
pub struct StreamParser {
    prev: Option<Raw>,
    block: Option<Vec<String>>,
    started: bool,
}

impl StreamParser {
    pub fn new() -> Self {
        Self { prev: None, block: None, started: false }
    }

    pub fn feed(&mut self, line: String) -> Option<Event> {
        if !self.started && line.starts_with("@@ERR") {
            return Some(Event::Fatal(ERR_NOLINUX.into()));
        }
        let Some(block) = self.block.as_mut() else {
            if line == "@@BEGIN" {
                self.block = Some(Vec::new());
                self.started = true;
            }
            return None;
        };
        if line != "@@END" {
            block.push(line);
            return None;
        }
        let block = self.block.take().unwrap_or_default();
        let cur = parse_block(&block).ok()?;
        if cur.uptime <= 0.0 || cur.cpu_total == 0 {
            return None; // blocco troncato/vuoto: non sostituisce il precedente
        }
        let ev = self.prev.as_ref().map(|p| Event::Sample(diff(p, &cur)));
        self.prev = Some(cur);
        ev
    }
}

/// Avvia il monitor con l'id scelto dal client (che registra i listener PRIMA).
/// Eventi: `monitor:{id}:sample` (Sample), `monitor:{id}:exit` (String).
pub fn start(app: AppHandle, monitors: &Monitors, host: &Host, id: String) -> Result<(), String> {
    uuid::Uuid::parse_str(&id).map_err(|_| "id monitor non valido".to_string())?;
    let mut cmd = ops::ssh_command(host, SSH_OPTS);
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = cmd.spawn().map_err(|e| format!("spawn ssh: {e}"))?;
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(REMOTE_SCRIPT.as_bytes());
        // drop → EOF: `sh -s` esegue lo script
    }
    let stdout = child.stdout.take().ok_or("stdout ssh mancante")?;
    let stderr = child.stderr.take().ok_or("stderr ssh mancante")?;
    monitors
        .lock()
        .map_err(|e| e.to_string())?
        .insert(id.clone(), child);

    // stderr letto in parallelo: se si riempie la pipe, ssh si blocca
    let err_buf = Arc::new(Mutex::new(String::new()));
    let err_thread = {
        let err_buf = err_buf.clone();
        std::thread::spawn(move || {
            let mut s = String::new();
            let _ = BufReader::new(stderr).read_to_string(&mut s);
            if let Ok(mut b) = err_buf.lock() {
                *b = s;
            }
        })
    };

    let monitors = monitors.clone();
    std::thread::spawn(move || {
        let mut parser = StreamParser::new();
        let mut fatal: Option<String> = None;
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            match parser.feed(line) {
                Some(Event::Sample(s)) => {
                    let _ = app.emit(&format!("monitor:{id}:sample"), s);
                }
                Some(Event::Fatal(m)) => {
                    fatal = Some(m);
                    break;
                }
                None => {}
            }
        }
        // fine stream: ripulisci e spiega perché
        if let Some(mut c) = monitors.lock().ok().and_then(|mut m| m.remove(&id)) {
            let _ = c.kill();
            let _ = c.wait();
        }
        let _ = err_thread.join();
        let msg = fatal.unwrap_or_else(|| {
            let err = err_buf.lock().map(|s| s.clone()).unwrap_or_default();
            err.lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .last()
                .map(String::from)
                .unwrap_or_else(|| "Connessione chiusa".into())
        });
        let _ = app.emit(&format!("monitor:{id}:exit"), msg);
    });
    Ok(())
}

pub fn stop(monitors: &Monitors, id: &str) {
    let child = monitors.lock().ok().and_then(|mut m| m.remove(id));
    if let Some(mut c) = child {
        let _ = c.kill();
        let _ = c.wait();
    }
}

pub fn stop_all(monitors: &Monitors) {
    let all: Vec<Child> = match monitors.lock() {
        Ok(mut m) => m.drain().map(|(_, c)| c).collect(),
        Err(_) => return,
    };
    for mut c in all {
        let _ = c.kill();
        let _ = c.wait();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ps_line(pid: u32, name: &str, utime: u64, stime: u64, rss_pages: u64) -> String {
        // dopo ')' : state ppid pgrp session tty tpgid flags minflt cminflt majflt cmajflt utime stime ...
        let mut rest: Vec<String> = vec!["S".into()];
        for _ in 0..10 {
            rest.push("0".into());
        }
        rest.push(utime.to_string()); // [11]
        rest.push(stime.to_string()); // [12]
        for _ in 13..21 {
            rest.push("0".into());
        }
        rest.push(rss_pages.to_string()); // [21]
        rest.push("0".into());
        format!("{pid} ({name}) {}", rest.join(" "))
    }

    fn block(total: u64, idle: u64, rx: u64, tx: u64, uptime: f64, ps: &[String]) -> Vec<String> {
        // cpu: user nice system idle iowait irq softirq steal guest guest_nice
        // total = somma primi 8; idle+iowait = idle (iowait 0)
        let user = total - idle;
        let mut v: Vec<String> = vec![
            "@@BEGIN".into(),
            "HOST web01".into(),
            "NPROC 4".into(),
            format!("UPTIME {uptime}"),
            "LOAD 0.42 0.38 0.35".into(),
            format!("cpu  {user} 0 0 {idle} 0 0 0 0 0 0"),
            "MEM MemTotal: 8000000".into(),
            "MEM MemAvailable: 2000000".into(),
            "MEM SwapTotal: 1000000".into(),
            "MEM SwapFree: 800000".into(),
            "NET lo 999999 999999".into(),
            format!("NET eth0 {rx} {tx}"),
            "DISK 52428800 7130317 86% /".into(),
            "DISK 1000 500 50% /mnt/My Disk".into(),
            "@@PS".into(),
        ];
        v.extend(ps.iter().cloned());
        v.push("@@END".into());
        v
    }

    #[test]
    fn parse_basic_fields() {
        let r = parse_block(&block(1000, 800, 0, 0, 100.0, &[])).unwrap();
        assert_eq!(r.hostname, "web01");
        assert_eq!(r.nproc, 4);
        assert_eq!(r.load, [0.42, 0.38, 0.35]);
        assert_eq!(r.mem_total_kb, 8000000);
        assert_eq!(r.mem_avail_kb, 2000000);
        assert_eq!(r.swap_total_kb, 1000000);
        assert_eq!(r.swap_free_kb, 800000);
        assert_eq!(r.cpu_total, 1000);
        assert_eq!(r.cpu_idle, 800);
        assert_eq!(r.uptime, 100.0);
    }

    #[test]
    fn parse_net_skips_lo() {
        let r = parse_block(&block(1000, 800, 1234, 567, 100.0, &[])).unwrap();
        assert_eq!(r.net_rx, 1234);
        assert_eq!(r.net_tx, 567);
    }

    #[test]
    fn parse_disk_mount_with_spaces() {
        let r = parse_block(&block(1000, 800, 0, 0, 100.0, &[])).unwrap();
        assert_eq!(r.disks.len(), 2);
        assert_eq!(r.disks[0].mount, "/");
        assert_eq!(r.disks[0].used_pct, 86);
        assert_eq!(r.disks[0].size_kb, 52428800);
        assert_eq!(r.disks[0].avail_kb, 7130317);
        assert_eq!(r.disks[1].mount, "/mnt/My Disk");
    }

    #[test]
    fn parse_proc_name_with_spaces() {
        let ps = vec![ps_line(812, "php-fpm: pool www", 10, 5, 100), "garbage".into()];
        let r = parse_block(&block(1000, 800, 0, 0, 100.0, &ps)).unwrap();
        let p = &r.procs[&812];
        assert_eq!(p.0, "php-fpm: pool www");
        assert_eq!(p.1, 15);
        assert_eq!(p.2, 400);
        assert_eq!(r.procs.len(), 1);
    }

    #[test]
    fn parse_err_line() {
        let e = parse_block(&["@@ERR nolinux".to_string()]).unwrap_err();
        assert!(e.contains("Linux"), "{e}");
    }

    #[test]
    fn diff_cpu_and_net() {
        let a = parse_block(&block(1000, 800, 1000, 0, 100.0, &[])).unwrap();
        let b = parse_block(&block(2000, 1300, 5000, 0, 102.0, &[])).unwrap();
        let s = diff(&a, &b);
        assert_eq!(s.cpu_pct, 50.0);
        assert_eq!(s.net_rx_bps, 2000.0);
        assert_eq!(s.hostname, "web01");
        assert_eq!(s.uptime_secs, 102);
        assert_eq!(s.disks.len(), 2);
    }

    #[test]
    fn diff_counter_reset_is_zero() {
        let a = parse_block(&block(1000, 800, 5000, 0, 100.0, &[])).unwrap();
        let b = parse_block(&block(2000, 1300, 100, 0, 102.0, &[])).unwrap();
        assert_eq!(diff(&a, &b).net_rx_bps, 0.0);
    }

    #[test]
    fn diff_proc_cpu_top() {
        let a = parse_block(&block(1000, 800, 0, 0, 100.0, &[
            ps_line(1, "busy", 100, 0, 10),
            ps_line(2, "idle", 50, 0, 20),
        ]))
        .unwrap();
        let b = parse_block(&block(2000, 1300, 0, 0, 102.0, &[
            ps_line(1, "busy", 200, 25, 10),
            ps_line(2, "idle", 50, 0, 20),
            ps_line(3, "new", 999, 0, 30),
        ]))
        .unwrap();
        let s = diff(&a, &b);
        assert_eq!(s.procs[0].pid, 1);
        assert_eq!(s.procs[0].cpu_pct, 50.0);
        assert_eq!(s.procs[0].rss_kb, 40);
        assert!(s.procs.iter().all(|p| p.pid != 3));
    }

    #[test]
    fn monitors_state_type_distinct_from_tunnels() {
        // Tauri indicizza lo state per tipo: due tipi uguali → panic all'avvio
        use std::any::TypeId;
        assert_ne!(TypeId::of::<Monitors>(), TypeId::of::<crate::ops::Tunnels>());
    }

    #[test]
    fn monitor_ssh_opts_clear_forwards() {
        assert!(SSH_OPTS.contains(&"ClearAllForwardings=yes"));
        assert!(SSH_OPTS.contains(&"ServerAliveInterval=10"));
    }

    fn debian_lines() -> Vec<String> {
        include_str!("testdata/monitor_debian.txt").lines().map(String::from).collect()
    }

    fn feed_all(p: &mut StreamParser, lines: &[String]) -> Vec<Event> {
        lines.iter().filter_map(|l| p.feed(l.clone())).collect()
    }

    #[test]
    fn stream_emits_from_second_block() {
        let mut p = StreamParser::new();
        let ev = feed_all(&mut p, &debian_lines());
        assert_eq!(ev.len(), 2, "3 blocchi → 2 campioni");
        assert!(ev.iter().all(|e| matches!(e, Event::Sample(_))));
    }

    #[test]
    fn stream_err_before_begin_is_fatal() {
        let mut p = StreamParser::new();
        match p.feed("@@ERR nolinux".into()) {
            Some(Event::Fatal(m)) => assert!(m.contains("Linux")),
            _ => panic!("atteso Fatal"),
        }
    }

    #[test]
    fn stream_ignores_spoofed_markers_in_ps() {
        let evil = vec![ps_line(66, "x", 1, 1, 1), "@@ERR nolinux".into(), "@@BEGIN".into()];
        let mut p = StreamParser::new();
        let mut ev = feed_all(&mut p, &block(1000, 800, 0, 0, 100.0, &evil));
        ev.extend(feed_all(&mut p, &block(2000, 1300, 0, 0, 102.0, &evil)));
        assert_eq!(ev.len(), 1);
        match &ev[0] {
            Event::Sample(s) => {
                assert_eq!(s.cpu_pct, 50.0);
                assert!(s.procs.iter().any(|p| p.pid == 66));
            }
            Event::Fatal(m) => panic!("falso fatal: {m}"),
        }
    }

    #[test]
    fn stream_skips_empty_block() {
        let mut p = StreamParser::new();
        let mut ev = feed_all(&mut p, &block(1000, 800, 0, 0, 100.0, &[]));
        ev.extend(feed_all(&mut p, &["@@BEGIN".into(), "@@END".into()]));
        ev.extend(feed_all(&mut p, &block(2000, 1300, 0, 0, 102.0, &[])));
        assert_eq!(ev.len(), 1);
        match &ev[0] {
            Event::Sample(s) => assert_eq!(s.cpu_pct, 50.0),
            _ => panic!(),
        }
    }

    /// Output vero di REMOTE_SCRIPT su Debian (container), 3 giri.
    #[test]
    fn parse_real_debian_output() {
        let text = include_str!("testdata/monitor_debian.txt");
        let blocks: Vec<Vec<String>> = text
            .split("@@BEGIN\n")
            .filter(|b| b.contains("@@END"))
            .map(|b| b.lines().map(String::from).collect())
            .collect();
        assert!(blocks.len() >= 2);
        let a = parse_block(&blocks[0]).unwrap();
        let b = parse_block(&blocks[1]).unwrap();
        assert_eq!(a.nproc, 2);
        assert_eq!(a.mem_total_kb, 2006608);
        assert_eq!(a.net_rx, 200);
        assert_eq!(a.net_tx, 42);
        assert!(!a.hostname.is_empty());
        assert!(!a.disks.is_empty());
        assert!(!a.procs.is_empty());
        let s = diff(&a, &b);
        assert!((0.0..=100.0).contains(&s.cpu_pct));
        assert!(!s.procs.is_empty());
    }
}
