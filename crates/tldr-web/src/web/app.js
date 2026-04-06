let allRuns = [];
let currentView = "all"; // "all" or a cwd path

document.addEventListener("DOMContentLoaded", () => {
  loadStats();
  loadRuns();

  document.getElementById("detail-close").addEventListener("click", closeDetail);
  document.getElementById("detail-overlay").addEventListener("click", (e) => {
    if (e.target === e.currentTarget) closeDetail();
  });
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape") closeDetail();
  });

  document.getElementById("search").addEventListener("input", (e) => {
    applyFilters();
  });

  document.getElementById("dir-filter").addEventListener("change", (e) => {
    currentView = e.target.value;
    applyFilters();
    updateStatsForView();
  });
});

function fmt(bytes) {
  if (bytes < 1024) return bytes + " B";
  if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(1) + " KB";
  return (bytes / (1024 * 1024)).toFixed(1) + " MB";
}

function fmtCompact(bytes) {
  if (bytes < 1024) return bytes + "B";
  if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(1) + "K";
  return (bytes / (1024 * 1024)).toFixed(1) + "M";
}

function fmtDuration(ms) {
  if (ms < 1000) return ms + "ms";
  return (ms / 1000).toFixed(1) + "s";
}

function fmtTokensSaved(inputBytes, outputBytes) {
  const saved = inputBytes - outputBytes;
  if (saved < 0) return "0";
  const tokens = Math.round(saved / 4);
  if (tokens < 1000) return tokens.toLocaleString();
  if (tokens < 1000000) return (tokens / 1000).toFixed(1) + "k";
  return (tokens / 1000000).toFixed(1) + "M";
}

function shortenPath(cwd) {
  if (!cwd) return "";
  // Show last 2 path components
  const parts = cwd.split("/").filter(Boolean);
  if (parts.length <= 2) return cwd;
  return ".../" + parts.slice(-2).join("/");
}

function getFilteredRuns() {
  let runs = allRuns;
  if (currentView !== "all") {
    runs = runs.filter((r) => r.cwd === currentView);
  }
  const query = document.getElementById("search").value.trim().toLowerCase();
  if (query) {
    runs = runs.filter(
      (r) =>
        r.question.toLowerCase().includes(query) ||
        (r.model || "").toLowerCase().includes(query) ||
        (r.provider || "").toLowerCase().includes(query) ||
        (r.cwd || "").toLowerCase().includes(query)
    );
  }
  return runs;
}

function applyFilters() {
  renderRuns(getFilteredRuns());
}

function updateStatsForView() {
  const runs = getFilteredRuns();
  computeAndDisplayStats(runs);
}

function computeAndDisplayStats(runs) {
  const total = runs.length;
  document.getElementById("header-count").textContent = total + " runs";

  if (total === 0) {
    document.getElementById("stat-ratio").textContent = "--";
    document.getElementById("stat-saved").textContent = "--";
    document.getElementById("stat-bytes").textContent = "--";
    document.getElementById("stat-duration").textContent = "--";
    return;
  }

  let sumRatio = 0, totalInput = 0, totalOutput = 0, totalDur = 0;
  for (const r of runs) {
    sumRatio += r.compression_ratio || 0;
    totalInput += r.raw_input_bytes || 0;
    totalOutput += r.summary_bytes || 0;
    totalDur += r.duration_ms || 0;
  }

  document.getElementById("stat-ratio").textContent =
    ((sumRatio / total) * 100).toFixed(1) + "%";
  document.getElementById("stat-saved").textContent =
    "~" + fmtTokensSaved(totalInput, totalOutput);
  document.getElementById("stat-bytes").textContent =
    fmt(totalInput) + " / " + fmt(totalOutput);
  document.getElementById("stat-duration").textContent =
    fmtDuration(Math.round(totalDur / total));
}

async function loadStats() {
  try {
    const res = await fetch("/api/stats");
    const s = await res.json();

    document.getElementById("header-count").textContent = s.total_runs + " runs";
    document.getElementById("stat-ratio").textContent =
      (s.avg_compression_ratio * 100).toFixed(1) + "%";
    document.getElementById("stat-saved").textContent =
      "~" + fmtTokensSaved(s.total_input_bytes, s.total_output_bytes);
    document.getElementById("stat-bytes").textContent =
      fmt(s.total_input_bytes) + " / " + fmt(s.total_output_bytes);
    document.getElementById("stat-duration").textContent =
      fmtDuration(Math.round(s.avg_duration_ms));
  } catch (e) {
    console.error("Failed to load stats:", e);
  }
}

async function loadRuns() {
  try {
    const res = await fetch("/api/runs");
    allRuns = await res.json();
    renderRuns(allRuns);
    buildDirFilter(allRuns);
  } catch (e) {
    console.error("Failed to load runs:", e);
  }
}

function buildDirFilter(runs) {
  const dirs = {};
  for (const r of runs) {
    const cwd = r.cwd || "(unknown)";
    dirs[cwd] = (dirs[cwd] || 0) + 1;
  }

  const select = document.getElementById("dir-filter");
  select.innerHTML = "";

  const allOpt = document.createElement("option");
  allOpt.value = "all";
  allOpt.textContent = `All directories (${runs.length})`;
  select.appendChild(allOpt);

  const sorted = Object.entries(dirs).sort((a, b) => b[1] - a[1]);
  for (const [dir, count] of sorted) {
    const opt = document.createElement("option");
    opt.value = dir;
    opt.textContent = `${shortenPath(dir)} (${count})`;
    opt.title = dir;
    select.appendChild(opt);
  }
}

function filterRuns(query) {
  applyFilters();
}

function renderRuns(runs) {
  const tbody = document.getElementById("runs-body");
  tbody.innerHTML = "";

  if (!runs.length) {
    tbody.innerHTML =
      '<tr><td colspan="8" class="empty-state">No runs found</td></tr>';
    return;
  }

  for (const run of runs) {
    const tr = document.createElement("tr");
    tr.addEventListener("click", () => showDetail(run.id));

    const ts = new Date(run.timestamp);
    const timeStr = ts.toLocaleTimeString(undefined, {
      hour: "2-digit",
      minute: "2-digit",
    });
    const dateStr = ts.toLocaleDateString(undefined, {
      month: "short",
      day: "numeric",
    });

    const ratio = (run.compression_ratio || 0) * 100;
    let ratioClass = "ratio-red";
    if (ratio >= 80) ratioClass = "ratio-green";
    else if (ratio >= 50) ratioClass = "ratio-yellow";

    // I/O column: show 3 numbers if deduped
    let ioStr;
    const dedup = run.dedup_info;
    if (dedup && dedup.original_bytes) {
      ioStr =
        fmtCompact(dedup.original_bytes) +
        " \u2192 " +
        fmtCompact(dedup.deduped_bytes) +
        " \u2192 " +
        fmtCompact(run.summary_bytes);
    } else {
      ioStr =
        fmtCompact(run.raw_input_bytes) +
        " \u2192 " +
        fmtCompact(run.summary_bytes);
    }

    const statusClass = run.exit_code === 0 ? "status-ok" : "status-err";

    // Model: use config.model if available (new format), fallback to run.model (old format)
    const model = (run.config && run.config.model) || run.model || "";
    const cwd = run.cwd || "";

    tr.innerHTML = `
      <td class="cell-time">${esc(dateStr)} ${esc(timeStr)}</td>
      <td class="cell-question">${esc(run.question)}</td>
      <td class="cell-ratio"><span class="ratio-pill ${ratioClass}">${ratio.toFixed(0)}%</span></td>
      <td class="cell-io">${esc(ioStr)}</td>
      <td class="cell-dur">${esc(fmtDuration(run.duration_ms))}</td>
      <td class="cell-model">${esc(model)}</td>
      <td class="cell-dir" title="${esc(cwd)}">${esc(shortenPath(cwd))}</td>
      <td class="cell-status"><span class="status-dot ${statusClass}"></span></td>
    `;
    tbody.appendChild(tr);
  }
}

async function showDetail(id) {
  try {
    const res = await fetch(`/api/runs/${encodeURIComponent(id)}`);
    if (!res.ok) return;
    const run = await res.json();

    document.getElementById("detail-question").textContent = run.question;

    const ratio = ((run.compression_ratio || 0) * 100).toFixed(1);
    const ts = new Date(run.timestamp);

    // Config: prefer new format, fallback to old
    const config = run.config || {};
    const provider = config.provider || run.provider || "";
    const model = config.model || run.model || "";

    const badges = [
      `<span class="badge">${ts.toLocaleString()}</span>`,
      `<span class="badge">${esc(provider)} / ${esc(model)}</span>`,
      `<span class="badge badge-accent">${ratio}% compression</span>`,
      `<span class="badge">${fmtDuration(run.duration_ms)}</span>`,
      `<span class="badge">exit ${run.exit_code}</span>`,
    ];

    if (config.thinking !== undefined) {
      badges.push(`<span class="badge">${config.thinking ? "thinking" : "no-thinking"}</span>`);
    }
    if (config.num_predict) {
      badges.push(`<span class="badge">predict: ${config.num_predict}</span>`);
    }
    if (run.dedup_info) {
      const d = run.dedup_info;
      badges.push(`<span class="badge badge-dedup">dedup: ${d.lines_removed} lines removed</span>`);
    }
    if (run.cwd) {
      badges.push(`<span class="badge badge-cwd" title="${esc(run.cwd)}">${esc(run.cwd)}</span>`);
    }
    document.getElementById("detail-badges").innerHTML = badges.join("");

    // Input columns: if deduped, show 3 panels
    const colsContainer = document.getElementById("detail-columns");
    colsContainer.innerHTML = "";

    if (run.dedup_info && run.dedup_info.deduped_input) {
      const d = run.dedup_info;
      colsContainer.innerHTML = `
        <div class="detail-col">
          <div class="col-header">
            <h3>Raw Input</h3>
            <span class="byte-badge">${fmt(d.original_bytes)}</span>
          </div>
          <pre>${esc(run.raw_input || "(empty)")}</pre>
        </div>
        <div class="detail-col detail-col-arrow">
          <svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" opacity="0.3"><line x1="5" y1="12" x2="19" y2="12"/><polyline points="12 5 19 12 12 19"/></svg>
        </div>
        <div class="detail-col">
          <div class="col-header">
            <h3>Deduped</h3>
            <span class="byte-badge">${fmt(d.deduped_bytes)}</span>
          </div>
          <pre>${esc(d.deduped_input)}</pre>
        </div>
        <div class="detail-col detail-col-arrow">
          <svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" opacity="0.3"><line x1="5" y1="12" x2="19" y2="12"/><polyline points="12 5 19 12 12 19"/></svg>
        </div>
        <div class="detail-col">
          <div class="col-header">
            <h3>Summary</h3>
            <span class="byte-badge">${fmt(run.summary_bytes)}</span>
          </div>
          <pre>${esc(run.summary || "(empty)")}</pre>
        </div>
      `;
    } else {
      colsContainer.innerHTML = `
        <div class="detail-col">
          <div class="col-header">
            <h3>Raw Input</h3>
            <span class="byte-badge">${fmt(run.raw_input_bytes)}</span>
          </div>
          <pre>${esc(run.raw_input || "(empty)")}</pre>
        </div>
        <div class="detail-col detail-col-arrow">
          <svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" opacity="0.3"><line x1="5" y1="12" x2="19" y2="12"/><polyline points="12 5 19 12 12 19"/></svg>
        </div>
        <div class="detail-col">
          <div class="col-header">
            <h3>Summary</h3>
            <span class="byte-badge">${fmt(run.summary_bytes)}</span>
          </div>
          <pre>${esc(run.summary || "(empty)")}</pre>
        </div>
      `;
    }

    document.getElementById("detail-prompt").textContent = run.prompt_sent || "(empty)";
    document.getElementById("detail-overlay").classList.remove("hidden");
  } catch (e) {
    console.error("Failed to load run detail:", e);
  }
}

function closeDetail() {
  document.getElementById("detail-overlay").classList.add("hidden");
}

function esc(str) {
  if (str === null || str === undefined) return "";
  const d = document.createElement("div");
  d.textContent = String(str);
  return d.innerHTML;
}
