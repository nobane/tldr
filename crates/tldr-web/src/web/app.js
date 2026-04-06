// -- State --
let allRuns = [];
const PAGE_SIZE = 100;
let visibleCount = PAGE_SIZE;

// -- Boot --
document.addEventListener("DOMContentLoaded", () => {
  loadRuns();

  document.getElementById("detail-close").addEventListener("click", closeDetail);
  document.getElementById("detail-overlay").addEventListener("click", (e) => {
    if (e.target === e.currentTarget) closeDetail();
  });
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") closeDetail();
  });

  document.getElementById("search").addEventListener("input", () => {
    visibleCount = PAGE_SIZE;
    render();
  });

  document.getElementById("load-more-btn").addEventListener("click", () => {
    visibleCount += PAGE_SIZE;
    render();
  });

  // Tab switching
  for (const tab of document.querySelectorAll(".tab")) {
    tab.addEventListener("click", () => {
      document.querySelectorAll(".tab").forEach((t) => t.classList.remove("active"));
      tab.classList.add("active");
      const view = tab.dataset.view;
      document.getElementById("view-all").style.display = view === "all" ? "" : "none";
      document.getElementById("view-dirs").style.display = view === "dirs" ? "" : "none";
      if (view === "dirs") renderDirView();
    });
  }
});

// -- Formatting --
function fmt(bytes) {
  if (bytes < 1024) return bytes + " B";
  if (bytes < 1048576) return (bytes / 1024).toFixed(1) + " KB";
  return (bytes / 1048576).toFixed(1) + " MB";
}

function fmtCompact(bytes) {
  if (bytes < 1024) return bytes + "B";
  if (bytes < 1048576) return (bytes / 1024).toFixed(1) + "K";
  return (bytes / 1048576).toFixed(1) + "M";
}

function fmtDuration(ms) {
  if (ms < 1000) return ms + "ms";
  return (ms / 1000).toFixed(1) + "s";
}

function fmtTokensSaved(inB, outB) {
  const saved = inB - outB;
  if (saved <= 0) return "0";
  const tok = Math.round(saved / 4);
  if (tok < 1000) return tok.toLocaleString();
  if (tok < 1e6) return (tok / 1000).toFixed(1) + "k";
  return (tok / 1e6).toFixed(1) + "M";
}

function esc(s) {
  if (s == null) return "";
  const d = document.createElement("div");
  d.textContent = String(s);
  return d.innerHTML;
}

const ARROW = " \u2192 ";

function ioStr(run) {
  if (run.dedup_original_bytes) {
    return fmtCompact(run.dedup_original_bytes) + ARROW +
           fmtCompact(run.dedup_deduped_bytes) + ARROW +
           fmtCompact(run.summary_bytes);
  }
  return fmtCompact(run.raw_input_bytes) + ARROW + fmtCompact(run.summary_bytes);
}

function ratioClass(r) {
  const pct = (r || 0) * 100;
  if (pct >= 80) return "ratio-green";
  if (pct >= 50) return "ratio-yellow";
  return "ratio-red";
}

function fmtTime(ts) {
  const d = new Date(ts);
  const date = d.toLocaleDateString(undefined, { month: "short", day: "numeric" });
  const time = d.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
  return date + " " + time;
}

// -- Data --
async function loadRuns() {
  try {
    const res = await fetch("/api/runs");
    allRuns = await res.json();
    render();
  } catch (e) {
    console.error("Failed to load runs:", e);
  }
}

function getFiltered() {
  const q = (document.getElementById("search").value || "").trim().toLowerCase();
  if (!q) return allRuns;
  return allRuns.filter((r) =>
    r.question.toLowerCase().includes(q) ||
    r.model.toLowerCase().includes(q) ||
    r.cwd.toLowerCase().includes(q)
  );
}

// -- Render: All Runs --
function render() {
  const filtered = getFiltered();
  updateStats(filtered);
  renderTable(filtered);
}

function updateStats(runs) {
  const n = runs.length;
  document.getElementById("header-count").textContent = n + " runs";
  if (n === 0) {
    document.getElementById("stat-ratio").textContent = "--";
    document.getElementById("stat-saved").textContent = "--";
    document.getElementById("stat-bytes").textContent = "--";
    document.getElementById("stat-duration").textContent = "--";
    return;
  }
  let sumR = 0, tIn = 0, tOut = 0, tDur = 0;
  for (const r of runs) {
    sumR += r.compression_ratio || 0;
    tIn += r.raw_input_bytes || 0;
    tOut += r.summary_bytes || 0;
    tDur += r.duration_ms || 0;
  }
  document.getElementById("stat-ratio").textContent = ((sumR / n) * 100).toFixed(1) + "%";
  document.getElementById("stat-saved").textContent = "~" + fmtTokensSaved(tIn, tOut);
  document.getElementById("stat-bytes").textContent = fmt(tIn) + " / " + fmt(tOut);
  document.getElementById("stat-duration").textContent = fmtDuration(Math.round(tDur / n));
}

function renderTable(runs) {
  const tbody = document.getElementById("runs-body");
  const page = runs.slice(0, visibleCount);
  const remaining = runs.length - page.length;

  // Build HTML in one shot for performance
  if (!page.length) {
    tbody.innerHTML = '<tr><td colspan="7" class="empty-state">No runs found</td></tr>';
  } else {
    const rows = [];
    for (const r of page) {
      const rc = ratioClass(r.compression_ratio);
      const pct = ((r.compression_ratio || 0) * 100).toFixed(0);
      const sc = r.exit_code === 0 ? "status-ok" : "status-err";
      rows.push(
        `<tr data-id="${esc(r.id)}">` +
        `<td class="cell-time">${esc(fmtTime(r.timestamp))}</td>` +
        `<td class="cell-question">${esc(r.question)}</td>` +
        `<td class="cell-ratio"><span class="ratio-pill ${rc}">${pct}%</span></td>` +
        `<td class="cell-io">${esc(ioStr(r))}</td>` +
        `<td class="cell-dur">${esc(fmtDuration(r.duration_ms))}</td>` +
        `<td class="cell-model">${esc(r.model)}</td>` +
        `<td class="cell-status"><span class="status-dot ${sc}"></span></td>` +
        `</tr>`
      );
    }
    tbody.innerHTML = rows.join("");

    // Attach click handlers via delegation
    tbody.onclick = (e) => {
      const tr = e.target.closest("tr[data-id]");
      if (tr) showDetail(tr.dataset.id);
    };
  }

  // Load more button
  const wrap = document.getElementById("load-more-wrap");
  if (remaining > 0) {
    wrap.style.display = "";
    document.getElementById("load-more-count").textContent =
      `showing ${page.length} of ${runs.length}`;
  } else {
    wrap.style.display = "none";
  }
}

// -- Render: Directory View --
function renderDirView() {
  const filtered = getFiltered();
  const groups = {};
  for (const r of filtered) {
    const dir = r.cwd || "(unknown)";
    if (!groups[dir]) groups[dir] = [];
    groups[dir].push(r);
  }

  // Sort directories by run count descending
  const sorted = Object.entries(groups).sort((a, b) => b[1].length - a[1].length);

  const container = document.getElementById("dirs-list");
  const parts = [];

  const chevronSvg = '<svg class="dir-chevron" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polyline points="9 6 15 12 9 18"/></svg>';

  for (const [dir, runs] of sorted) {
    // Compute per-directory stats
    let sumR = 0, tIn = 0, tOut = 0;
    for (const r of runs) {
      sumR += r.compression_ratio || 0;
      tIn += r.raw_input_bytes || 0;
      tOut += r.summary_bytes || 0;
    }
    const avgR = ((sumR / runs.length) * 100).toFixed(0);

    parts.push(`<div class="dir-group" data-dir="${esc(dir)}">`);
    parts.push(
      `<div class="dir-group-header">` +
      chevronSvg +
      `<span class="dir-path" title="${esc(dir)}">${esc(dir)}</span>` +
      `<span class="dir-stats">${avgR}% avg</span>` +
      `<span class="dir-count">${runs.length} runs</span>` +
      `</div>`
    );
    parts.push(`<div class="dir-group-body"><table><tbody>`);

    // Only render first PAGE_SIZE runs per group
    const shown = runs.slice(0, PAGE_SIZE);
    for (const r of shown) {
      const rc = ratioClass(r.compression_ratio);
      const pct = ((r.compression_ratio || 0) * 100).toFixed(0);
      const sc = r.exit_code === 0 ? "status-ok" : "status-err";
      parts.push(
        `<tr data-id="${esc(r.id)}">` +
        `<td class="cell-time" style="width:130px">${esc(fmtTime(r.timestamp))}</td>` +
        `<td class="cell-question">${esc(r.question)}</td>` +
        `<td class="cell-ratio" style="width:70px"><span class="ratio-pill ${rc}">${pct}%</span></td>` +
        `<td class="cell-io" style="width:165px">${esc(ioStr(r))}</td>` +
        `<td class="cell-dur" style="width:80px">${esc(fmtDuration(r.duration_ms))}</td>` +
        `<td class="cell-status" style="width:40px"><span class="status-dot ${sc}"></span></td>` +
        `</tr>`
      );
    }
    if (runs.length > PAGE_SIZE) {
      parts.push(
        `<tr><td colspan="6" class="empty-state" style="padding:0.5rem 1rem;font-size:0.75rem">` +
        `... and ${runs.length - PAGE_SIZE} more</td></tr>`
      );
    }

    parts.push(`</tbody></table></div></div>`);
  }

  container.innerHTML = parts.join("");

  // Toggle handlers
  container.onclick = (e) => {
    const header = e.target.closest(".dir-group-header");
    if (header) {
      header.parentElement.classList.toggle("open");
      return;
    }
    const tr = e.target.closest("tr[data-id]");
    if (tr) showDetail(tr.dataset.id);
  };
}

// -- Detail --
async function showDetail(id) {
  try {
    const res = await fetch(`/api/runs/${encodeURIComponent(id)}`);
    if (!res.ok) return;
    const run = await res.json();

    document.getElementById("detail-question").textContent = run.question;

    const ratio = ((run.compression_ratio || 0) * 100).toFixed(1);
    const ts = new Date(run.timestamp);
    const config = run.config || {};
    const provider = config.provider || run.provider || "";
    const model = config.model || run.model || "";

    const badges = [
      `<span class="badge">${ts.toLocaleString()}</span>`,
      `<span class="badge">${esc(provider)} / ${esc(model)}</span>`,
      `<span class="badge badge-accent">${ratio}% compression</span>`,
      `<span class="badge">${fmtDuration(run.duration_ms)}</span>`,
    ];
    if (run.exit_code !== 0) badges.push(`<span class="badge" style="color:var(--red)">exit ${run.exit_code}</span>`);
    if (config.thinking != null) {
      badges.push(`<span class="badge">${config.thinking ? "thinking" : "no-think"}</span>`);
    }
    if (config.num_predict) {
      badges.push(`<span class="badge">predict:${config.num_predict}</span>`);
    }
    if (run.dedup_info) {
      const d = run.dedup_info;
      badges.push(`<span class="badge badge-dedup">dedup: -${d.lines_removed} lines (${fmt(d.original_bytes)} \u2192 ${fmt(d.deduped_bytes)})</span>`);
    }
    if (run.cwd) {
      badges.push(`<span class="badge badge-cwd" title="${esc(run.cwd)}">${esc(run.cwd)}</span>`);
    }
    document.getElementById("detail-badges").innerHTML = badges.join("");

    // Columns
    const cols = document.getElementById("detail-columns");
    const arrowSvg = '<svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" opacity="0.3"><line x1="5" y1="12" x2="19" y2="12"/><polyline points="12 5 19 12 12 19"/></svg>';

    if (run.dedup_info && run.dedup_info.deduped_input) {
      const d = run.dedup_info;
      cols.innerHTML =
        col("Raw Input", fmt(d.original_bytes), run.raw_input) +
        arrow(arrowSvg) +
        col("Deduped", fmt(d.deduped_bytes), d.deduped_input) +
        arrow(arrowSvg) +
        col("Summary", fmt(run.summary_bytes), run.summary);
    } else {
      cols.innerHTML =
        col("Raw Input", fmt(run.raw_input_bytes), run.raw_input) +
        arrow(arrowSvg) +
        col("Summary", fmt(run.summary_bytes), run.summary);
    }

    document.getElementById("detail-prompt").textContent = run.prompt_sent || "(empty)";
    document.getElementById("detail-overlay").classList.remove("hidden");
  } catch (e) {
    console.error("Failed to load detail:", e);
  }
}

function col(title, size, text) {
  return `<div class="detail-col"><div class="col-header"><h3>${title}</h3><span class="byte-badge">${size}</span></div><pre>${esc(text || "(empty)")}</pre></div>`;
}

function arrow(svg) {
  return `<div class="detail-col-arrow">${svg}</div>`;
}

function closeDetail() {
  document.getElementById("detail-overlay").classList.add("hidden");
}
