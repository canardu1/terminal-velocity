"use strict";
const test = require("node:test");
const assert = require("node:assert/strict");
const { bar, spark, fmtBytes, fmtUptime, render } = require("../monitor.js");

const GiB = 1024 ** 3;
function sample(over = {}) {
  return {
    hostname: "web01.cliente.it", uptime_secs: 41 * 86400 + 3 * 3600, load: [0.42, 0.38, 0.35], nproc: 4,
    cpu_pct: 48, mem_total_kb: 8000000, mem_avail_kb: 2300000, swap_total_kb: 1000000, swap_free_kb: 800000,
    net_rx_bps: 1.2 * 1024 * 1024, net_tx_bps: 340 * 1024,
    disks: [
      { mount: "/", size_kb: 52428800, avail_kb: 7130317, used_pct: 86 },
      { mount: "/var", size_kb: 209715200, avail_kb: 144703488, used_pct: 31 },
    ],
    procs: [{ pid: 2211, name: "mysqld", cpu_pct: 21.4, rss_kb: 1992294 }],
    ...over,
  };
}
const hist = { cpu: [10, 50, 90], rx: [0, 1000, 2000], tx: [0, 500, 100] };
const visible = (html) => html.replace(/<[^>]+>/g, "")
  .replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&amp;/g, "&");

test("bar", () => {
  assert.equal(bar(50, 10), "█████░░░░░");
  assert.equal(bar(130, 4), "████");
  assert.equal(bar(-5, 3), "░░░");
});

test("spark", () => {
  assert.equal(spark([0, 50, 100], 100), "▁▅█");
  assert.equal(spark([3, 3], 0), "▁▁");
});

test("fmtBytes", () => {
  assert.equal(fmtBytes(200), "200B");
  assert.equal(fmtBytes(1536), "1.5K");
  assert.equal(fmtBytes(5.6 * GiB), "5.6G");
  assert.equal(fmtBytes(200 * GiB), "200G");
});

test("fmtUptime", () => {
  assert.equal(fmtUptime(41 * 86400 + 3 * 3600), "41d 3h");
  assert.equal(fmtUptime(3 * 3600 + 12 * 60), "3h 12m");
  assert.equal(fmtUptime(720), "12m");
});

test("render_hot_disk", () => {
  const out = render(sample(), hist);
  assert.match(out, /<span class="hot">\s*86%<\/span>/);
  assert.doesNotMatch(out, /<span class="hot">\s*31%<\/span>/);
});

test("render_escapes_html", () => {
  const out = render(sample({ hostname: "<b>x</b>", procs: [{ pid: 1, name: "a&b", cpu_pct: 1, rss_kb: 1 }] }), hist);
  assert.ok(!out.includes("<b>x</b>"));
  assert.ok(out.includes("&lt;b&gt;"));
  assert.ok(out.includes("a&amp;b"));
});

test("render_line_width", () => {
  const long = sample({ hostname: "h".repeat(120), disks: [{ mount: "/mnt/" + "x".repeat(80), size_kb: 1, avail_kb: 1, used_pct: 1 }] });
  for (const s of [sample(), long]) {
    const lines = visible(render(s, hist)).split("\n");
    assert.ok(lines.length > 8);
    for (const l of lines) assert.equal([...l].length, 72, JSON.stringify(l));
  }
});
