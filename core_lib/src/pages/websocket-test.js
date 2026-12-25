import { api, clock, connect, el, save } from "/assets/common.js";

const byId = (id) => document.getElementById(id);
const MOST_MESSAGES = 200;

// The token lives in this variable and nowhere else, so closing the page forgets it.
let token;
let user;
let connection;
let status;
let pingedAt;
let item;
let file;
let job;

const summaries = {
  Connected: () => "The server says hello",
  Pong: () => `The server answered after ${Math.round(performance.now() - pingedAt)} ms`,
  ItemCreated: (it) => `Item ${it.id} was created: ${it.name}`,
  ItemUpdated: (it) => `Item ${it.id} was changed: ${it.name}`,
  ItemDeleted: (it) => `Item ${it.id} was deleted`,
  MetricsUpdate: (it) => `${it.total_requests.toLocaleString()} requests answered so far`,
  FileUploaded: (it) => `${it.original_filename} was uploaded, ${it.size} bytes`,
  FileAttached: (it) => `${it.original_filename} was attached to item ${it.item_id}`,
  FileDeleted: (it) => `${it.original_filename} was deleted`,
  JobStarted: () => "The export started",
  JobCompleted: (it) => `The export is done, ${it.items} items in ${it.bytes} bytes`,
  JobFailed: (it) => `The export failed: ${it.error_message}`,
  JobCancelled: () => "The export was cancelled",
};

function onMessage(message) {
  const { type, data } = message;
  if (type === "JobCompleted") job = data;
  const log = byId("messages");
  log.prepend(
    el("li", {},
      el("time", {}, clock(Date.now())),
      el("details", {},
        el("summary", {}, summaries[type]?.(data) ?? type),
        el("pre", {}, JSON.stringify(message, null, 2)))),
  );
  while (log.children.length > MOST_MESSAGES) log.lastChild.remove();
  update();
}

const statuses = {
  connecting: "Connecting",
  connected: `Connected to ${location.host}/ws`,
  waiting: "The connection dropped, trying again",
  disconnected: "Disconnected",
};

function reconnect() {
  connection?.close();
  connection = connect({
    token,
    onMessage,
    onStatus(now) {
      status = now;
      update();
      if (now === "waiting") checkSession();
    },
  });
}

/** The role can change while the page is open, and a restarted server may not know the token any more. */
async function checkSession() {
  if (!token) return;
  const before = user;
  try {
    user = await answer(api("GET", "/auth/me", { token }));
    if (user.role !== before.role) reconnect();
  } catch (error) {
    if (error.status !== 401) return;
    forget();
    byId("problem").textContent = error.message;
  }
  update();
}

function forget() {
  token = user = item = file = job = undefined;
  reconnect();
}

function update() {
  byId("status").textContent = statuses[status];
  byId("toggle").textContent = status === "disconnected" ? "Connect" : "Disconnect";
  byId("ping").disabled = status !== "connected";

  byId("account").hidden = Boolean(user);
  byId("signed-in").hidden = !user;
  if (user) byId("who").textContent = `Signed in as ${user.username}${user.role === "admin" ? ", an admin" : ""}.`;

  const admin = user?.role === "admin";
  byId("create-item").disabled = !user;
  byId("upload-file").disabled = !user;
  byId("delete-file").disabled = !user || !file;
  byId("rename-item").disabled = !admin || !item;
  byId("delete-item").disabled = !admin || !item;
  byId("start-export").disabled = !admin;
  byId("save-export").disabled = !admin || !job;
  byId("hint").textContent = !user
    ? "These need an account, which you can make above."
    : admin
      ? ""
      : `Renaming and deleting items and exporting need an admin. On the server: server make-admin ${user.username}`;
}

async function attempt(action) {
  byId("problem").textContent = "";
  try {
    await action();
  } catch (error) {
    byId("problem").textContent = error.message;
  }
  update();
}

const answer = async (response) => (await response).json();
const on = (id, action) => byId(id).addEventListener("click", () => attempt(action));

async function signIn() {
  const json = { username_or_email: byId("name").value, password: byId("password").value };
  const login = await answer(api("POST", "/auth/login", { json }));
  ({ access_token: token, user } = login);
  byId("password").value = "";
  reconnect();
}

byId("account").addEventListener("submit", (event) => {
  event.preventDefault();
  attempt(signIn);
});

on("register", async () => {
  const username = byId("name").value;
  const password = byId("password").value;
  const json = { username, email: `${username}@example.com`, password, password_confirmation: password };
  await api("POST", "/auth/register", { json });
  await signIn();
});

on("sign-out", async () => {
  await api("POST", "/auth/logout", { token });
  forget();
});

on("toggle", async () => {
  if (status === "disconnected") reconnect();
  else connection.close();
});

on("ping", async () => {
  pingedAt = performance.now();
  connection.send({ type: "Ping" });
});

on("create-item", async () => {
  const json = { name: `Lamp ${Math.ceil(Math.random() * 1000)}`, tags: ["test-page"] };
  item = (await answer(api("POST", "/api/items", { token, json }))).data;
});

on("rename-item", async () => {
  const json = { name: `${item.name.replace(/ \(renamed.*/, "")} (renamed at ${clock(Date.now())})` };
  item = (await answer(api("PATCH", `/api/items/${item.id}`, { token, json }))).data;
});

on("delete-item", async () => {
  await api("DELETE", `/api/items/${item.id}`, { token });
  item = undefined;
});

on("upload-file", async () => {
  const body = new FormData();
  body.append("file", new File(["Sent from the WebSocket test page.\n"], "hello.txt", { type: "text/plain" }));
  file = await answer(api("POST", "/api/files/upload", { token, body }));
});

on("delete-file", async () => {
  await api("DELETE", `/api/files/${file.id}`, { token });
  file = undefined;
});

on("start-export", async () => {
  job = undefined;
  await api("POST", "/api/jobs", { token, json: { job_type: "BulkExport", payload: { format: "csv" } } });
});

on("save-export", async () => {
  const response = await api("GET", `/api/jobs/${job.id}/download`, { token });
  save(await response.blob(), `items-${job.id}.csv`);
});

on("clear", async () => byId("messages").replaceChildren());

window.addEventListener("focus", checkSession);
reconnect();
