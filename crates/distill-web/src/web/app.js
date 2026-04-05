let allRuns = [];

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
    filterRuns(e.target.value);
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
  // rough estimate: 1 token ~ 4 bytes
  const tokens = Math.round(saved / 4);
  if (tokens < 1000) return tokens.toLocaleString();
  if (tokens < 1000000) return (tokens / 1000).toFixed(1) + "k";
  return (tokens / 1000000).toFixed(1) + "M";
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
  } catch (e) {
    console.error("Failed to load runs:", e);
  }
}

function filterRuns(query) {
  if (!query.trim()) {
    renderRuns(allRuns);
    return;
  }
  const q = query.toLowerCase();
  const filtered = allRuns.filter(
    (r) =>
      r.question.toLowerCase().includes(q) ||
      r.model.toLowerCase().includes(q) ||
      r.provider.toLowerCase().includes(q)
  );
  renderRuns(filtered);
}

function renderRuns(runs) {
  const tbody = document.getElementById("runs-body");
  tbody.innerHTML = "";

  if (!runs.length) {
    tbody.innerHTML =
      '<tr><td colspan="7" class="empty-state">No runs found</td></tr>';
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

    const ratio = run.compression_ratio * 100;
    let ratioClass = "ratio-red";
    if (ratio >= 80) ratioClass = "ratio-green";
    else if (ratio >= 50) ratioClass = "ratio-yellow";

    const ioStr =
      fmtCompact(run.raw_input_bytes) +
      " \u2192 " +
      fmtCompact(run.summary_bytes);
    const statusClass = run.exit_code === 0 ? "status-ok" : "status-err";

    tr.innerHTML = `
      <td class="cell-time">${esc(dateStr)} ${esc(timeStr)}</td>
      <td class="cell-question">${esc(run.question)}</td>
      <td class="cell-ratio"><span class="ratio-pill ${ratioClass}">${ratio.toFixed(0)}%</span></td>
      <td class="cell-io">${esc(ioStr)}</td>
      <td class="cell-dur">${esc(fmtDuration(run.duration_ms))}</td>
      <td class="cell-model">${esc(run.model)}</td>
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

    const ratio = (run.compression_ratio * 100).toFixed(1);
    const ts = new Date(run.timestamp);

    const badges = [
      `<span class="badge">${ts.toLocaleString()}</span>`,
      `<span class="badge">${esc(run.provider)} / ${esc(run.model)}</span>`,
      `<span class="badge badge-accent">${ratio}% compression</span>`,
      `<span class="badge">${fmtDuration(run.duration_ms)}</span>`,
      `<span class="badge">exit ${run.exit_code}</span>`,
    ];
    if (run.cwd) badges.push(`<span class="badge badge-cwd" title="Working directory">${esc(run.cwd)}</span>`);
    if (run.hostname) badges.push(`<span class="badge">${esc(run.hostname)}</span>`);
    if (run.username) badges.push(`<span class="badge">${esc(run.username)}</span>`);
    if (run.stdin_lines) badges.push(`<span class="badge">${run.stdin_lines} lines</span>`);
    if (run.truncated) badges.push(`<span class="badge badge-warn">truncated (${fmt(run.original_bytes)} original)</span>`);
    document.getElementById("detail-badges").innerHTML = badges.join("");

    document.getElementById("detail-in-bytes").textContent = fmt(run.raw_input_bytes);
    document.getElementById("detail-out-bytes").textContent = fmt(run.summary_bytes);
    document.getElementById("detail-input").textContent = run.raw_input || "(empty)";
    document.getElementById("detail-summary").textContent = run.summary || "(empty)";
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
  const d = document.createElement("div");
  d.textContent = str;
  return d.innerHTML;
}
