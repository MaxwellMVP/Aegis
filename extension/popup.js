import { siteOrigin } from "./site.js";

const find = id => document.getElementById(id);
const site = find("site");
const status = find("status");
const form = find("new-entry");
const add = find("add");
const fill = find("fill");
const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
const origin = siteOrigin(tab?.url);

if (!origin) {
  site.textContent = "Відкрий сайт через HTTPS, щоб додати або заповнити пароль.";
} else {
  site.textContent = origin;
  find("actions").hidden = false;
  find("title").value = new URL(origin).hostname;

  chrome.runtime.onMessage.addListener(message => {
    if (message?.action === "result" && message.tabId === tab.id) {
      status.textContent = message.text;
      fill.disabled = false;
    }
  });
  try {
    const snapshot = await chrome.runtime.sendMessage({ action: "status", tabId: tab.id });
    status.textContent = snapshot?.text ?? "";
  } catch {
    status.textContent = "Перезавантаж розширення Aegis і спробуй ще раз.";
  }

  async function request(action, fields = {}) {
    fill.disabled = true;
    try {
      const reply = await chrome.runtime.sendMessage({ action, tabId: tab.id, origin, ...fields });
      status.textContent = reply?.text ?? "Запит не вдалося надіслати.";
    } catch {
      status.textContent = "Запит не вдалося надіслати.";
    } finally {
      fill.disabled = false;
    }
  }

  fill.addEventListener("click", () => request("fill"));
  add.addEventListener("click", () => {
    form.hidden = !form.hidden;
    add.setAttribute("aria-expanded", String(!form.hidden));
    if (!form.hidden) find("username").focus();
  });
  form.addEventListener("submit", event => {
    event.preventDefault();
    const fields = {
      title: find("title").value,
      username: find("username").value,
      password: find("password").value,
    };
    find("password").value = "";
    form.hidden = true;
    add.setAttribute("aria-expanded", "false");
    request("add", fields);
    fields.password = "";
  });
}
