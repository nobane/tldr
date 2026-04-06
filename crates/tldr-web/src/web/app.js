// ============================================================================
// State
// ============================================================================
let allRuns = [];
let loaded = false;
const PAGE_SIZE = 50;

// ============================================================================
// Formatting helpers
// ============================================================================
function fmt(b) {
  if (b < 1024) return b + " B";
  if (b < 1048576) return (b / 1024).toFixed(1) + " KB";
  return (b / 1048576).toFixed(1) + " MB";
}
function fmtC(b) {
  if (b < 1024) return b + "B";
  if (b < 1048576) return (b / 1024).toFixed(1) + "K";
  return (b / 1048576).toFixed(1) + "M";
}
function fmtMs(ms) {
  return ms < 1000 ? ms + "ms" : (ms / 1000).toFixed(1) + "s";
}
function fmtTok(inB, outB) {
  const t = Math.round(Math.max(0, inB - outB) / 4);
  if (t < 1000) return t.toLocaleString();
  if (t < 1e6) return (t / 1000).toFixed(1) + "k";
  return (t / 1e6).toFixed(1) + "M";
}
function esc(s) {
  if (s == null) return "";
  const d = document.createElement("div");
  d.textContent = String(s);
  return d.innerHTML;
}
function ioStr(r) {
  const A = " \u2192 ";
  if (r.dedup_original_bytes)
    return fmtC(r.dedup_original_bytes) + A + fmtC(r.dedup_deduped_bytes) + A + fmtC(r.summary_bytes);
  return fmtC(r.raw_input_bytes) + A + fmtC(r.summary_bytes);
}
function rClass(ratio) {
  const p = (ratio || 0) * 100;
  return p >= 80 ? "ratio-green" : p >= 50 ? "ratio-yellow" : "ratio-red";
}
function fmtTime(ts) {
  const d = new Date(ts);
  return d.toLocaleDateString(undefined, { month: "short", day: "numeric" }) +
    " " + d.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
}
function shortDir(p) {
  if (!p) return "(unknown)";
  const s = p.replace(/^\/home\/[^/]+\//, "~/");
  return s;
}

// ============================================================================
// Router
// ============================================================================
// Routes:
//   #/           — all runs
//   #/dirs       — directory list
//   #/dir/<path> — runs for a specific directory
//   #/run/<id>   — run detail (id = file stem)
//   query: ?q=search&p=page
function navigate(hash) {
  if (location.hash !== hash) location.hash = hash;
}

function parseRoute() {
  const raw = location.hash.replace(/^#\/?/, "");
  const [pathPart, queryPart] = raw.split("?");
  const params = new URLSearchParams(queryPart || "");
  const q = params.get("q") || "";
  const p = parseInt(params.get("p") || "1", 10);

  if (pathPart.startsWith("run/")) {
    return { view: "run", id: decodeURIComponent(pathPart.slice(4)), q, p };
  }
  if (pathPart === "dirs") {
    return { view: "dirs", q, p };
  }
  if (pathPart.startsWith("dir/")) {
    return { view: "dir", dir: decodeURIComponent(pathPart.slice(4)), q, p };
  }
  return { view: "runs", q, p };
}

function buildHash(view, extra) {
  let path = "";
  if (view === "runs") path = "";
  else if (view === "dirs") path = "dirs";
  else if (view === "dir") path = "dir/" + encodeURIComponent(extra.dir);
  else if (view === "run") path = "run/" + encodeURIComponent(extra.id);

  const params = new URLSearchParams();
  if (extra && extra.q) params.set("q", extra.q);
  if (extra && extra.p && extra.p > 1) params.set("p", String(extra.p));
  const qs = params.toString();
  return "#/" + path + (qs ? "?" + qs : "");
}

// ============================================================================
// Data
// ============================================================================
async function ensureData() {
  if (loaded) return;
  const res = await fetch("/api/runs");
  allRuns = await res.json();
  loaded = true;
}

function filterRuns(runs, q) {
  if (!q) return runs;
  const lq = q.toLowerCase();
  return runs.filter(r =>
    r.question.toLowerCase().includes(lq) ||
    r.model.toLowerCase().includes(lq) ||
    r.cwd.toLowerCase().includes(lq)
  );
}

function computeStats(runs) {
  const n = runs.length;
  if (!n) return { n: 0, avgR: 0, tIn: 0, tOut: 0, avgMs: 0 };
  let sR = 0, tIn = 0, tOut = 0, tMs = 0;
  for (const r of runs) {
    sR += r.compression_ratio || 0;
    tIn += r.raw_input_bytes || 0;
    tOut += r.summary_bytes || 0;
    tMs += r.duration_ms || 0;
  }
  return { n, avgR: sR / n, tIn, tOut, avgMs: tMs / n };
}

function groupByDir(runs) {
  const m = {};
  for (const r of runs) {
    const d = r.cwd || "(unknown)";
    (m[d] || (m[d] = [])).push(r);
  }
  return Object.entries(m).sort((a, b) => b[1].length - a[1].length);
}

// ============================================================================
// Components
// ============================================================================
function header() {
  return `<header>
    <div class="logo">
      <a href="#/" class="logo-link">
        <svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5"><path d="M12 2L12 8"/><path d="M8 8H16V12C16 16 14 20 12 22C10 20 8 16 8 12V8Z"/><circle cx="12" cy="14" r="2"/></svg>
        <span class="logo-text">tldr</span>
      </a>
    </div>
    <nav class="nav">
      <a href="#/" class="nav-link" data-nav="runs">Runs</a>
      <a href="#/dirs" class="nav-link" data-nav="dirs">Directories</a>
    </nav>
  </header>`;
}

function statsBar(s) {
  return `<div class="stats-row">
    <div class="stat-card accent"><div class="stat-val">${s.n ? ((s.avgR * 100).toFixed(1) + "%") : "--"}</div><div class="stat-lbl">avg compression</div></div>
    <div class="stat-card"><div class="stat-val">${s.n ? ("~" + fmtTok(s.tIn, s.tOut)) : "--"}</div><div class="stat-lbl">tokens saved</div></div>
    <div class="stat-card"><div class="stat-val">${s.n ? (fmt(s.tIn) + " / " + fmt(s.tOut)) : "--"}</div><div class="stat-lbl">in / out</div></div>
    <div class="stat-card"><div class="stat-val">${s.n ? fmtMs(Math.round(s.avgMs)) : "--"}</div><div class="stat-lbl">avg latency</div></div>
  </div>`;
}

function searchBar(q, placeholder, onInput) {
  // returns element, not string
  const wrap = document.createElement("div");
  wrap.className = "search-wrap";
  const input = document.createElement("input");
  input.type = "text";
  input.className = "search-input";
  input.placeholder = placeholder || "Filter...";
  input.value = q || "";
  input.autocomplete = "off";
  let debounce;
  input.addEventListener("input", () => {
    clearTimeout(debounce);
    debounce = setTimeout(() => onInput(input.value), 150);
  });
  wrap.appendChild(input);
  return wrap;
}

function pagination(page, totalPages, onChange) {
  if (totalPages <= 1) return "";
  const el = document.createElement("div");
  el.className = "pagination";

  const prev = document.createElement("button");
  prev.textContent = "\u2190";
  prev.className = "pg-btn";
  prev.disabled = page <= 1;
  prev.onclick = () => onChange(page - 1);
  el.appendChild(prev);

  // Show page numbers with ellipsis
  const pages = [];
  for (let i = 1; i <= totalPages; i++) {
    if (i === 1 || i === totalPages || Math.abs(i - page) <= 2) {
      pages.push(i);
    } else if (pages[pages.length - 1] !== "...") {
      pages.push("...");
    }
  }
  for (const pg of pages) {
    if (pg === "...") {
      const sp = document.createElement("span");
      sp.className = "pg-dots";
      sp.textContent = "...";
      el.appendChild(sp);
    } else {
      const btn = document.createElement("button");
      btn.textContent = pg;
      btn.className = "pg-btn" + (pg === page ? " pg-active" : "");
      btn.onclick = () => onChange(pg);
      el.appendChild(btn);
    }
  }

  const next = document.createElement("button");
  next.textContent = "\u2192";
  next.className = "pg-btn";
  next.disabled = page >= totalPages;
  next.onclick = () => onChange(page + 1);
  el.appendChild(next);

  return el;
}

function runRow(r) {
  const rc = rClass(r.compression_ratio);
  const pct = ((r.compression_ratio || 0) * 100).toFixed(0);
  const sc = r.exit_code === 0 ? "dot-ok" : "dot-err";
  return `<tr data-id="${esc(r.id)}">
    <td class="c-time">${esc(fmtTime(r.timestamp))}</td>
    <td class="c-q"><div class="q-text">${esc(r.question)}</div><div class="q-dir">${esc(shortDir(r.cwd))}</div></td>
    <td class="c-ratio"><span class="pill ${rc}">${pct}%</span></td>
    <td class="c-io">${esc(ioStr(r))}</td>
    <td class="c-ms">${esc(fmtMs(r.duration_ms))}</td>
    <td class="c-model">${esc(r.model)}</td>
    <td class="c-st"><span class="dot ${sc}"></span></td>
  </tr>`;
}

function runsTable(runs, page) {
  const total = runs.length;
  const totalPages = Math.ceil(total / PAGE_SIZE);
  const start = (page - 1) * PAGE_SIZE;
  const slice = runs.slice(start, start + PAGE_SIZE);

  let html = `<div class="table-wrap"><table>
    <thead><tr>
      <th style="width:125px">Time</th>
      <th>Question</th>
      <th style="width:65px">Ratio</th>
      <th style="width:160px">I/O</th>
      <th style="width:75px">Latency</th>
      <th style="width:95px">Model</th>
      <th style="width:35px"></th>
    </tr></thead>
    <tbody>`;

  if (!slice.length) {
    html += '<tr><td colspan="7" class="empty">No runs found</td></tr>';
  } else {
    for (const r of slice) html += runRow(r);
  }
  html += "</tbody></table></div>";

  const container = document.createElement("div");
  container.innerHTML = html;

  // Click delegation
  const tbody = container.querySelector("tbody");
  tbody.addEventListener("click", (e) => {
    const tr = e.target.closest("tr[data-id]");
    if (tr) navigate(buildHash("run", { id: tr.dataset.id }));
  });

  return { el: container, totalPages };
}

// ============================================================================
// Views
// ============================================================================
async function renderRunsView(route) {
  await ensureData();
  const filtered = filterRuns(allRuns, route.q);
  const stats = computeStats(filtered);
  const page = Math.max(1, Math.min(route.p, Math.ceil(filtered.length / PAGE_SIZE) || 1));

  const app = document.getElementById("app");
  app.innerHTML = header() + statsBar(stats) + '<section class="panel" id="panel"></section>';
  setActiveNav("runs");

  const panel = document.getElementById("panel");
  const bar = document.createElement("div");
  bar.className = "panel-header";

  const title = document.createElement("h2");
  title.textContent = `${filtered.length} run${filtered.length !== 1 ? "s" : ""}`;
  bar.appendChild(title);

  bar.appendChild(searchBar(route.q, "Filter runs...", (q) => {
    navigate(buildHash("runs", { q, p: 1 }));
  }));
  panel.appendChild(bar);

  const { el, totalPages } = runsTable(filtered, page);
  panel.appendChild(el);

  const pg = pagination(page, totalPages, (p) => {
    navigate(buildHash("runs", { q: route.q, p }));
  });
  if (pg) panel.appendChild(pg);
}

async function renderDirsView(route) {
  await ensureData();
  const filtered = filterRuns(allRuns, route.q);
  const groups = groupByDir(filtered);
  const stats = computeStats(filtered);

  const app = document.getElementById("app");
  app.innerHTML = header() + statsBar(stats) + '<section class="panel" id="panel"></section>';
  setActiveNav("dirs");

  const panel = document.getElementById("panel");
  const bar = document.createElement("div");
  bar.className = "panel-header";
  const title = document.createElement("h2");
  title.textContent = `${groups.length} director${groups.length !== 1 ? "ies" : "y"}`;
  bar.appendChild(title);
  bar.appendChild(searchBar(route.q, "Filter...", (q) => {
    navigate(buildHash("dirs", { q }));
  }));
  panel.appendChild(bar);

  const list = document.createElement("div");
  list.className = "dir-list";
  for (const [dir, runs] of groups) {
    const s = computeStats(runs);
    const row = document.createElement("a");
    row.className = "dir-row";
    row.href = buildHash("dir", { dir });
    row.innerHTML =
      `<span class="dir-path">${esc(shortDir(dir))}</span>` +
      `<span class="dir-meta">${((s.avgR * 100).toFixed(0))}% avg</span>` +
      `<span class="dir-meta">${fmt(s.tIn)} in</span>` +
      `<span class="dir-count">${runs.length}</span>`;
    list.appendChild(row);
  }
  panel.appendChild(list);
}

async function renderDirView(route) {
  await ensureData();
  const dirRuns = allRuns.filter(r => (r.cwd || "(unknown)") === route.dir);
  const filtered = filterRuns(dirRuns, route.q);
  const stats = computeStats(filtered);
  const page = Math.max(1, Math.min(route.p, Math.ceil(filtered.length / PAGE_SIZE) || 1));

  const app = document.getElementById("app");
  app.innerHTML = header() + statsBar(stats) + '<section class="panel" id="panel"></section>';
  setActiveNav("dirs");

  const panel = document.getElementById("panel");

  // Breadcrumb
  const bc = document.createElement("div");
  bc.className = "breadcrumb";
  bc.innerHTML = `<a href="#/dirs">Directories</a> <span class="bc-sep">/</span> <span>${esc(shortDir(route.dir))}</span>`;
  panel.appendChild(bc);

  const bar = document.createElement("div");
  bar.className = "panel-header";
  const title = document.createElement("h2");
  title.textContent = `${filtered.length} run${filtered.length !== 1 ? "s" : ""}`;
  bar.appendChild(title);
  bar.appendChild(searchBar(route.q, "Filter...", (q) => {
    navigate(buildHash("dir", { dir: route.dir, q, p: 1 }));
  }));
  panel.appendChild(bar);

  const { el, totalPages } = runsTable(filtered, page);
  panel.appendChild(el);

  const pg = pagination(page, totalPages, (p) => {
    navigate(buildHash("dir", { dir: route.dir, q: route.q, p }));
  });
  if (pg) panel.appendChild(pg);
}

// Track which view was active before opening a run detail
let previousHash = "#/";

async function renderRunView(route) {
  await ensureData();

  // Render the underlying view if overlay isn't already showing
  if (!document.getElementById("overlay")) {
    // Render the previous view underneath
    const prevRoute = parseRouteFromHash(previousHash);
    await renderUnderlyingView(prevRoute);
  }

  try {
    const res = await fetch(`/api/runs/${encodeURIComponent(route.id)}`);
    if (!res.ok) throw new Error("Not found");
    const run = await res.json();

    const config = run.config || {};
    const provider = config.provider || run.provider || "";
    const model = config.model || run.model || "";
    const ratio = ((run.compression_ratio || 0) * 100).toFixed(1);
    const ts = new Date(run.timestamp);
    const runId = run.run_id || route.id;

    let badges = `<span class="badge">${esc(ts.toLocaleString())}</span>
      <span class="badge">${esc(provider)} / ${esc(model)}</span>
      <span class="badge accent">${ratio}% compression</span>
      <span class="badge">${fmtMs(run.duration_ms)}</span>`;
    if (run.exit_code !== 0) badges += `<span class="badge err">exit ${run.exit_code}</span>`;
    if (config.thinking != null) badges += `<span class="badge">${config.thinking ? "thinking" : "no-think"}</span>`;
    if (config.num_predict) badges += `<span class="badge">predict:${config.num_predict}</span>`;
    if (run.dedup_info) {
      const d = run.dedup_info;
      badges += `<span class="badge dedup">dedup: -${d.lines_removed} lines (${fmt(d.original_bytes)} \u2192 ${fmt(d.deduped_bytes)})</span>`;
    }
    const cwd = run.cwd || "";
    if (cwd) {
      const dirHash = buildHash("dir", { dir: cwd });
      badges += `<span class="badge cwd" title="${esc(cwd)}"><a href="${dirHash}">${esc(shortDir(cwd))}</a></span>`;
    }
    badges += `<span class="badge mono">${esc(runId)}</span>`;

    const arrowSvg = '<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" opacity="0.25"><line x1="5" y1="12" x2="19" y2="12"/><polyline points="12 5 19 12 12 19"/></svg>';

    let columns;
    if (run.dedup_info && run.dedup_info.deduped_input) {
      const d = run.dedup_info;
      columns =
        col("Raw Input", fmt(d.original_bytes), run.raw_input) +
        `<div class="col-arrow">${arrowSvg}</div>` +
        col("Deduped", fmt(d.deduped_bytes), d.deduped_input) +
        `<div class="col-arrow">${arrowSvg}</div>` +
        col("Summary", fmt(run.summary_bytes), run.summary);
    } else {
      columns =
        col("Raw Input", fmt(run.raw_input_bytes), run.raw_input) +
        `<div class="col-arrow">${arrowSvg}</div>` +
        col("Summary", fmt(run.summary_bytes), run.summary);
    }

    // Remove existing overlay if any
    const old = document.getElementById("overlay");
    if (old) old.remove();

    const overlay = document.createElement("div");
    overlay.id = "overlay";
    overlay.className = "overlay";
    overlay.addEventListener("click", (e) => {
      if (e.target === overlay) closeOverlay();
    });

    overlay.innerHTML = `<div class="detail-panel">
      <div class="detail-hdr">
        <h2>${esc(run.question)}</h2>
        <button class="close-btn" id="overlay-close">
          <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>
        </button>
      </div>
      <div class="badge-row">${badges}</div>
      <div class="detail-body">
        <div class="columns">${columns}</div>
        <details class="prompt-fold">
          <summary>Prompt Sent</summary>
          <pre>${esc(run.prompt_sent || "(empty)")}</pre>
        </details>
      </div>
    </div>`;

    document.body.appendChild(overlay);
    document.getElementById("overlay-close").addEventListener("click", closeOverlay);
  } catch (e) {
    console.error("Failed to load run:", e);
  }
}

function closeOverlay() {
  const overlay = document.getElementById("overlay");
  if (overlay) overlay.remove();
  // Navigate back to the previous view without re-rendering
  if (location.hash !== previousHash) {
    history.replaceState(null, "", previousHash);
  }
}

function parseRouteFromHash(hash) {
  const raw = hash.replace(/^#\/?/, "");
  const [pathPart, queryPart] = raw.split("?");
  const params = new URLSearchParams(queryPart || "");
  const q = params.get("q") || "";
  const p = parseInt(params.get("p") || "1", 10);
  if (pathPart.startsWith("run/")) return { view: "run", id: decodeURIComponent(pathPart.slice(4)), q, p };
  if (pathPart === "dirs") return { view: "dirs", q, p };
  if (pathPart.startsWith("dir/")) return { view: "dir", dir: decodeURIComponent(pathPart.slice(4)), q, p };
  return { view: "runs", q, p };
}

async function renderUnderlyingView(route) {
  switch (route.view) {
    case "dirs": await renderDirsView(route); break;
    case "dir": await renderDirView(route); break;
    default: await renderRunsView(route); break;
  }
}

function col(title, size, text) {
  return `<div class="col"><div class="col-hdr"><h3>${title}</h3><span class="col-size">${size}</span></div><pre>${esc(text || "(empty)")}</pre></div>`;
}

function setActiveNav(name) {
  document.querySelectorAll(".nav-link").forEach(a => {
    a.classList.toggle("active", a.dataset.nav === name);
  });
}

// ============================================================================
// Boot
// ============================================================================
function route() {
  const r = parseRoute();

  if (r.view === "run") {
    renderRunView(r);
    return;
  }

  // Close overlay if navigating away from a run
  const overlay = document.getElementById("overlay");
  if (overlay) overlay.remove();

  // Track this as the underlying view
  previousHash = location.hash;

  switch (r.view) {
    case "dirs": renderDirsView(r); break;
    case "dir": renderDirView(r); break;
    default: renderRunsView(r); break;
  }
}

window.addEventListener("hashchange", route);
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") {
    const overlay = document.getElementById("overlay");
    if (overlay) closeOverlay();
  }
});
document.addEventListener("DOMContentLoaded", () => {
  if (!location.hash) location.hash = "#/";
  route();
});
