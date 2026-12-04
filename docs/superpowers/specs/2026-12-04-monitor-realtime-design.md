# Monitor in tempo reale — design breve

Data: 2026-12-04

## Intento
Aprire un host e vedere subito come sta (CPU, RAM, disco, rete, processi), aggiornato in tempo reale, con grafica stile terminale (barre e sparkline a caratteri, box-drawing, tema fosforo). Un host alla volta.

## Obiettivi
- Sostituire il contenuto della scheda **Salute** del Pannello server con un monitor live stile `htop`/`btop`.
- Aggiornamento ogni ~2s, con storico breve (sparkline ultimi ~60 campioni ≈ 2 minuti) per CPU e rete.
- Metriche: hostname, uptime, load 1/5/15, CPU % (totale), RAM usata/totale + swap, rete ↓/↑ (somma interfacce, esclusa `lo`), dischi per mount (% e liberi, evidenziati sopra l'85%), top ~8 processi per CPU (pid, nome, %CPU, RSS).

## Non-obiettivi
- Monitor multi-server / dashboard di tutti gli host.
- Avvisi, notifiche, soglie configurabili.
- Storico persistente su disco.
- Azioni sui processi (kill, renice).
- Server non-Linux (BSD/macOS remoti): mostrano errore leggibile.

## Anti-obiettivi
- Installare qualcosa sul server.
- Una connessione ssh nuova a ogni aggiornamento (login ripetuti, rischio fail2ban).
- Processi ssh orfani dopo la chiusura del pannello o dell'app.

## Approcci considerati
- **A. Connessione persistente con stream (scelto).** Un solo `/usr/bin/ssh … sh -s` per monitor; sullo stdin un ciclo shell `while :; do …; sleep 2; done` che stampa a ogni giro un blocco di contatori grezzi (`/proc/stat` riga cpu, `/proc/meminfo`, `/proc/net/dev`, `/proc/loadavg`, `/proc/uptime`, `df -P`, `ps` top) delimitato da marker. Rust legge stdout riga per riga, calcola i delta (CPU %, byte/s rete) e emette un evento Tauri per campione. Scelto perché un solo login, dati continui, zero installazioni, e ricalca il pattern già usato in `pty.rs` (thread lettore + `app.emit`).
- **B. Polling con nuovo ssh ogni 3s.** Più semplice ma rifà handshake/login a ogni tick (lento con jump host/port knocking/password, rischio ban) e la CPU % richiederebbe due letture dentro ogni chiamata. Scartato.
- **C. Agente installato sul server.** Scartato: tocca i server dei clienti, non serve.

## Design
**Backend (`src-tauri/src/monitor.rs`, nuovo):**
- Costruzione del comando ssh identica a `ops::ssh_exec_full` (stessi `ssh_args_for`, askpass/Keychain, `StrictHostKeyChecking=accept-new`, `ConnectTimeout=10`) più `ServerAliveInterval` per rilevare cadute. Conviene estrarre la costruzione del `Command` in una funzione condivisa in `ops.rs`.
- Stato gestito `Monitors` (mappa id → `Child`), come `Tunnels`.
- Comandi: `monitor_start(host) -> id`, `monitor_stop(id)`. Eventi: `monitor:{id}:sample` (struct `Sample` serializzata), `monitor:{id}:exit` (con ultimo stderr per messaggio d'errore).
- Il primo campione serve solo da base per i delta: il primo evento parte dal secondo giro.
- Un solo monitor per volta lato UI; `monitor_stop` uccide il child. Alla chiusura dell'app tutti i monitor vengono uccisi.

**Frontend (`ui/app.js`, `ui/styles.css`):**
- `srvHealth()` → avvia il monitor quando la scheda Salute è attiva, lo ferma quando si cambia scheda o si chiude il pannello. La scheda Salute esce dal refresh a 15s di `srvAuto()` (Servizi resta com'è).
- Rendering testuale in un `<pre>` monospazio: barre `█░`, sparkline `▁▂▃▄▅▆▇█`, cornici box-drawing, colori da variabili del tema (fosforo, rosso per valori "hot" >85%).
- Se la connessione cade: messaggio in status bar + bottone "Riconnetti" (niente auto-retry).

## Lasciato al builder
- Formato esatto del blocco stampato dal ciclo remoto e parsing.
- Numero preciso di processi, larghezza delle barre e adattamento alla larghezza del pannello.
- Riutilizzo della struct `Health` esistente o struct nuova (`server_health` può restare per compatibilità).
