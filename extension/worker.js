import "./fill.js";
import { siteOrigin } from "./site.js";

const fillPage = globalThis.aegisFillPage;
const host = "app.aegis.vault";
const recent = new Map();
let busy = false;
let inlineIcon;

chrome.runtime.onMessage.addListener((message, sender, respond) => {
  if (sender.id !== chrome.runtime.id) return false;
  if (message?.action === "inline_icon" && sender.frameId === 0) {
    inlineIcon ??= loadInlineIcon();
    inlineIcon.then(respond, () => {
      inlineIcon = undefined;
      respond(null);
    });
    return true;
  }
  if (message?.action === "save_registration" || message?.action === "fill_login") {
    const origin = siteOrigin(sender.url);
    if (!origin || sender.origin !== origin || sender.frameId !== 0 ||
        sender.documentLifecycle !== "active" || !sender.tab?.active) return false;
    const login = message.action === "fill_login";
    if (!login && (typeof message.username !== "string" || !message.username.trim() ||
        message.username.length > 512 || typeof message.password !== "string" ||
        !/^[a-zA-Z0-9!@#%_+-]{12,64}$/.test(message.password))) {
      return false;
    }
    if (busy) {
      respond({ status: "error", message: "Спочатку заверши попередній запит у вікні Aegis." });
      return false;
    }
    busy = true;
    const request = login ? { action: "fill", origin, username_only: message.usernameOnly === true } : {
      action: "add",
      entry: createEntry(new URL(origin).hostname, message.username, message.password, origin),
    };
    handleInline(request, sender.tab.id, respond);
    return true;
  }
  if (sender.url !== chrome.runtime.getURL("popup.html")) return false;
  if (message?.action === "status") {
    respond({ text: recent.get(message.tabId) });
    if (!busy) chrome.action.setBadgeText({ tabId: message.tabId, text: "" }).catch(() => {});
    return false;
  }
  if (!["fill", "add"].includes(message?.action) || !Number.isInteger(message.tabId)) {
    return false;
  }
  if (busy) {
    respond({ text: "Спочатку заверши попередній запит у вікні Aegis." });
    return false;
  }
  busy = true;
  respond({ text: "Підтвердь дію у вікні Aegis." });
  processRequest(message).finally(() => { busy = false; });
  return false;
});

function createEntry(title, username, password, origin) {
  return { title, username, password, origin, notes: "", favorite: false };
}

async function handleInline(request, tabId, respond) {
  try {
    status(tabId, "Підтвердь дію у вікні Aegis.", "…");
    const reply = await nativeRequest(request);
    if (request.action === "fill" && request.username_only && reply?.status === "username" &&
        typeof reply.username === "string") {
      status(tabId, "Логін вибрано у вікні Aegis.", "✓");
      respond({ status: "username", username: reply.username });
      reply.username = "";
    } else if (request.action === "fill" && !request.username_only && reply?.status === "fill" &&
        typeof reply.username === "string" && typeof reply.password === "string") {
      status(tabId, "Обліковий запис вибрано у вікні Aegis.", "✓");
      respond(reply);
      reply.username = "";
      reply.password = "";
    } else if (request.action === "add" && reply?.status === "saved") {
      status(tabId, "Новий пароль збережено в Aegis.", "✓");
      respond({ status: "saved" });
    } else if (request.action === "fill" && reply?.status === "no_match") {
      status(tabId, "У Aegis немає відповідного запису для цього сайту.");
      respond({ status: "no_match" });
    } else if (reply?.status === "cancelled") {
      status(tabId, "Дію скасовано.");
      respond({ status: "cancelled" });
    } else {
      const message = reply?.status === "error" ? reply.message : "Aegis повернув непідтримувану відповідь.";
      status(tabId, message, "!");
      respond({ status: "error", message });
    }
  } catch (error) {
    status(tabId, error.message, "!");
    respond({ status: "error", message: error.message });
  } finally {
    if (request.entry) request.entry.password = "";
    busy = false;
  }
}

async function loadInlineIcon() {
  const response = await fetch(chrome.runtime.getURL("icons/32.png"));
  if (!response.ok) throw new Error("Aegis icon unavailable");
  const bitmap = await createImageBitmap(await response.blob());
  try {
    const canvas = new OffscreenCanvas(32, 32);
    const context = canvas.getContext("2d");
    context.drawImage(bitmap, 0, 0, 32, 32);
    return Array.from(context.getImageData(0, 0, 32, 32).data);
  } finally {
    bitmap.close();
  }
}

function nativeRequest(request) {
  return new Promise((resolve, reject) => {
    const port = chrome.runtime.connectNative(host);
    port.onMessage.addListener(reply => {
      resolve(reply);
      port.disconnect();
    });
    port.onDisconnect.addListener(() => {
      const error = chrome.runtime.lastError;
      const absent = /not found|not registered|forbidden/i.test(error?.message ?? "");
      reject(new Error(absent
        ? "Немає зв’язку з Aegis. Запусти Connect-Browser.cmd із папки проєкту."
        : "Зв’язок з Aegis перервався. Спробуй ще раз."));
    });
    port.postMessage(request);
  });
}

function status(tabId, text, badge = "") {
  recent.delete(tabId);
  recent.set(tabId, text);
  if (recent.size > 30) recent.delete(recent.keys().next().value);
  chrome.action.setBadgeText({ tabId, text: badge }).catch(() => {});
  chrome.runtime.sendMessage({ action: "result", tabId, text }).catch(() => {});
}

async function processRequest(message) {
  const { tabId, action } = message;
  try {
    const tab = await chrome.tabs.get(tabId);
    const origin = siteOrigin(tab.url);
    if (!tab.active || !origin || origin !== message.origin) {
      return status(tabId, "Сторінка змінилася. Відкрий Aegis ще раз.", "!");
    }
    status(tabId, "Підтвердь дію у вікні Aegis.", "…");
    const request = action === "fill" ? { action, origin } : {
      action,
      entry: createEntry(message.title, message.username, message.password, origin),
    };
    const reply = await nativeRequest(request);
    if (request.entry) request.entry.password = "";
    message.password = "";
    if (reply?.status === "cancelled") return status(tabId, "Дію скасовано.");
    if (action === "fill" && reply?.status === "no_match") {
      return status(tabId, "У Aegis немає відповідного запису для цього сайту.");
    }
    if (reply?.status === "error") return status(tabId, reply.message, "!");
    if (action === "add" && reply?.status === "saved") {
      return status(tabId, "Запис додано до Aegis.", "✓");
    }
    if (action !== "fill" || reply?.status !== "fill"
        || typeof reply.username !== "string" || typeof reply.password !== "string") {
      return status(tabId, "Aegis повернув непідтримувану відповідь.", "!");
    }
    try {
      const current = await chrome.tabs.get(tabId);
      if (!current.active || siteOrigin(current.url) !== origin) {
        return status(tabId, "Сторінка змінилася. Відкрий Aegis ще раз.", "!");
      }
      const [{ result }] = await chrome.scripting.executeScript({
        target: { tabId, frameIds: [0] },
        func: fillPage,
        args: [origin, reply.username, reply.password],
      });
      const texts = {
        filled: "Форму заповнено.",
        password_only: "Пароль вставлено. Вкажи логін у формі.",
        navigated: "Сторінка змінилася. Відкрий Aegis ще раз.",
        no_form: "Aegis не знайшов однозначної форми входу в основній частині сторінки.",
        other_site: "Форма надсилає дані на інший сайт.",
      };
      status(tabId, texts[result] ?? "Цю форму не вдалося заповнити.",
        ["filled", "password_only"].includes(result) ? "✓" : "!");
    } catch {
      status(tabId, "Ця сторінка змінилася або браузер не дозволив заповнити форму.", "!");
    } finally {
      reply.username = "";
      reply.password = "";
    }
  } catch (error) {
    status(tabId, error.message || "Не вдалося завершити дію.", "!");
  }
}
