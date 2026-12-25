// Text from the server only ever goes in as text, never as HTML.
export function el(tag, properties = {}, ...children) {
  const element = Object.assign(document.createElement(tag), properties);
  element.append(...children);
  return element;
}

export const clock = (date) => new Date(date).toLocaleTimeString();

/** Stays connected to /ws. `token` is sent as a protocol, because a page can't set headers on a WebSocket. */
export function connect({ token, onMessage, onStatus }) {
  let socket;
  let wait = 1000;
  let timer;

  const open = () => {
    onStatus("connecting");
    const url = `${location.protocol === "https:" ? "wss" : "ws"}://${location.host}/ws`;
    socket = new WebSocket(url, token ? ["bearer", token] : []);
    socket.onopen = () => {
      wait = 1000;
      onStatus("connected");
    };
    socket.onmessage = (event) => onMessage(JSON.parse(event.data));
    socket.onclose = () => {
      onStatus("waiting");
      timer = setTimeout(open, wait);
      wait = Math.min(wait * 2, 30000);
    };
  };
  open();

  return {
    send: (message) => socket.send(JSON.stringify(message)),
    close() {
      clearTimeout(timer);
      socket.onclose = null;
      socket.close();
      onStatus("disconnected");
    },
  };
}

export async function api(method, path, { token, json, body } = {}) {
  const headers = {};
  if (token) headers.Authorization = `Bearer ${token}`;
  if (json) headers["Content-Type"] = "application/json";
  const response = await fetch(path, { method, headers, body: json ? JSON.stringify(json) : body });
  if (response.ok) return response;
  const { error } = await response.json().catch(() => ({}));
  throw Object.assign(new Error(error ?? `The server answered ${response.status}`), { status: response.status });
}

export function save(blob, name) {
  const link = el("a", { href: URL.createObjectURL(blob), download: name });
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 1000);
}
