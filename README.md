# Terminal Velocity

**[English](#english) · [Italiano](#italiano)**

---

## English

Native SSH/Plesk client for **macOS** (Apple Silicon), written in **Rust + Tauri 2**: a self-hosted alternative to Termius, with a retro amber-phosphor CRT theme.

### Download

Latest release: **[v0.3.0](https://github.com/canardu1/terminal-velocity/releases/latest)**. Unzip, drag `Terminal Velocity.app` into /Applications, and on first launch right click → Open.

### What's new in v0.3.0: advanced performance monitor

- The **Health** tab of the server panel is now a live, htop-style monitor in a terminal look, refreshed every 2 s
- CPU with sparkline history, RAM + swap, network ↓/↑ per second, uptime and load average
- Disks with usage bars and free space; anything above 85% is highlighted
- Top 8 processes by CPU (per-core %, like htop) with RSS memory
- A single persistent ssh connection per monitor, which ignores the host's port forwards and stops as soon as you leave the tab, close the panel or press Esc
- Fix: password logins work again when the app is run from source (`cargo run` / `tauri dev`)

Previous releases: v0.2.0 database browser with AI queries · v0.1.0 first release.

### Stack

- **Rust backend**: `portable-pty`, the system `/usr/bin/ssh`, Keychain through `/usr/bin/security` (no prompt on every build), JSON store in `~/Library/Application Support/com.termilal.Termilal`
- **Frontend**: native webview + **xterm.js** (VS Code's terminal), UI in VT323 / IBM Plex Mono, CRT scanlines and phosphor glow
- No Xcode needed: `cargo` + the clang from the Command Line Tools is enough

### Features

#### Terminal
- Tabbed sessions, split view, broadcast input to every session
- Auto-reconnect with exponential backoff (per-host option), manual Reconnect
- ⌘-click a tab → duplicate the session; ⌘+ / ⌘- / ⌘0 font size across all sessions
- Search in the terminal (⌘F), copy on select, paste with right click
- Export a session as .txt / .html
- Status bar: user@host, connection time, live TCP latency

#### Hosts
- Groups (collapsible, with a **per-group theme**: production red, staging green…), tags, favourites, notes
- Drag-and-drop ordering of the host list
- Fuzzy search in the sidebar and in the ⌘K palette
- Jump host (ProxyJump), extra ssh arguments, port forwarding (L/R/D), login script
- **Background tunnels**: start the host's port forwards without opening a terminal (right click → *Start tunnel*), notification when active
- Auth: ssh-agent/keys, dedicated private key, password (Keychain + SSH_ASKPASS)
- **Connection test** from the editor: TCP latency + a real ssh login before saving
- Optional **Mosh** (mobile shell) per host
- **Port knocking**: TCP sequence before connecting (SSH ports "closed until you knock")
- Keep-alive (ServerAliveInterval)
- App lock at launch / after inactivity with Touch ID

#### SFTP
- Remote browser: navigate, upload (drag & drop or button), download, mkdir, delete, transfer status

#### Server panel (over SSH, no APIs)
Right click on a host → *Server panel…*, or the ▣ button in the tab bar:
- **Health**: **real-time monitor**, htop-style, in a terminal look:
  - CPU with sparkline history, RAM + swap, network ↓/↑ per second, uptime and load average
  - Disks with usage bars and free space; values above 85% are highlighted
  - Top 8 processes by CPU (htop-style per-core %), with RSS memory
  - One persistent ssh connection, refreshed every 2 s, reading `/proc` deltas (Linux servers); closed automatically when you switch tab, close the panel or press Esc
- **Services**: status of nginx/apache/php-fpm/mariadb/postfix/fail2ban + one-click restart
- **Fail2ban**: jails and banned IPs + one-click unban
- **Domains**: Plesk domains with status + **Let's Encrypt** per domain + subscription creation (domain, plan, user, password)
- **WordPress**: WP Toolkit instances, one-click wp-admin, core/plugin updates via wp-cli
- **Logs**: error_log/access_log for every domain, panel.log, syslog; tail of 50/200/1000 lines
- **Power**: reboot/shutdown with confirmation
- Works wherever SSH works: remote scripts piped on stdin to `sh -s`, automatic `sudo -n` for non-root users

#### Database (phpMyAdmin-lite)
Right click → *Database…*, or the cylinder button in the tab bar:
- Databases → tables → `SELECT * … LIMIT 200` in one click
- SQL editor (⌘⏎ runs), results grid (sticky header, up to 400 rows), UPDATE/INSERT/DELETE
- On Plesk it automatically uses the admin credentials from `/etc/psa/.psa.shadow`; prefers `mariadb` over `mysql` when present
- **AI query**: describe what you want in plain language ("orders from March above €500") → the database's real schema is passed to the `claude` CLI (existing auth, zero setup) or to the Anthropic API with an optional key in settings. The query lands in the editor for review and is **never run automatically**

#### More
- Command snippets with variables `{host} {user} {port} {name} {date}`
- Import: `~/.ssh/config`, `known_hosts`, JSON/CSV; export to JSON
- **known_hosts manager**: list keys + remove them (readable MITM warnings)
- Built-in `~/.ssh/config` editor with automatic backup
- Automatic store backup + **Restore backup** from the Import/Export menu
- Session logs to file, notification on disconnect
- 3 phosphor brightness levels + Amber / Alarm red / Phosphor green themes

### Build

```bash
# Project-local rustup toolchain (rustc 1.100; Homebrew's cargo does NOT work for release builds):
export PATH=$PWD/.cargo/bin:$PATH
export RUSTUP_HOME=$PWD/.rustup
export CARGO_HOME=$PWD/.cargo

npm ci        # first time only (Tauri CLI)
./node_modules/.bin/tauri build
# → src-tauri/target/release/bundle/macos/Terminal Velocity.app
```

First-time toolchain setup (installs into the project folder, gitignored, touches nothing system-wide):

```bash
export RUSTUP_HOME=$PWD/.rustup CARGO_HOME=$PWD/.cargo
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --no-modify-path
```

### Development

```bash
export PATH=$PWD/.cargo/bin:$PATH RUSTUP_HOME=$PWD/.rustup CARGO_HOME=$PWD/.cargo
./node_modules/.bin/tauri dev
```

Tests:

```bash
(cd src-tauri && cargo test)      # Rust: /proc parser, deltas, ssh options…
node --test ui/tests/*.test.js    # JS: monitor text renderer
```

Quick check without bundling: `cargo check` (in `src-tauri/`) + `node --check ui/app.js`.

### Importing from Termius

Termius encrypts its data locally (E2E), so hosts and passwords cannot be imported from its database. Alternatives:

1. `~/.ssh/config` → one click from the Import/Export menu
2. CSV: `name,hostname,port,username,authMethod,privateKeyPath,group,tags,notes`
3. JSON in the store format

### Security

- Passwords live in the macOS Keychain, never in the JSON file
- The app is not signed with an Apple certificate: on first launch → right click → Open
- AI queries never run by themselves: review them in the editor before pressing Run
- The monitor runs read-only commands (`/proc`, `df`) and ignores the host's port forwards

---

## Italiano

Client SSH/Plesk nativo per **macOS** (Apple Silicon) scritto in **Rust + Tauri 2**: alternativa self-hosted a Termius, con tema retrò CRT "fosforo ambra".

### Download

Ultima release: **[v0.3.0](https://github.com/canardu1/terminal-velocity/releases/latest)**. Decomprimi, trascina `Terminal Velocity.app` in /Applicazioni e al primo avvio fai tasto destro → Apri.

### Novità v0.3.0: monitor prestazioni avanzato

- La scheda **Salute** del pannello server diventa un monitor live stile htop, con grafica da terminale, aggiornato ogni 2 s
- CPU con storico a sparkline, RAM + swap, rete ↓/↑ al secondo, uptime e load average
- Dischi con barre d'uso e spazio libero; tutto ciò che supera l'85% viene evidenziato
- Top 8 processi per CPU (% per core come htop) con memoria RSS
- Una sola connessione ssh persistente per monitor, che ignora i port forward dell'host e si ferma appena lasci la scheda, chiudi il pannello o premi Esc
- Fix: il login con password funziona di nuovo quando l'app gira dai sorgenti (`cargo run` / `tauri dev`)

Release precedenti: v0.2.0 database browser con query AI · v0.1.0 prima release.

### Stack

- **Backend Rust**: `portable-pty`, `/usr/bin/ssh` di sistema, Keychain via `/usr/bin/security` (niente prompt a ogni build), store JSON in `~/Library/Application Support/com.termilal.Termilal`
- **Frontend**: webview nativa + **xterm.js** (il terminale di VS Code), UI con font VT323 / IBM Plex Mono, scanline CRT e glow fosforo
- Niente Xcode: bastano `cargo` + il clang delle Command Line Tools

### Funzionalità

#### Terminale
- Sessioni a schede, split-view, broadcast a tutte le sessioni
- Auto-reconnect con backoff esponenziale (opzione per host), Riconnetti manuale
- ⌘-click sul tab → duplica la sessione; ⌘+ / ⌘- / ⌘0 font size su tutte le sessioni
- Cerca nel terminale (⌘F), copia alla selezione, incolla col tasto destro
- Esporta sessione come .txt / .html
- Status bar: utente@host, durata connessione, latenza TCP live

#### Host
- Gruppi (collassabili, con **tema per gruppo**: produzione rossa, staging verde…), tag, preferiti, note
- Riordino della lista host con drag & drop
- Ricerca fuzzy nella sidebar e nella palette ⌘K
- Jump host (ProxyJump), argomenti ssh extra, port forwarding (L/R/D), script di login
- **Tunnel in background**: avvia i port forward dell'host senza aprire un terminale (tasto destro → *Avvia tunnel*), notifica quando è attivo
- Auth: ssh-agent/chiavi, chiave privata dedicata, password (Keychain + SSH_ASKPASS)
- **Test connessione** dall'editor: latenza TCP + vero login ssh prima di salvare
- **Mosh** (mobile shell) opzionale per host
- **Port knocking**: sequenza TCP prima della connessione (porte SSH "chiuse finché non bussi")
- Keep-alive (ServerAliveInterval)
- Blocco app all'avvio/inattività con Touch ID

#### SFTP
- Browser remoto: navigazione, upload (drag & drop o bottone), download, mkdir, eliminazione, stato dei trasferimenti

#### Pannello server (via SSH, zero API)
Tasto destro sull'host → *Pannello server…*, o bottone ▣ nella tabbar:
- **Salute**: **monitor in tempo reale** stile htop, con grafica da terminale:
  - CPU con storico a sparkline, RAM + swap, rete ↓/↑ al secondo, uptime e load average
  - Dischi con barre d'uso e spazio libero; i valori sopra l'85% sono evidenziati
  - Top 8 processi per CPU (% per core come htop), con memoria RSS
  - Una sola connessione ssh persistente, aggiornata ogni 2 s, che legge i delta di `/proc` (server Linux); si chiude da sola quando cambi scheda, chiudi il pannello o premi Esc
- **Servizi**: stato nginx/apache/php-fpm/mariadb/postfix/fail2ban + restart con un click
- **Fail2ban**: lista jail e IP bannati + unban con un click
- **Domini**: lista domini Plesk con stato + **Let's Encrypt** per dominio + creazione subscription (dominio, piano, utente, password)
- **WordPress**: istanze WP Toolkit, wp-admin con un click, aggiornamento core/plugin via wp-cli
- **Log**: error_log/access_log di ogni dominio, panel.log, syslog; tail di 50/200/1000 righe
- **Power**: riavvio/spegnimento con conferma
- Funziona ovunque funzioni l'SSH: script remoti via stdin a `sh -s`, `sudo -n` automatico per utenti non-root

#### Database (phpMyAdmin-lite)
Tasto destro → *Database…*, o bottone cilindro nella tabbar:
- Lista database → tabelle → `SELECT * … LIMIT 200` con un click
- Editor SQL (⌘⏎ esegue), griglia risultati (sticky header, max 400 righe), UPDATE/INSERT/DELETE
- Su Plesk usa automaticamente le credenziali admin di `/etc/psa/.psa.shadow`; preferisce `mariadb` a `mysql` quando presente
- **Query AI**: scrivi in italiano cosa vuoi ("ordini di marzo sopra 500€") → lo schema reale del db viene passato a `claude` CLI (auth già esistente, zero configurazione) o all'API Anthropic con key opzionale in impostazioni. La query va nell'editor per revisione, **mai eseguita automaticamente**

#### Altro
- Snippet di comandi con variabili `{host} {user} {port} {name} {date}`
- Import: `~/.ssh/config`, `known_hosts`, JSON/CSV; export JSON
- **Gestore known_hosts**: lista chiavi + rimozione (avvisi MITM leggibili)
- Editor integrato di `~/.ssh/config` con backup automatico
- Backup automatico dello store + **Ripristina backup** dal menu Importa/Esporta
- Log delle sessioni su file, notifiche alla disconnessione
- 3 livelli di luminosità fosforo + temi Ambra / Rosso allarme / Verde fosforo

### Build

```bash
# Toolchain rustup locale al progetto (rustc 1.100; il cargo di Homebrew NON funziona per la release):
export PATH=$PWD/.cargo/bin:$PATH
export RUSTUP_HOME=$PWD/.rustup
export CARGO_HOME=$PWD/.cargo

npm ci        # solo la prima volta (tauri CLI)
./node_modules/.bin/tauri build
# → src-tauri/target/release/bundle/macos/Terminal Velocity.app
```

Installazione della toolchain la prima volta (dentro la cartella del progetto, ignorata da git, non tocca il sistema):

```bash
export RUSTUP_HOME=$PWD/.rustup CARGO_HOME=$PWD/.cargo
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal --no-modify-path
```

### Sviluppo

```bash
export PATH=$PWD/.cargo/bin:$PATH RUSTUP_HOME=$PWD/.rustup CARGO_HOME=$PWD/.cargo
./node_modules/.bin/tauri dev
```

Test:

```bash
(cd src-tauri && cargo test)      # Rust: parser /proc, delta, opzioni ssh…
node --test ui/tests/*.test.js    # JS: renderer testuale del monitor
```

Check rapido senza bundle: `cargo check` (in `src-tauri/`) + `node --check ui/app.js`.

### Import da Termius

Termius cifra i dati in locale (E2E): non è possibile importare host e password dal suo database. Percorsi alternativi:

1. `~/.ssh/config` → un click dal menu Importa/Esporta
2. CSV: `name,hostname,port,username,authMethod,privateKeyPath,group,tags,notes`
3. JSON nel formato dello store

### Sicurezza

- Password nel Keychain di macOS, mai nel file JSON
- L'app non è firmata con certificato Apple: al primo avvio → tasto destro → Apri
- La query AI non si auto-esegue: va revisionata nell'editor prima di Esegui
- Il monitor esegue solo comandi in lettura (`/proc`, `df`) e ignora i port forward dell'host
