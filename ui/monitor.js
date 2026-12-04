/* Terminal Velocity — renderer testuale del monitor in tempo reale (stile htop).
   Script classico: espone il global TVMonitor; in Node è un modulo CommonJS per i test. */
"use strict";

const TVMonitor = (() => {
  const W = 72;          // larghezza totale riga, cornice inclusa
  const INNER = W - 4;   // "│ " + contenuto + " │"
  const BAR = 20;
  const COL = 34;        // colonna dove iniziano sparkline / testo destro
  const HOT = 85;
  const SPARK = "▁▂▃▄▅▆▇█";

  const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
  const len = (s) => [...s].length;
  const cut = (s, n) => [...s].slice(0, n).join("");
  const pad = (s, n) => { s = cut(String(s), n); return s + " ".repeat(n - len(s)); };
  const padL = (s, n) => { s = cut(String(s), n); return " ".repeat(n - len(s)) + s; };
  const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));

  function bar(pct, width) {
    const n = Math.round((clamp(pct, 0, 100) / 100) * width);
    return "█".repeat(n) + "░".repeat(width - n);
  }

  function spark(values, max) {
    return values.map((v) => SPARK[max > 0 ? clamp(Math.floor((v / max) * 8), 0, 7) : 0]).join("");
  }

  function fmtBytes(n) {
    const units = ["B", "K", "M", "G", "T"];
    let i = 0;
    while (n >= 1024 && i < units.length - 1) { n /= 1024; i++; }
    return (i > 0 && n < 10 ? n.toFixed(1) : String(Math.round(n))) + units[i];
  }

  function fmtUptime(secs) {
    const d = Math.floor(secs / 86400), h = Math.floor((secs % 86400) / 3600), m = Math.floor((secs % 3600) / 60);
    if (d > 0) return `${d}d ${h}h`;
    if (h > 0) return `${h}h ${m}m`;
    return `${m}m`;
  }

  // Una riga = lista di segmenti [testo, hot?]; larghezza calcolata sul testo, escape in uscita.
  const seg = (t, hot = false) => [String(t), hot];
  const html = (segs) => segs.map(([t, hot]) => (hot ? `<span class="hot">${esc(t)}</span>` : esc(t))).join("");

  function row(segs) {
    let used = 0;
    const out = [];
    for (const [t, hot] of segs) {
      const room = INNER - used;
      if (room <= 0) break;
      const s = cut(t, room);
      used += len(s);
      out.push([s, hot]);
    }
    return html([seg("│ "), ...out, seg(" ".repeat(INNER - used) + " │")]);
  }

  function frame(left, right, l = "┌", r = "┐") {
    // l + "─ " + left + " " + ─(fill ≥ 1) + [" " + right + " ─"] + r
    const rightPart = right ? ` ${cut(right, W - 12)} ─` : "";
    const fixed = 4 + 1 + len(rightPart);
    const leftTxt = cut(left, W - fixed - 1);
    const fill = W - fixed - len(leftTxt);
    return esc(`${l}─ ${leftTxt} ` + "─".repeat(fill) + rightPart + r);
  }

  const section = (title) => frame(title, "", "├", "┤");
  const pctTxt = (p) => padL(`${Math.round(p)}%`, 4);

  function meter(label, pct, right) {
    return row([seg(pad(label, 4) + " ["), seg(bar(pct, BAR)), seg("] "), seg(pctTxt(pct), pct > HOT), seg("  "), seg(right)]);
  }

  function render(s, hist) {
    const sw = INNER - COL;
    const tail = (a) => a.slice(-sw);
    const memUsed = Math.max(0, s.mem_total_kb - s.mem_avail_kb);
    const memPct = s.mem_total_kb ? (memUsed / s.mem_total_kb) * 100 : 0;
    const swapUsed = Math.max(0, s.swap_total_kb - s.swap_free_kb);
    const netMax = Math.max(0, ...hist.rx, ...hist.tx);
    const loadTxt = `up ${fmtUptime(s.uptime_secs)} ── load ${s.load.map((x) => x.toFixed(2)).join(" ")}`;

    const lines = [
      frame(s.hostname, loadTxt),
      meter("CPU", s.cpu_pct, spark(tail(hist.cpu), 100)),
      meter("RAM", memPct, `${fmtBytes(memUsed * 1024)} / ${fmtBytes(s.mem_total_kb * 1024)}  swap ${fmtBytes(swapUsed * 1024)}`),
      row([seg(pad(`NET  ↓ ${fmtBytes(s.net_rx_bps)}/s  ↑ ${fmtBytes(s.net_tx_bps)}/s`, COL)), seg(spark(tail(hist.rx), netMax))]),
      section("DISCHI"),
      ...s.disks.map((d) => row([
        seg(pad(d.mount, 14) + " ["), seg(bar(d.used_pct, BAR)), seg("] "),
        seg(pctTxt(d.used_pct), d.used_pct > HOT), seg(d.used_pct > HOT ? " ! " : "   "),
        seg(`liberi ${fmtBytes(d.avail_kb * 1024)} di ${fmtBytes(d.size_kb * 1024)}`),
      ])),
      section(`PROCESSI (top CPU, ${s.nproc} core)`),
      ...(s.procs.length
        ? s.procs.map((p) => row([
            seg(padL(p.pid, 7) + "  " + pad(p.name, 18) + " "),
            seg(padL(`${p.cpu_pct.toFixed(1)}%`, 7), p.cpu_pct > HOT),
            seg("  " + padL(fmtBytes(p.rss_kb * 1024), 6)),
          ]))
        : [row([seg("  in attesa del secondo campione…")])]),
      esc("└" + "─".repeat(W - 2) + "┘"),
    ];
    return lines.join("\n");
  }

  return { bar, spark, fmtBytes, fmtUptime, render };
})();

if (typeof module === "object" && module.exports) module.exports = TVMonitor;
