import { api, clock, connect, el, save } from "/assets/common.js";

const byId = (id) => document.getElementById(id);
let latest;

const milliseconds = (ms) => `${ms < 10 ? ms.toFixed(1) : Math.round(ms)} ms`;

function duration(seconds) {
  if (seconds < 60) return `${seconds} s`;
  if (seconds < 3600) return `${Math.floor(seconds / 60)} min`;
  return `${Math.floor(seconds / 3600)} h ${Math.floor((seconds % 3600) / 60)} min`;
}

function show(metrics) {
  latest = metrics;
  byId("total").textContent = metrics.total_requests.toLocaleString();
  byId("failed").textContent = `${metrics.failed_requests.toLocaleString()} (${metrics.error_rate.toFixed(1)}%)`;
  byId("median").textContent = milliseconds(metrics.response_time_p50_ms);
  byId("p95").textContent = milliseconds(metrics.response_time_p95_ms);
  byId("uptime").textContent = duration(metrics.uptime_seconds);
  drawMinute(metrics.last_minute);

  byId("routes").replaceChildren(
    ...metrics.requests_by_endpoint.slice(0, 20).map((route) =>
      el("tr", {},
        el("td", {}, route.endpoint),
        el("td", { className: "number" }, route.count.toLocaleString()),
        el("td", { className: route.failed ? "number bad" : "number" }, route.failed.toLocaleString()),
        el("td", { className: "number" }, milliseconds(route.average_ms)))),
  );
  byId("recent").replaceChildren(
    ...metrics.recent_requests.map((request) =>
      el("tr", {},
        el("td", {}, clock(request.timestamp)),
        el("td", {}, `${request.method} ${request.endpoint}`),
        el("td", { className: request.status >= 400 ? "number bad" : "number" }, String(request.status)),
        el("td", { className: "number" }, milliseconds(request.duration_ms)))),
  );
}

function svg(tag, attributes) {
  const element = document.createElementNS("http://www.w3.org/2000/svg", tag);
  for (const [name, value] of Object.entries(attributes)) element.setAttribute(name, value);
  return element;
}

function drawMinute(seconds) {
  const most = Math.max(...seconds);
  const total = seconds.reduce((sum, count) => sum + count, 0);
  const summary = `${total.toLocaleString()} requests, ${most.toLocaleString()} in the busiest second`;
  byId("point").textContent = summary;

  const chart = svg("svg", { viewBox: "0 0 600 160", preserveAspectRatio: "none", role: "img", "aria-label": summary });
  chart.append(svg("line", { x1: 0, x2: 600, y1: 159.5, y2: 159.5 }));
  seconds.forEach((count, i) => {
    const height = most ? (count / most) * 150 : 0;
    const slot = svg("rect", { class: "slot", x: i * 10, y: 0, width: 10, height: 159 });
    const ago = 59 - i;
    const when = ago === 0 ? "in this second" : `${ago} seconds ago`;
    slot.addEventListener("pointerenter", () => { byId("point").textContent = `${count.toLocaleString()} ${when}`; });
    if (count) chart.append(svg("rect", { class: "bar", x: i * 10 + 1, y: 159 - height, width: 8, height }));
    chart.append(slot);
  });
  chart.addEventListener("pointerleave", () => { byId("point").textContent = summary; });
  byId("minute").replaceChildren(chart);
}

async function refresh() {
  const response = await api("GET", "/api/metrics");
  show((await response.json()).data);
}

async function countItems() {
  const response = await api("GET", "/api/stats");
  byId("items").textContent = (await response.json()).data.total_items.toLocaleString();
}

const reads = ["/api/items", "/api/items/search?q=lamp", "/api/stats", "/health", "/api/items?page=2"];
byId("send").addEventListener("click", async (event) => {
  event.target.disabled = true;
  try {
    for (let i = 0; i < 25; i++) await api("GET", reads[i % reads.length]);
    await refresh();
  } catch (error) {
    byId("status").textContent = error.message;
  }
  event.target.disabled = false;
});

byId("save").addEventListener("click", () => {
  save(new Blob([JSON.stringify(latest, null, 2)], { type: "application/json" }), "metrics.json");
});

const statuses = {
  connecting: "Connecting.",
  connected: "New numbers arrive every 5 seconds.",
  waiting: "The connection dropped, trying again.",
};
connect({
  onStatus: (status) => { byId("status").textContent = statuses[status]; },
  onMessage({ type, data }) {
    if (type === "MetricsUpdate") show(data);
    if (type === "ItemCreated" || type === "ItemDeleted") countItems();
  },
});
refresh();
countItems();
