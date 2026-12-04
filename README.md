# Terminal Velocity

Client SSH/Plesk nativo per **macOS** (Apple Silicon) scritto in **Rust + Tauri 2** — alternativa self-hosted a Termius, con tema retrò "fosforo ambra" CRT.

## Stack

- **Backend Rust**: `portable-pty`, `/usr/bin/ssh` di sistema, Keychain via `/usr/bin/security` (niente prompt a ogni build), store JSON in `~/Library/Application Support/com.termilal.Termilal`
- **Frontend**: webview nativa + **xterm.js** (il terminale di VSCode), UI con font VT323 / IBM Plex Mono, scanline CRT e glow fosforo
- Niente Xcode: basta `cargo` + clang delle Command Line Tools

## Funzionalità

### Terminale
- Sessioni a schede, split-view, broadcast a tutte le sessioni
- Auto-reconnect con backoff esponenziale (opzione per host), Riconnetti manuale
- ⌘-click sul tab → duplica la sessione; ⌘+/⌘-/⌘0 font size su tutte le sessioni
- Cerca nel terminale (⌘F), copia alla selezione, incolla col tasto destro
- Esporta sessione come .txt/.html
- Status bar: utente@host, durata connessione, latenza TCP live

### Host
- Gruppi (collassabili, con **tema per gruppo**: produzione rossa, staging verde…), tag, preferiti, note
- Ricerca fuzzy nella sidebar e nella palette ⌘K
- Jump host (ProxyJump), argomenti ssh extra, port forwarding (L/R/D), script di login
- Auth: ssh-agent/chiavi, chiave privata dedicata, password (Keychain + SSH_ASKPASS)
- **Test connessione** dall'editor: latenza TCP + vero login ssh prima di salvare
- **Mosh** (mobile shell) opzionale per host
- **Port knocking**: sequenza TCP prima della connessione (porte SSH "chiuse finché non bussi")
- Keep-alive (ServerAliveInterval)
- Blocco app all'avvio/inattività con Touch ID

### SFTP
- Browser remoto: navigazione, upload (drag & drop o bottone), mkdir, status transfer

### Pannello server (via SSH, zero API)
Tasto destro sull'host → *Pannello server…*, o bottone ▣ nella tabbar:
- **Salute**: monitor in tempo reale stile htop (CPU, RAM, rete, dischi, top processi) su una sola connessione ssh, aggiornato ogni 2s
- **Servizi**: stato nginx/apache/php-fpm/mariadb/postfix/fail2ban + restart con un click
- **Fail2ban**: lista jail e IP bannati + unban con un click
- **Domini**: lista domini Plesk con stato + **Let's Encrypt** per dominio + creazione subscription (dominio, piano, utente, password)
- **WordPress**: istanze WP Toolkit, wp-admin 1-click, aggiornamento core/plugin via wp-cli
- **Log**: error_log/access_log di ogni dominio, panel.log, syslog — tail 50/200/1000 righe
- **Power**: riavvio/spegnimento con conferma
- Funziona ovunque funzioni l'SSH: script remoti via stdin a `sh -s`, `sudo -n` automatico per utenti non-root

### Database (phpMyAdmin-lite)
Tasto destro → *Database…*, o bottone cilindro nella tabbar:
- Lista database → tabelle → `SELECT * … LIMIT 200` con un click
- Editor SQL (⌘⏎ esegue), griglia risultati (sticky header, max 400 righe), UPDATE/INSERT/DELETE
- Su Plesk usa automaticamente le credenziali admin di `/etc/psa/.psa.shadow`; preferisce `mariadb` a `mysql` quando presente
- **Query AI**: scrivi in italiano cosa vuoi ("ordini di marzo sopra 500€") → lo schema reale del db viene passato a `claude` CLI (auth già esistente, zero configurazione) o all'API Anthropic con key opzionale in impostazioni. La query va nell'editor per revisione, **mai eseguita automaticamente**

### Altro
- Snippet di comandi con variabili `{host} {user} {port} {name} {date}`
- Import: `~/.ssh/config`, `known_hosts`, JSON/CSV — export JSON
- **Gestore known_hosts**: lista chiavi + rimozione (avvisi MITM leggibili)
- Editor integrato di `~/.ssh/config` con backup automatico
- Log delle sessioni su file, notifiche alla disconnessione
- 3 livelli di luminosità fosforo + temi Ambra/Rosso allarme/Verde fosforo

## Build

```bash
# Toolchain rustup locale al progetto (rustc 1.100; il cargo di Homebrew NON funziona):
export PATH=$PWD/.cargo/bin:$PATH
export RUSTUP_HOME=$PWD/.rustup
export CARGO_HOME=$PWD/.cargo

npm install   # solo la prima volta (tauri CLI)
./node_modules/.bin/tauri build
# → src-tauri/target/release/bundle/macos/Terminal Velocity.app
```

## Sviluppo

```bash
export PATH=$PWD/.cargo/bin:$PATH RUSTUP_HOME=$PWD/.rustup CARGO_HOME=$PWD/.cargo
./node_modules/.bin/tauri dev
```

Check rapido senza bundle: `cargo check` (in `src-tauri/`) + `node --check ui/app.js`.

## Import da Termius

Termius cifra i dati in locale (E2E): non è possibile importare host e password dal suo database. Percorsi alternativi:

1. `~/.ssh/config` → un click dal menu Importa/Esporta
2. CSV: `name,hostname,port,username,authMethod,privateKeyPath,group,tags,notes`
3. JSON nel formato dello store

## Sicurezza

- Password nel Keychain di macOS, mai nel file JSON
- L'app non è firmata con certificato Apple: al primo avvio → tasto destro → Apri
- La query AI non si auto-esegue: va revisionata nell'editor prima di Esegui
