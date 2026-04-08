// ============================================================================
// State
// ============================================================================
let allRuns = [];
let loaded = false;
let adoptionData = null;
let adoptionLoaded = false;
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
  return fmtC(r.raw_input_bytes) + " \u2192 " + fmtC(r.summary_bytes);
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
function fmtTokB(b) {
  const t = Math.round(b / 4);
  if (t < 1000) return t.toLocaleString();
  if (t < 1e6) return (t / 1000).toFixed(1) + "k";
  return (t / 1e6).toFixed(1) + "M";
}
function shortProj(p) { return p.replace(/^~\/dev\//, ""); }
function toolCat(name) {
  if (name === "Bash") return "bash";
  if (name === "Read") return "read";
  if (name === "Edit" || name === "Write") return "edit";
  if (name.startsWith("mcp_") || name.startsWith("mcp__")) return "mcp";
  return "other";
}
function pctStr(n, total) { return total === 0 ? "0%" : ((n / total) * 100).toFixed(1) + "%"; }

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
  if (pathPart === "adoption" || pathPart.startsWith("adoption")) {
    const sub = pathPart.slice("adoption".length).replace(/^\//, "") || "overview";
    const f = params.get("f") || "all";
    const since = params.get("since") || "";
    return { view: "adoption", sub, q, p, f, since };
  }
  return { view: "runs", q, p };
}

function buildHash(view, extra) {
  let path = "";
  if (view === "runs") path = "";
  else if (view === "dirs") path = "dirs";
  else if (view === "dir") path = "dir/" + encodeURIComponent(extra.dir);
  else if (view === "run") path = "run/" + encodeURIComponent(extra.id);
  else if (view === "adoption") {
    path = "adoption" + (extra && extra.sub && extra.sub !== "overview" ? "/" + extra.sub : "");
  }

  const params = new URLSearchParams();
  if (extra && extra.q) params.set("q", extra.q);
  if (extra && extra.p && extra.p > 1) params.set("p", String(extra.p));
  if (extra && extra.f && extra.f !== "all") params.set("f", extra.f);
  if (extra && extra.since) params.set("since", extra.since);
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

async function ensureAdoption() {
  if (adoptionLoaded) return;
  const res = await fetch("/api/adoption");
  adoptionData = await res.json();
  adoptionLoaded = true;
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
      <a href="#/adoption" class="nav-link" data-nav="adoption">Adoption</a>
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
    const cwd = run.cwd || "";
    if (cwd) {
      const dirHash = buildHash("dir", { dir: cwd });
      badges += `<span class="badge cwd" title="${esc(cwd)}"><a href="${dirHash}">${esc(shortDir(cwd))}</a></span>`;
    }
    badges += `<span class="badge mono">${esc(runId)}</span>`;

    const arrowSvg = '<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" opacity="0.25"><line x1="5" y1="12" x2="19" y2="12"/><polyline points="12 5 19 12 12 19"/></svg>';

    const columns =
      col("Raw Input", fmt(run.raw_input_bytes), run.raw_input) +
      `<div class="col-arrow">${arrowSvg}</div>` +
      col("Summary", fmt(run.summary_bytes), run.summary);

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
    case "adoption": await renderAdoptionView(route); break;
    default: await renderRunsView(route); break;
  }
}

// ============================================================================
// Adoption View
// ============================================================================
const ADOPT_FILTERS = [
  { key: "all", label: "All" },
  { key: "bash", label: "Bash" },
  { key: "bash-no-tldr", label: "Bash (no tldr)" },
  { key: "bash-tldr", label: "Bash (tldr)" },
  { key: "read", label: "Read" },
  { key: "edit", label: "Edit/Write" },
  { key: "mcp", label: "MCP" },
  { key: "other", label: "Other" },
];

function matchesAdoptFilter(c, f) {
  if (f === "all") return true;
  if (f === "bash") return c.tool_name === "Bash";
  if (f === "bash-no-tldr") return c.tool_name === "Bash" && !c.uses_tldr;
  if (f === "bash-tldr") return c.tool_name === "Bash" && c.uses_tldr;
  if (f === "read") return c.tool_name === "Read";
  if (f === "edit") return c.tool_name === "Edit" || c.tool_name === "Write";
  if (f === "mcp") return toolCat(c.tool_name) === "mcp";
  if (f === "other") return toolCat(c.tool_name) === "other";
  return true;
}

function filterBySince(items, since) {
  if (!since) return items;
  const cutoff = new Date(since + "T00:00:00").getTime();
  return items.filter(c => new Date(c.timestamp).getTime() >= cutoff);
}

function adoptStats(calls) {
  const total = calls.length;
  const totalOut = calls.reduce((s, c) => s + c.output_bytes, 0);
  const bash = calls.filter(c => c.tool_name === "Bash");
  const bashOut = bash.reduce((s, c) => s + c.output_bytes, 0);
  const tldr = bash.filter(c => c.uses_tldr).length;
  return {
    total, totalOut, bashCount: bash.length, bashOut,
    tldrCount: tldr,
    tldrPct: bash.length > 0 ? (tldr / bash.length) * 100 : 0,
    avgBash: bash.length > 0 ? bashOut / bash.length : 0,
  };
}

function adoptionStatsBar(s) {
  const pctClass = s.tldrPct >= 50 ? "ratio-green" : s.tldrPct >= 20 ? "ratio-yellow" : "ratio-red";
  return `<div class="stats-row stats-row-5">
    <div class="stat-card accent"><div class="stat-val">${fmtTokB(s.totalOut)}</div><div class="stat-lbl">tokens burned</div></div>
    <div class="stat-card"><div class="stat-val">${s.total.toLocaleString()}</div><div class="stat-lbl">tool calls</div></div>
    <div class="stat-card"><div class="stat-val">${s.bashCount.toLocaleString()}</div><div class="stat-lbl">bash calls</div></div>
    <div class="stat-card"><div class="stat-val"><span class="pill ${pctClass}">${s.tldrPct.toFixed(1)}%</span></div><div class="stat-lbl">tldr adoption</div></div>
    <div class="stat-card"><div class="stat-val">${fmt(Math.round(s.avgBash))}</div><div class="stat-lbl">avg bash output</div></div>
  </div>`;
}

function adoptionSubNav(active, route) {
  const link = (sub, label) => {
    const h = buildHash("adoption", { sub, since: route.since });
    return `<span class="sub-link${active === sub ? " active" : ""}" data-sub="${sub}" data-since="${esc(route.since || "")}">${label}</span>`;
  };
  return `<div class="sub-nav">
    ${link("overview", "Overview")}
    ${link("calls", "All Calls")}
    ${link("projects", "Projects")}
    ${link("top", "Top Burners")}
  </div>`;
}

function sinceBar(since, route) {
  return `<div class="since-bar">
    <span class="since-label">Since:</span>
    <button class="since-btn${!since ? " active" : ""}" data-since="">All time</button>
    <input type="date" class="since-input" id="since-input" value="${esc(since || "")}">
    ${since ? `<span class="since-active">from ${since}</span>` : ""}
  </div>`;
}

function adoptFilterBar(currentFilter) {
  return `<div class="filter-bar">${ADOPT_FILTERS.map(
    f => `<button class="filter-btn${f.key === currentFilter ? " active" : ""}" data-filter="${f.key}">${f.label}</button>`
  ).join("")}</div>`;
}

function toolBreakdownPanel(calls) {
  const cats = {};
  for (const c of calls) {
    const cat = c.tool_name === "Bash" && c.uses_tldr ? "Bash+tldr" : c.tool_name;
    if (!cats[cat]) cats[cat] = { count: 0, bytes: 0 };
    cats[cat].count++;
    cats[cat].bytes += c.output_bytes;
  }
  const sorted = Object.entries(cats).sort((a, b) => b[1].bytes - a[1].bytes);
  const maxBytes = sorted.length > 0 ? sorted[0][1].bytes : 1;
  const totalBytes = calls.reduce((s, c) => s + c.output_bytes, 0);

  let rows = "";
  for (const [name, data] of sorted) {
    const barW = (data.bytes / maxBytes) * 100;
    rows += `<div class="breakdown-row">
      <span class="breakdown-name">${esc(name)}</span>
      <span class="breakdown-count">${data.count.toLocaleString()}</span>
      <span class="breakdown-bytes">${fmt(data.bytes)}</span>
      <span class="breakdown-pct">${pctStr(data.bytes, totalBytes)}</span>
      <div class="breakdown-bar-wrap"><div class="breakdown-bar" style="width:${barW.toFixed(1)}%"></div></div>
    </div>`;
  }

  return `<div class="panel">
    <div class="panel-header"><h2>Token Burn by Tool Type</h2></div>
    <div class="breakdown-header">
      <span class="breakdown-name bh">Tool</span>
      <span class="breakdown-count bh">Calls</span>
      <span class="breakdown-bytes bh">Output</span>
      <span class="breakdown-pct bh">Share</span>
      <div class="breakdown-bar-wrap"></div>
    </div>
    ${rows}
  </div>`;
}

function topCommandsPanel(calls) {
  const bash = calls.filter(c => c.tool_name === "Bash");
  const groups = {};
  for (const c of bash) {
    const key = c.command.length > 80 ? c.command.slice(0, 80) + "..." : c.command;
    if (!groups[key]) groups[key] = { count: 0, total: 0, tldr: c.uses_tldr };
    groups[key].count++;
    groups[key].total += c.output_bytes;
  }
  const top = Object.entries(groups)
    .map(([cmd, d]) => ({ cmd, count: d.count, total: d.total, avg: d.total / d.count, tldr: d.tldr }))
    .sort((a, b) => b.total - a.total)
    .slice(0, 20);

  let rows = "";
  for (const c of top) {
    const tag = c.tldr ? '<span class="tag tag-tldr">tldr</span>' : "";
    rows += `<tr>
      <td class="c-cmd" title="${esc(c.cmd)}">${esc(c.cmd)}</td>
      <td class="c-num">${fmtC(c.total)}</td>
      <td class="c-num">${c.count}</td>
      <td class="c-num">${fmtC(Math.round(c.avg))}</td>
      <td>${tag}</td>
    </tr>`;
  }

  return `<div class="panel">
    <div class="panel-header"><h2>Top Bash Patterns by Output</h2></div>
    <div class="table-wrap"><table>
      <thead><tr><th>Command</th><th style="width:70px">Total</th><th style="width:50px">Runs</th><th style="width:60px">Avg</th><th style="width:45px"></th></tr></thead>
      <tbody>${rows}</tbody>
    </table></div>
  </div>`;
}

function wireAdoptionEvents(route) {
  // Sub-nav
  document.querySelectorAll(".sub-link").forEach(el => {
    el.addEventListener("click", () => {
      navigate(buildHash("adoption", { sub: el.dataset.sub, since: route.since }));
    });
  });
  // Since bar
  document.querySelectorAll(".since-btn").forEach(btn => {
    btn.addEventListener("click", () => {
      navigate(buildHash("adoption", { sub: route.sub, since: "", f: route.f, q: route.q }));
    });
  });
  const sinceInput = document.getElementById("since-input");
  if (sinceInput) {
    sinceInput.addEventListener("change", () => {
      navigate(buildHash("adoption", { sub: route.sub, since: sinceInput.value, f: route.f, q: route.q, p: 1 }));
    });
  }
  // Filter buttons
  document.querySelectorAll(".filter-btn").forEach(btn => {
    btn.addEventListener("click", () => {
      navigate(buildHash("adoption", { sub: route.sub, since: route.since, f: btn.dataset.filter, q: route.q, p: 1 }));
    });
  });
  // Pagination
  document.querySelectorAll(".adopt-pg-btn[data-pg]").forEach(btn => {
    btn.addEventListener("click", () => {
      const p = parseInt(btn.dataset.pg, 10);
      navigate(buildHash("adoption", { sub: route.sub, since: route.since, f: route.f, q: route.q, p }));
    });
  });
  // Search
  const searchInput = document.getElementById("adopt-search");
  if (searchInput) {
    let debounce;
    searchInput.addEventListener("input", () => {
      clearTimeout(debounce);
      debounce = setTimeout(() => {
        navigate(buildHash("adoption", { sub: route.sub, since: route.since, f: route.f, q: searchInput.value, p: 1 }));
      }, 200);
    });
  }
}

function adoptPaginate(page, total) {
  if (total <= 1) return "";
  let html = '<div class="pagination">';
  html += `<button class="adopt-pg-btn pg-btn" data-pg="${page - 1}" ${page <= 1 ? "disabled" : ""}>\u2190</button>`;
  const nums = [];
  for (let i = 1; i <= total; i++) {
    if (i === 1 || i === total || Math.abs(i - page) <= 2) nums.push(i);
    else if (nums[nums.length - 1] !== "...") nums.push("...");
  }
  for (const n of nums) {
    if (n === "...") html += '<span class="pg-dots">...</span>';
    else html += `<button class="adopt-pg-btn pg-btn${n === page ? " pg-active" : ""}" data-pg="${n}">${n}</button>`;
  }
  html += `<button class="adopt-pg-btn pg-btn" data-pg="${page + 1}" ${page >= total ? "disabled" : ""}>\u2192</button>`;
  html += "</div>";
  return html;
}

async function renderAdoptionView(route) {
  await ensureAdoption();
  const app = document.getElementById("app");
  setActiveNav("adoption");

  if (!adoptionData || !adoptionData.length) {
    app.innerHTML = header() + '<section class="panel"><div class="empty">No agent data found</div></section>';
    return;
  }

  // For now, use first agent source (claude-code). Multi-agent: tabs later.
  const agent = adoptionData[0];
  const allCalls = agent.calls;
  const filtered = filterBySince(allCalls, route.since);
  const stats = adoptStats(filtered);
  const sub = route.sub || "overview";

  app.innerHTML = header() + adoptionSubNav(sub, route) + sinceBar(route.since, route) + adoptionStatsBar(stats);

  if (sub === "overview") {
    app.innerHTML += `<div class="two-col">${toolBreakdownPanel(filtered)}${topCommandsPanel(filtered)}</div>`;
  } else if (sub === "calls") {
    let items = filtered;
    const f = route.f || "all";
    if (f !== "all") items = items.filter(c => matchesAdoptFilter(c, f));
    if (route.q) {
      const q = route.q.toLowerCase();
      items = items.filter(c => c.command.toLowerCase().includes(q) || c.tool_name.toLowerCase().includes(q) || c.project.toLowerCase().includes(q));
    }
    const page = Math.max(1, route.p || 1);
    const pages = Math.ceil(items.length / PAGE_SIZE);
    const slice = items.slice((page - 1) * PAGE_SIZE, page * PAGE_SIZE);

    let rows = "";
    for (const c of slice) {
      const tags = [];
      if (c.uses_tldr) tags.push('<span class="tag tag-tldr">tldr</span>');
      if (c.tool_name === "Bash" && c.output_bytes > 5000 && !c.uses_tldr) tags.push('<span class="tag tag-hot">!</span>');
      rows += `<tr>
        <td class="c-time">${esc(fmtTime(c.timestamp))}</td>
        <td class="c-tool"><span class="tool-badge tool-${toolCat(c.tool_name)}">${esc(c.tool_name)}</span></td>
        <td class="c-cmd" title="${esc(c.command)}">${esc(c.command)}</td>
        <td class="c-bytes">${fmtC(c.output_bytes)}</td>
        <td>${tags.join(" ")}</td>
        <td class="c-proj" title="${esc(c.project)}">${esc(shortProj(c.project))}</td>
      </tr>`;
    }

    app.innerHTML += `<section class="panel">
      <div class="panel-header">
        <h2>${items.length.toLocaleString()} calls</h2>
        <div class="search-wrap"><input type="text" class="search-input" id="adopt-search" placeholder="Search..." value="${esc(route.q)}" autocomplete="off"></div>
      </div>
      ${adoptFilterBar(f)}
      <div class="table-wrap"><table>
        <thead><tr>
          <th style="width:115px">Time</th>
          <th style="width:70px">Tool</th>
          <th>Command</th>
          <th style="width:70px">Output</th>
          <th style="width:55px"></th>
          <th style="width:140px">Project</th>
        </tr></thead>
        <tbody>${rows || '<tr><td colspan="6" class="empty">No calls found</td></tr>'}</tbody>
      </table></div>
      ${adoptPaginate(page, pages)}
    </section>`;
  } else if (sub === "projects") {
    // Recompute from filtered calls
    const projMap = {};
    for (const c of filtered) {
      if (!projMap[c.project]) projMap[c.project] = { sessions: new Set(), calls: 0, bash: 0, tldr: 0, totalOut: 0, bashOut: 0 };
      const p = projMap[c.project];
      p.sessions.add(c.session_id);
      p.calls++;
      p.totalOut += c.output_bytes;
      if (c.tool_name === "Bash") {
        p.bash++;
        p.bashOut += c.output_bytes;
        if (c.uses_tldr) p.tldr++;
      }
    }
    const projList = Object.entries(projMap)
      .map(([name, d]) => ({ project: name, sessions: d.sessions.size, calls: d.calls, bash: d.bash, tldr: d.tldr, tldrPct: d.bash > 0 ? (d.tldr / d.bash) * 100 : 0, totalOut: d.totalOut, bashOut: d.bashOut }))
      .sort((a, b) => b.totalOut - a.totalOut);

    const maxOut = projList.length > 0 ? projList[0].totalOut : 1;

    let rows = "";
    for (const p of projList) {
      const barW = (p.totalOut / maxOut) * 100;
      const pctClass = p.tldrPct >= 50 ? "ratio-green" : p.tldrPct >= 20 ? "ratio-yellow" : "ratio-red";
      rows += `<div class="proj-row">
        <span class="proj-name" title="${esc(p.project)}">${esc(p.project)}</span>
        <span class="proj-stat">${p.sessions} sess</span>
        <span class="proj-stat">${p.bash} bash</span>
        <span class="proj-stat">${fmtC(p.totalOut)}</span>
        <span class="proj-stat"><span class="pill ${pctClass}">${p.tldrPct.toFixed(0)}%</span> tldr</span>
        <div class="proj-bar-wrap"><div class="proj-bar" style="width:${barW.toFixed(1)}%"></div></div>
      </div>`;
    }

    app.innerHTML += `<section class="panel">
      <div class="panel-header"><h2>${projList.length} Projects</h2></div>
      ${rows}
    </section>`;
  } else if (sub === "top") {
    let items = filtered;
    const f = route.f || "all";
    if (f !== "all") items = items.filter(c => matchesAdoptFilter(c, f));
    items = [...items].sort((a, b) => b.output_bytes - a.output_bytes).slice(0, 100);

    let rows = "";
    for (let i = 0; i < items.length; i++) {
      const c = items[i];
      const tags = [];
      if (c.uses_tldr) tags.push('<span class="tag tag-tldr">tldr</span>');
      else if (c.tool_name === "Bash") tags.push('<span class="tag tag-hot">no tldr</span>');
      rows += `<tr>
        <td class="c-rank">${i + 1}</td>
        <td class="c-bytes burn-val">${fmt(c.output_bytes)}</td>
        <td class="c-tool"><span class="tool-badge tool-${toolCat(c.tool_name)}">${esc(c.tool_name)}</span></td>
        <td class="c-cmd" title="${esc(c.command)}">${esc(c.command)}</td>
        <td class="c-time">${esc(fmtTime(c.timestamp))}</td>
        <td class="c-proj" title="${esc(c.project)}">${esc(shortProj(c.project))}</td>
        <td>${tags.join(" ")}</td>
      </tr>`;
    }

    app.innerHTML += `<section class="panel">
      <div class="panel-header"><h2>Top ${items.length} by Output Size</h2></div>
      ${adoptFilterBar(f)}
      <div class="table-wrap"><table>
        <thead><tr>
          <th style="width:35px">#</th>
          <th style="width:85px">Output</th>
          <th style="width:70px">Tool</th>
          <th>Command</th>
          <th style="width:115px">Time</th>
          <th style="width:130px">Project</th>
          <th style="width:65px"></th>
        </tr></thead>
        <tbody>${rows}</tbody>
      </table></div>
    </section>`;
  }

  wireAdoptionEvents(route);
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
    case "adoption": renderAdoptionView(r); break;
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
