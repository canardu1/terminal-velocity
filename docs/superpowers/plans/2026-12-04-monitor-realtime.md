# Monitor in tempo reale — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Sostituire la scheda Salute del Pannello server con un monitor live stile htop (CPU, RAM, rete, dischi, processi) alimentato da una sola connessione ssh persistente.

**Architecture:** Rust avvia `/usr/bin/ssh … sh -s` e scrive su stdin un ciclo shell che ogni 2s stampa contatori grezzi tra marker. Un thread lettore parsa ogni blocco, calcola i delta col blocco precedente ed emette `monitor:{id}:sample`. Il frontend renderizza testo (barre/sparkline a caratteri) in un `<pre>`.

**Tech Stack:** Rust + Tauri 2 (`tauri::Emitter`), JS vanilla (script classici, niente bundler per app.js), `node:test` per i test del renderer.

**Spec:** `docs/superpowers/specs/2026-12-04-monitor-realtime-design.md`

## Global Constraints

- Toolchain: prima di ogni comando cargo `export PATH=$PWD/.cargo/bin:$PATH RUSTUP_HOME=$PWD/.rustup CARGO_HOME=$PWD/.cargo` dalla root del repo (il cargo di Homebrew NON funziona).
- Intervallo di campionamento: 2s. Storico sparkline: 60 campioni.
- Soglia "hot": > 85% (stesso valore di `srv-bar.hot` esistente).
- Rete: somma di tutte le interfacce tranne `lo`.
- Niente installazioni sul server; una sola connessione ssh per monitor; nessun processo ssh orfano.
- Niente auto-retry: alla caduta, messaggio + bottone "Riconnetti".
- Testi UI in italiano.

## Review Focus

1. **Server non-Linux / senza `/proc`** → il ciclo remoto stampa `@@ERR` ed esce; l'utente vede "Monitor non supportato: serve un server Linux", non uno spinner infinito. (Test in Task 1: `parse_err_line`.)
2. **Login fallito / host irraggiungibile** → l'evento `exit` porta l'ultima riga di stderr di ssh, mostrata nel pannello col bottone Riconnetti. (Verifica manuale in Task 4.)
3. **Chiusura pannello, cambio scheda, cambio host, chiusura app** → il child ssh viene ucciso; `ps aux | grep "sh -s"` sul Mac non mostra residui. Eventi tardivi di un monitor vecchio vengono ignorati. (Task 2 + verifica manuale Task 4.)
4. **Contatori che tornano indietro** (interfaccia riavviata, processo nuovo con stesso pid) → tassi a 0, mai negativi o enormi. (Test in Task 1: `diff_counter_reset_is_zero`.)
5. **Nomi con spazi o caratteri HTML** (processo `php-fpm: pool www`, mount con spazi, hostname strano) → parsati interi ed escaped nel render. (Test Task 1 `parse_proc_name_with_spaces`, Task 3 `render_escapes_html`.)

---

### Task 1: Parser e calcolo delta (`monitor.rs`, parte pura)

**Files:**
- Create: `src-tauri/src/monitor.rs`
- Modify: `src-tauri/src/main.rs:1-4` (aggiungi `mod monitor;`)

**Interfaces:**
- Produces:
  - `pub const REMOTE_SCRIPT: &str` (protocollo sotto)
  - `pub struct Raw { pub hostname: String, pub nproc: u32, pub uptime: f64, pub load: [f64; 3], pub cpu_total: u64, pub cpu_idle: u64, pub mem_total_kb: u64, pub mem_avail_kb: u64, pub swap_total_kb: u64, pub swap_free_kb: u64, pub net_rx: u64, pub net_tx: u64, pub disks: Vec<MonDisk>, pub procs: HashMap<u32, (String, u64, u64)> }` — procs: pid → (nome, utime+stime ticks, rss_kb)
  - `pub fn parse_block(lines: &[String]) -> Result<Raw, String>` — `Err` con messaggio utente se c'è una riga `@@ERR`
  - `pub fn diff(prev: &Raw, cur: &Raw) -> Sample`
  - `#[derive(Serialize, Clone)] pub struct Sample { hostname: String, uptime_secs: u64, load: [f64; 3], nproc: u32, cpu_pct: f64, mem_total_kb: u64, mem_avail_kb: u64, swap_total_kb: u64, swap_free_kb: u64, net_rx_bps: f64, net_tx_bps: f64, disks: Vec<MonDisk>, procs: Vec<MonProc> }` (campi `pub`)
  - `#[derive(Serialize, Clone)] pub struct MonDisk { mount: String, size_kb: u64, avail_kb: u64, used_pct: u8 }`
  - `#[derive(Serialize, Clone)] pub struct MonProc { pid: u32, name: String, cpu_pct: f64, rss_kb: u64 }`

**Protocollo remoto** (è un contratto, va copiato così):

```sh
[ -r /proc/stat ] || { echo "@@ERR nolinux"; exit 3; }
while :; do
  echo "@@BEGIN"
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
  echo "@@END"
  sleep 2
done
```

Regole di parsing (non deducibili dalla firma):
- Riga `cpu  u n s idle iowait irq softirq steal …`: `cpu_total` = somma dei primi 8 campi numerici, `cpu_idle` = idle + iowait.
- `NET`: salta l'interfaccia `lo`, somma rx ($2) e tx ($10).
- `DISK size avail pct mount…`: mount = tutto dopo il 4° campo (può contenere spazi); pct senza `%`.
- Righe tra `@@PS` e `@@END` (formato `/proc/pid/stat`): pid = primo campo; nome = testo tra la prima `(` e l'**ultima** `)`; dopo l'ultima `)` i campi separati da spazi sono: [0]=state … [11]=utime, [12]=stime, [21]=rss in pagine (× 4 KB). Righe malformate vengono ignorate.
- `diff`: elapsed = `cur.uptime - prev.uptime` (se ≤ 0 → tassi 0). `cpu_pct = 100 × (1 − Δidle/Δtotal)`. Tassi rete = Δbyte/elapsed con `saturating_sub`. CPU processo (stile htop, 100% = un core) = `Δticks / (Δcpu_total / nproc) × 100`, solo per pid presenti in entrambi i campioni, `saturating_sub`; top 8 per cpu_pct decrescente, a parità per rss.

- [ ] **Step 1: Scrivi i test in `#[cfg(test)] mod tests` dentro `monitor.rs`**

Fixture: un helper `block(cpu_line, rx, tx, uptime, ps_lines)` che produce un `Vec<String>` completo come lo stampa lo script, con `HOST web01`, `NPROC 4`, `LOAD 0.42 0.38 0.35`, `MEM MemTotal: 8000000`, `MEM MemAvailable: 2000000`, `MEM SwapTotal: 1000000`, `MEM SwapFree: 800000`, una riga `NET lo: 999 … ` (deve essere ignorata), una `NET eth0 …`, `DISK 52428800 7130317 86% /` e `DISK 1000 500 50% /mnt/My Disk`.

```rust
#[test] fn parse_basic_fields()        // hostname "web01", nproc 4, load [0.42,0.38,0.35], mem_total_kb 8000000, swap_free_kb 800000
#[test] fn parse_net_skips_lo()        // net_rx == solo eth0
#[test] fn parse_disk_mount_with_spaces() // disks[1].mount == "/mnt/My Disk", disks[0].used_pct == 86
#[test] fn parse_proc_name_with_spaces()  // riga "812 (php-fpm: pool www) S 1 … " → procs[&812].0 == "php-fpm: pool www"
#[test] fn parse_err_line()            // vec!["@@ERR nolinux"] → Err contenente "Linux"
#[test] fn diff_cpu_and_net()          // cpu: total 1000→2000, idle 800→1300 ⇒ cpu_pct == 50.0; rx 1000→5000 in uptime 100.0→102.0 ⇒ net_rx_bps == 2000.0
#[test] fn diff_counter_reset_is_zero()   // rx 5000→100 ⇒ net_rx_bps == 0.0
#[test] fn diff_proc_cpu_top()         // nproc 4, Δcpu_total 1000 ⇒ un core = 250 tick; pid con Δticks 125 ⇒ cpu_pct == 50.0, è procs[0]; pid presente solo in cur non compare
```

- [ ] **Step 2: Verifica che falliscano**

Run: `cd src-tauri && cargo test monitor::`
Expected: FAIL (funzioni non definite / errori di compilazione)

- [ ] **Step 3: Implementa `REMOTE_SCRIPT`, le struct, `parse_block` e `diff` secondo le regole sopra; aggiungi `mod monitor;` in `main.rs`**

- [ ] **Step 4: Verifica che passino**

Run: `cd src-tauri && cargo test monitor::`
Expected: 8 test PASS

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/monitor.rs src-tauri/src/main.rs
git commit -m "feat(monitor): parser contatori /proc e calcolo delta"
```

---

### Task 2: Processo ssh persistente, comandi Tauri, eventi

**Files:**
- Modify: `src-tauri/src/ops.rs:260-282` (estrai il builder del comando)
- Modify: `src-tauri/src/monitor.rs`
- Modify: `src-tauri/src/main.rs` (state, comandi, kill all'uscita)

**Interfaces:**
- Consumes: `monitor::{REMOTE_SCRIPT, parse_block, diff, Sample}` (Task 1)
- Produces:
  - `pub fn ssh_command(host: &Host, extra_opts: &[&str]) -> Command` in `ops.rs` — tutto ciò che `ssh_exec_full` configura oggi fino a `cmd.arg("sh -s")` incluso, env askpass compresi; `extra_opts` va inserito prima dell'hostname. `ssh_exec_full` la riusa con `&[]`; il monitor passa `&["-o","ServerAliveInterval=10","-o","ServerAliveCountMax=2"]`.
  - `pub type Monitors = Arc<Mutex<HashMap<String, Child>>>`, `pub fn new_monitors() -> Monitors`
  - `pub fn start(app: AppHandle, monitors: &Monitors, host: &Host) -> Result<String, String>` → id uuid
  - `pub fn stop(monitors: &Monitors, id: &str)` e `pub fn stop_all(monitors: &Monitors)`
  - Comandi Tauri: `monitor_start(host: Host) -> Result<String, String>`, `monitor_stop(id: String) -> Result<(), String>`
  - Eventi: `monitor:{id}:sample` payload `Sample`; `monitor:{id}:exit` payload `String` (messaggio per l'utente)

Comportamento:
- `start`: spawn con stdin/stdout/stderr piped, scrive `REMOTE_SCRIPT` su stdin e lo **chiude** (drop), salva il child nella mappa, prende stdout/stderr prima di inserirlo.
- Thread lettore: `BufReader::lines()` su stdout; accumula tra `@@BEGIN` e `@@END`; a ogni blocco `parse_block` → se c'è un precedente emette `diff(prev, cur)`; poi prev = cur. Il primo blocco non emette. Una riga `@@ERR` → messaggio d'errore di `parse_block`.
- A EOF: legge stderr; messaggio `exit` = errore `@@ERR` se visto, altrimenti ultima riga non vuota di stderr, altrimenti "Connessione chiusa". Rimuove l'id dalla mappa, `wait()` sul child se ancora presente.
- `stop`: rimuove dalla mappa, `kill()` + `wait()`. Idempotente.
- `main.rs`: `.manage(new_monitors())`; sostituisci `.run(generate_context!()).expect(..)` con `.build(generate_context!()).expect("errore avvio Termilal").run(|app, ev| if let tauri::RunEvent::Exit = ev { monitor::stop_all(&app.state::<Monitors>()) })`.

- [ ] **Step 1: Test di regressione per l'estrazione**

```rust
// in ops.rs, #[cfg(test)]
#[test] fn ssh_command_has_sh_s_and_extra_opts()
// Host di prova (hostname "example.invalid", auth "agent"); ssh_command(&h, &["-o","ServerAliveInterval=10"])
// get_args(): contiene "ServerAliveInterval=10" prima di "example.invalid"; ultimo arg == "sh -s"
```
`Host` non deriva `Default`: costruiscilo con `serde_json::from_value(json!({...}))` usando i campi richiesti da `store::Host` (vedi `src-tauri/src/store.rs:6`).

- [ ] **Step 2: Verifica che fallisca**

Run: `cd src-tauri && cargo test ssh_command`
Expected: FAIL (funzione non definita)

- [ ] **Step 3: Implementa `ssh_command`, fai usare a `ssh_exec_full` il nuovo builder, poi `Monitors`/`start`/`stop`/`stop_all`, i due comandi e il wiring in `main.rs`**

- [ ] **Step 4: Verifica**

Run: `cd src-tauri && cargo test && cargo check`
Expected: tutti PASS, nessun errore di compilazione

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src
git commit -m "feat(monitor): connessione ssh persistente con eventi sample/exit"
```

---

### Task 3: Renderer testuale (`ui/monitor.js`)

**Files:**
- Create: `ui/monitor.js`
- Create: `ui/tests/monitor.test.js`

**Interfaces:**
- Produces: global `TVMonitor` (script classico; in coda `if (typeof module === "object") module.exports = TVMonitor;`) con:
  - `bar(pct: number, width: number) -> string` — `█` per `Math.round(pct/100*width)` celle, resto `░`, clamp 0–100
  - `spark(values: number[], max: number) -> string` — un carattere per valore da `"▁▂▃▄▅▆▇█"`, indice `Math.min(7, Math.floor(v / max * 8))`, `max ≤ 0` → tutti `▁`
  - `fmtBytes(n: number) -> string` — base 1024, suffissi `B K M G T`, un decimale sotto 10 altrimenti intero (`1536 → "1.5K"`, `5.6 GiB → "5.6G"`, `200 → "200B"`)
  - `fmtUptime(secs: number) -> string` — `"41d 3h"`, `"3h 12m"`, `"12m"`
  - `render(sample: Sample, hist: {cpu: number[], rx: number[], tx: number[]}) -> string` — HTML per un `<pre class="mon">`, larghezza fissa 72 colonne, layout come lo schizzo della spec (cornice box-drawing; righe CPU/RAM/NET; sezione DISCHI; sezione PROCESSI con pid, nome troncato a 18, CPU%, RSS). Valori > 85% avvolti in `<span class="hot">`. Ogni stringa del server passa da escape HTML. La sparkline NET usa `max(hist.rx ∪ hist.tx)` come scala.

- [ ] **Step 1: Scrivi i test (`node:test` + `node:assert/strict`, `require("../monitor.js")`)**

```js
test("bar", () => { assert.equal(bar(50, 10), "█████░░░░░"); assert.equal(bar(130, 4), "████"); assert.equal(bar(-5, 3), "░░░"); });
test("spark", () => { assert.equal(spark([0, 50, 100], 100), "▁▅█"); assert.equal(spark([3, 3], 0), "▁▁"); });
test("fmtBytes", () => { assert.equal(fmtBytes(200), "200B"); assert.equal(fmtBytes(1536), "1.5K"); assert.equal(fmtBytes(5.6 * 1024 ** 3), "5.6G"); assert.equal(fmtBytes(200 * 1024 ** 3), "200G"); });
test("fmtUptime", () => { assert.equal(fmtUptime(41 * 86400 + 3 * 3600), "41d 3h"); assert.equal(fmtUptime(720), "12m"); });
test("render_hot_disk", () => { /* sample con disco used_pct 86 → output contiene '<span class="hot">' e "86%" */ });
test("render_escapes_html", () => { /* hostname "<b>x</b>", proc name "a&b" → output non contiene "<b>x</b>", contiene "&lt;b&gt;" e "a&amp;b" */ });
test("render_line_width", () => { /* togliendo i tag, ogni riga ha esattamente 72 caratteri ([...riga].length) */ });
```

- [ ] **Step 2: Verifica che falliscano**

Run: `node --test ui/tests/`
Expected: FAIL (modulo mancante)

- [ ] **Step 3: Implementa `ui/monitor.js`**

- [ ] **Step 4: Verifica**

Run: `node --test ui/tests/ && node --check ui/monitor.js`
Expected: 7 test PASS

- [ ] **Step 5: Commit**

```bash
git add ui/monitor.js ui/tests/monitor.test.js
git commit -m "feat(monitor): renderer testuale stile htop"
```

---

### Task 4: Wiring nella scheda Salute

**Files:**
- Modify: `ui/index.html:256` (contenuto pane) e `:400-401` (aggiungi `<script src="monitor.js"></script>` prima di `app.js`)
- Modify: `ui/app.js:1268-1400` (pannello server)
- Modify: `ui/styles.css` (vicino a `.srv-grid`, riga ~580)

**Interfaces:**
- Consumes: comandi/eventi del Task 2, `TVMonitor.render` del Task 3

Comportamento:
- Stato modulo: `monId` (string|null), `monUnlisten` (array di funzioni), `monHist` `{cpu:[], rx:[], tx:[]}` max 60 elementi ciascuno.
- `monStart()`: chiama `monStop()`, azzera storico, mostra "Connessione al monitor…" in `#srv-health`, `invoke("monitor_start", {host: srvHost})`, registra `listen` su sample/exit. Il callback controlla che `id === monId` prima di agire (eventi tardivi di monitor vecchi ignorati). Sample → push storico, `#srv-health` = `<pre class="mon">` + render. Exit → `monId = null`, messaggio nello status (`srvSetStatus(msg, false, true)`) e bottone "Riconnetti" nel pane che chiama `monStart()`.
- `monStop()`: se `monId`, `invoke("monitor_stop", {id})`; chiama tutti gli unlisten; `monId = null`.
- `srvLoad()` case `"health"` → `monStart()`. `srvAuto()`: lista intervallo = solo `["services"]`. Cambio scheda, `#srvClose`, e `openServerPanel` (cambio host) chiamano `monStop()` prima di fare altro. Rimuovi la vecchia `srvHealth()`; `#srvRefresh` su Salute riavvia il monitor.
- CSS `.mon`: font monospazio del tema, `color: var(--accent)`, `text-shadow: 0 0 8px var(--glow)`, `line-height: 1.25`, `margin: 0`, `overflow-x: auto`; `.mon .hot { color: var(--danger); }`.

- [ ] **Step 1: Implementa il wiring, lo script tag e il CSS**

- [ ] **Step 2: Check statici**

Run: `node --check ui/app.js && node --test ui/tests/ && (cd src-tauri && cargo check)`
Expected: nessun errore, test PASS

- [ ] **Step 3: Verifica manuale con l'app** (`./node_modules/.bin/tauri dev`)

Contro un host Linux reale:
- Pannello server → Salute: entro ~5s appare il monitor; CPU/NET si muovono ogni 2s; la sparkline cresce fino a 60 colonne.
- Sul server `yes > /dev/null &` → CPU sale e `yes` compare in cima ai processi; poi `kill %1`.
- Cambia scheda su Servizi, poi chiudi il pannello: sul Mac `pgrep -fl "sh -s"` non mostra ssh del monitor.
- Apri il pannello di un altro host mentre il primo è attivo: nessun valore del primo host compare.
- Host con IP inesistente: messaggio d'errore + "Riconnetti", nessuno spinner infinito.
- Chiudi l'app con il monitor aperto: `pgrep -fl "sh -s"` vuoto.

Expected: tutte le voci come descritto. Riporta qui sotto quelle non verificabili (es. nessun host non-Linux disponibile).

- [ ] **Step 4: Aggiorna `README.md`** — nella sezione "Pannello server", voce **Salute** → "monitor in tempo reale stile htop (CPU, RAM, rete, dischi, top processi) su una sola connessione ssh, aggiornato ogni 2s".

- [ ] **Step 5: Commit**

```bash
git add ui/index.html ui/app.js ui/styles.css README.md
git commit -m "feat(monitor): scheda Salute diventa monitor in tempo reale"
```
