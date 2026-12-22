"use strict";

const app = document.getElementById("app");
const element = id => document.getElementById(id);
const pending = new Map();
let requestId = 0;
let stopWorkspace = () => {};

function send(action, data = {}) {
  return new Promise((resolve, reject) => {
    const id = ++requestId;
    const timer = ["import_browser_csv", "install_update"].includes(action) ? null : setTimeout(() => {
      pending.delete(id);
      reject(new Error("Aegis не відповідає. Спробуй ще раз."));
    }, 30000);
    pending.set(id, { resolve, reject, timer });
    window.ipc.postMessage(JSON.stringify({ request_id: id, command: { ...data, action } }));
  });
}

window.aegisReply = ({ request_id: id, value, error }) => {
  const operation = pending.get(id);
  if (!operation) return;
  pending.delete(id);
  clearTimeout(operation.timer);
  if (error) operation.reject(new Error(error));
  else operation.resolve(value);
};

window.aegisLocked = () => {
  stopWorkspace();
  mount("unlock");
  showUnlock(true);
};

function mount(name) {
  app.replaceChildren(element(name + "-template").content.cloneNode(true));
}

function feedback(text = "", error = false, target = element("feedback")) {
  if (!target) return;
  target.textContent = text;
  target.classList.toggle("error", error);
}

function setPasswordVisibility(input, button, visible, label = "пароль") {
  input.type = visible ? "text" : "password";
  const title = (visible ? "Сховати " : "Показати ") + label;
  button.title = title;
  button.setAttribute("aria-label", title);
  button.setAttribute("aria-pressed", String(visible));
  button.querySelector("use").setAttribute("href", visible ? "#i-eye-off" : "#i-eye");
}

function chooseButton(record, selected = false, inVault = false) {
  const button = document.createElement("button");
  button.type = "button";
  if (selected) button.setAttribute("aria-current", "true");
  const label = document.createElement("strong");
  label.textContent = record.favorite && !inVault ? "★ " + record.title : record.title;
  const extra = document.createElement("span");
  extra.textContent = record.username || record.origin;
  if (inVault) {
    button.className = "vault-entry";
    button.dataset.entryId = record.id;
    button.title = record.title + (extra.textContent ? "\n" + extra.textContent : "");
    const seal = document.createElement("span");
    seal.className = "entry-seal";
    seal.textContent = record.title.match(/[\p{L}\p{N}]/u)?.[0].toUpperCase() ?? "•";
    seal.setAttribute("aria-hidden", "true");
    const content = document.createElement("span");
    content.className = "entry-text";
    content.append(label, extra);
    button.append(seal, content);
    if (record.favorite) {
      const star = document.createElement("span");
      star.className = "entry-favorite";
      star.textContent = "★";
      star.setAttribute("aria-label", "В обраному");
      button.append(star);
    }
  } else {
    button.append(label, extra);
  }
  return button;
}

function emptyList(text) {
  const line = document.createElement("p");
  line.className = "empty-description";
  line.textContent = text;
  return line;
}

function showUnlock(exists) {
  const form = element("unlock");
  const master = element("master");
  const repeated = element("repeat");
  const button = element("unlock-button");
  const reveal = element("reveal-master");
  element("lock-subtitle").textContent = exists ? "Сховище заблоковано" : "Створи локальне сховище";
  button.querySelector("span").textContent = exists ? "Розблокувати сховище" : "Створити сховище";
  element("recovery").hidden = !exists;
  element("repeat-row").hidden = exists;
  reveal.addEventListener("click", () => setPasswordVisibility(master, reveal, master.type === "password", "майстер-пароль"));
  if (!exists) {
    repeated.required = true;
    master.minLength = 12;
    repeated.minLength = 12;
  }
  master.focus();
  form.addEventListener("submit", async event => {
    event.preventDefault();
    if (button.disabled) return;
    button.disabled = true;
    try {
      const operation = exists ? send("unlock", { password: master.value })
        : send("create", { password: master.value, confirmation: repeated.value });
      form.reset();
      setPasswordVisibility(master, reveal, false, "майстер-пароль");
      showDesktop(await operation);
    } catch (error) {
      feedback(error.message, true);
      master.focus();
    } finally {
      button.disabled = false;
    }
  });
}

function showBrowser(state) {
  mount("browser");
  const adding = state.mode === "add";
  app.querySelector("h1").textContent = adding ? "Зберегти новий пароль"
    : state.username_only ? "Заповнити логін або email" : "Заповнити форму входу";
  element("site").textContent = state.origin;
  const title = element("entry-title");
  if (adding) {
    element("add-info").hidden = false;
    title.value = state.title;
    element("entry-user").textContent = state.username;
  }
  const unlock = element("unlock");
  const master = element("master");
  const confirm = element("confirm-add");
  const choices = element("choices");
  master.focus();
  let busy = false;
  async function attempt(button, operation) {
    if (busy) return;
    busy = true;
    button.disabled = true;
    feedback("");
    try { await operation(); }
    catch (error) { feedback(error.message, true); }
    finally {
      busy = false;
      button.disabled = false;
    }
  }
  unlock.addEventListener("submit", event => {
    event.preventDefault();
    attempt(unlock.querySelector("button"), async () => {
      const operation = send("unlock", { password: master.value });
      master.value = "";
      const entries = await operation;
      unlock.hidden = true;
      if (adding) {
        confirm.hidden = false;
        confirm.focus();
        return;
      }
      choices.hidden = false;
      if (!entries.length) choices.replaceChildren(emptyList("Для цієї адреси немає збережених записів."));
      for (const entry of entries) {
        const button = chooseButton(entry);
        button.addEventListener("click", () => attempt(button, () => send("confirm_fill", { id: entry.id })));
        choices.append(button);
      }
      choices.querySelector("button")?.focus();
    });
  });
  confirm.addEventListener("click", () => {
    if (!title.value.trim()) {
      feedback("Вкажи назву запису.", true);
      title.focus();
      return;
    }
    attempt(confirm, () => send("confirm_add", { title: title.value }));
  });
  const cancel = () => { send("cancel").catch(() => {}); };
  element("cancel").addEventListener("click", cancel);
  app.addEventListener("keydown", event => { if (event.key === "Escape") cancel(); });
}

function showDesktop(initialEntries) {
  mount("desktop");
  const editor = element("editor");
  const recordValues = [...editor.querySelectorAll(".record-value")];
  const siteLink = element("site-link");
  const search = element("search");
  const list = element("entries");
  const count = element("record-count");
  const heading = element("detail-title");
  const generated = element("generated");
  const example = element("generator-example");
  const length = element("length");
  const optionFields = [...app.querySelectorAll("[data-option]")];
  const favorite = element("favorite");
  const status = element("feedback");
  const generatorStatus = element("generator-feedback");
  const settingsStatus = element("settings-feedback");
  const updateStatus = element("update-status");
  const importStatus = element("import-feedback");
  const deleteDialog = element("delete-dialog");
  const nav = [...app.querySelectorAll("nav button")];
  const fieldIds = { title: "name", username: "username", password: "password", origin: "origin", notes: "notes", favorite: "favorite" };
  let entries = initialEntries;
  let selected = null;
  let baseline = null;
  let editing = false;
  let view = "vault";
  let working = false;
  let lastTouch = 0;
  let generation = 0;
  let generateTimer;

  const blankDraft = () => ({
    title: "", username: "", password: "", origin: "", notes: "", favorite: view === "favorites",
  });

  function readDraft() {
    return Object.fromEntries(Object.entries(fieldIds).map(([field, input]) =>
      [field, field === "favorite" ? favorite.checked : element(input).value]));
  }

  function updateSave() {
    const modified = baseline && Object.entries(readDraft()).some(([field, value]) => baseline[field] !== value);
    element("save").hidden = !editing || !modified;
  }

  function setEditing(value) {
    editing = value;
    editor.classList.toggle("editing", value);
    for (const display of recordValues) {
      const input = element(display.dataset.value);
      input.hidden = input.readOnly = !value;
      display.hidden = value;
    }
    if (!value) renderRecordValues();
    element("edit").hidden = !selected || value;
    element("delete").hidden = !selected || !value;
    element("cancel-edit").hidden = !value;
    element("generate-entry").hidden = !value;
    updateSave();
  }

  function renderRecordValues() {
    for (const display of recordValues) {
      const input = element(display.dataset.value);
      const masked = input.id === "password" && input.type === "password";
      const note = input.id === "notes";
      const missing = note ? !input.value.trim() : !input.value;
      const text = display === siteLink ? siteLink.querySelector("span") : display;
      if (display === siteLink) {
        if (missing) siteLink.removeAttribute("href");
        else siteLink.href = input.value;
      }
      text.textContent = missing ? (note ? "Нотаток немає." : "—")
        : masked ? "••••••••••••" : input.value;
      display.classList.toggle("muted", missing);
    }
  }

  function renderList() {
    const query = search.value.trim().toLowerCase();
    const filtered = entries.filter(entry => {
      if (view === "favorites" && !entry.favorite) return false;
      if (!query) return true;
      const origin = query.includes("://")
        ? entry.origin
        : entry.origin.replace(/^https?:\/\//i, "");
      return [entry.title, entry.username, origin].some(value =>
        value.toLowerCase().includes(query));
    });
    count.textContent = filtered.length.toLocaleString("uk");
    count.setAttribute("aria-label", `Кількість записів: ${filtered.length}`);
    const top = list.scrollTop;
    const focusedId = list.contains(document.activeElement) ? document.activeElement.dataset.entryId : null;
    let focusedButton;
    const rows = document.createDocumentFragment();
    for (const entry of filtered) {
      const button = chooseButton(entry, selected === entry.id, true);
      if (entry.id === focusedId) focusedButton = button;
      button.addEventListener("click", () => run(async () => {
        const result = await send("open", { id: entry.id });
        openEditor(result.id, result.draft);
      }));
      rows.append(button);
    }
    if (!filtered.length) rows.append(emptyList("Записів немає."));
    list.replaceChildren(rows);
    list.scrollTop = top;
    focusedButton?.focus({ preventScroll: true });
  }

  function openEditor(id, draft) {
    editor.reset();
    setPasswordVisibility(element("password"), element("reveal"), false);
    selected = id;
    baseline = draft;
    favorite.checked = Boolean(draft?.favorite);
    element("star-control").hidden = !draft;
    editor.hidden = !draft;
    element("empty").hidden = Boolean(draft);
    heading.textContent = !draft ? "Дані запису" : draft.title || "Новий запис";
    if (draft) {
      for (const [field, input] of Object.entries(fieldIds)) {
        if (field === "favorite") element(input).checked = Boolean(draft[field]);
        else element(input).value = draft[field] ?? "";
      }
    }
    element("notes-panel").open = Boolean(draft?.notes?.trim());
    setEditing(Boolean(draft && !id));
    renderList();
  }

  async function run(operation, target = status) {
    if (working) return;
    working = true;
    feedback("", false, target);
    try { await operation(); }
    catch (error) { feedback(error.message, true, target); }
    finally { working = false; }
  }

  async function refresh() {
    const updated = await send("list");
    if (JSON.stringify(updated) !== JSON.stringify(entries) && editor.isConnected) {
      entries = updated;
      renderList();
    }
  }
  const timer = setInterval(() => {
    if (!working) refresh().catch(error => feedback(error.message, true, status));
  }, 2200);
  function activity(event) {
    if (!event.isTrusted || Date.now() - lastTouch < 15000) return;
    lastTouch = Date.now();
    window.ipc.postMessage(JSON.stringify({ request_id: 0, command: { action: "touch" } }));
  }
  app.addEventListener("pointerdown", activity);
  app.addEventListener("keydown", activity);
  stopWorkspace = () => {
    clearInterval(timer);
    clearTimeout(generateTimer);
    generation++;
    editor.reset();
    for (const display of recordValues) {
      if (display === siteLink) {
        siteLink.removeAttribute("href");
        siteLink.querySelector("span").textContent = "";
      } else {
        display.textContent = "";
      }
    }
    generated.textContent = "";
    app.removeEventListener("pointerdown", activity);
    app.removeEventListener("keydown", activity);
  };

  search.addEventListener("input", () => {
    list.scrollTop = 0;
    renderList();
  });
  function setView(next) {
    view = next;
    for (const node of nav) {
      if (node.dataset.view === view) node.setAttribute("aria-current", "page");
      else node.removeAttribute("aria-current");
    }
    const generator = view === "generator";
    const settings = view === "settings";
    element("generator-pane").hidden = !generator;
    element("settings-pane").hidden = !settings;
    element("list-pane").hidden = generator || settings;
    element("details").hidden = generator || settings;
    element("list-title").textContent = view === "favorites" ? "Обране" : "Записи";
    element("import-browser").hidden = view !== "vault";
    importStatus.hidden = view !== "vault";
    renderList();
    if (generator && !generated.textContent) scheduleGenerate();
    if (settings) loadSettings();
  }
  for (const button of nav) {
    button.addEventListener("click", () => {
      if (!working) setView(button.dataset.view);
    });
  }
  element("lock").addEventListener("click", () => run(async () => {
    await send("lock");
    window.aegisLocked();
  }));
  element("new").addEventListener("click", () => run(async () => {
    await send("new_entry");
    openEditor(null, blankDraft());
    element("name").focus();
  }));
  element("import-browser").addEventListener("click", () => run(async () => {
    const result = await send("import_browser_csv");
    if (!result || !importStatus.isConnected) return;
    entries = result.entries;
    renderList();
    feedback(`Додано: ${result.added}. Повтори: ${result.duplicates}. Пропущено: ${result.skipped}.`, false, importStatus);
  }, importStatus));
  editor.addEventListener("submit", event => {
    event.preventDefault();
    if (!editing || element("save").hidden) return;
    run(async () => {
      const draft = readDraft();
      const id = await send("save", { entry: draft });
      const saved = await send("open", { id });
      await refresh();
      openEditor(saved.id, saved.draft);
      feedback("Збережено.", false, status);
    });
  });
  editor.addEventListener("input", updateSave);
  element("edit").addEventListener("click", () => {
    if (working || !selected) return;
    setEditing(true);
    element("name").focus();
  });
  element("cancel-edit").addEventListener("click", () => {
    if (!working) openEditor(selected, selected ? baseline : null);
  });
  favorite.addEventListener("change", () => {
    if (!baseline) return;
    if (working) {
      favorite.checked = Boolean(baseline.favorite);
      return;
    }
    if (!selected) {
      updateSave();
      return;
    }
    const desired = favorite.checked;
    favorite.checked = baseline.favorite;
    favorite.disabled = true;
    run(async () => {
      try {
        entries = await send("set_favorite", { id: selected, favorite: desired });
        baseline.favorite = desired;
        favorite.checked = desired;
        renderList();
        updateSave();
      } finally {
        favorite.disabled = false;
      }
    });
  });
  element("delete").addEventListener("click", () => { if (!working) deleteDialog.showModal(); });
  element("keep").addEventListener("click", () => deleteDialog.close());
  element("confirm-delete").addEventListener("click", () => run(async () => {
    deleteDialog.close();
    await send("delete");
    await refresh();
    openEditor(null, null);
  }));
  element("reveal").addEventListener("click", event => {
    const password = element("password");
    setPasswordVisibility(password, event.currentTarget, password.type === "password");
    if (!editing) renderRecordValues();
  });
  siteLink.addEventListener("click", event => {
    event.preventDefault();
    if (!editing && selected && baseline?.origin) run(() => send("open_site"));
  });
  async function copy(text, target) {
    await send("copy", { text });
    feedback("Скопійовано.", false, target);
  }
  for (const button of editor.querySelectorAll("[data-copy]")) {
    button.addEventListener("click", () => run(() => copy(element(button.dataset.copy).value, status)));
  }
  function generate() {
    const options = Object.fromEntries(optionFields.map(field => [field.dataset.option, field.checked]));
    return send("generate", { options: { ...options, length: Number(length.value) } });
  }
  element("generate-entry").addEventListener("click", () => run(async () => {
    if (!editing) return;
    element("password").value = (await generate()).password;
    updateSave();
  }));
  const copyButton = element("copy-generated");
  const useButton = element("use-generated");
  function scheduleGenerate(delay = 0) {
    element("length-value").value = length.value;
    clearTimeout(generateTimer);
    const current = ++generation;
    generated.textContent = "";
    example.textContent = "—";
    copyButton.disabled = useButton.disabled = true;
    feedback("", false, generatorStatus);
    generateTimer = setTimeout(async () => {
      try {
        const result = await generate();
        if (generation !== current || !generated.isConnected) return;
        generated.textContent = result.password;
        example.textContent = result.example;
        copyButton.disabled = useButton.disabled = false;
      } catch (error) {
        if (generation === current) feedback(error.message, true, generatorStatus);
      }
    }, delay);
  }
  element("generate").addEventListener("click", () => scheduleGenerate());
  length.addEventListener("input", () => scheduleGenerate(140));
  for (const field of optionFields) field.addEventListener("change", () => scheduleGenerate());
  element("reset-generator").addEventListener("click", () => {
    length.value = length.defaultValue;
    for (const field of optionFields) field.checked = field.defaultChecked;
    scheduleGenerate();
  });
  element("copy-generated").addEventListener("click", () => run(
    () => copy(generated.textContent, generatorStatus), generatorStatus));
  useButton.addEventListener("click", () => run(async () => {
    const password = generated.textContent;
    await send("copy", { text: password });
    await send("new_entry");
    setView("vault");
    openEditor(null, blankDraft());
    element("password").value = password;
    updateSave();
    element("name").focus();
    feedback("Пароль скопійовано й підставлено в новий запис.", false, status);
  }, generatorStatus));

  const idleSelect = element("setting-idle");
  const clipboardSelect = element("setting-clipboard");
  const checkUpdateBtn = element("check-update");
  const installUpdateBtn = element("install-update");
  const upgradeForm = element("upgrade-vault-form");
  const upgradeMaster = element("upgrade-master");
  const changePasswordForm = element("change-password-form");
  const toggleChangePasswordBtn = element("toggle-change-password");
  const cancelChangePasswordBtn = element("cancel-change-password");
  const pwCurrent = element("pw-current");
  const pwNew = element("pw-new");
  const pwConfirm = element("pw-confirm");

  function setChangePasswordOpen(open) {
    changePasswordForm.reset();
    changePasswordForm.hidden = !open;
    toggleChangePasswordBtn.hidden = open;
    if (open) pwCurrent.focus();
  }

  toggleChangePasswordBtn.addEventListener("click", () => setChangePasswordOpen(true));
  cancelChangePasswordBtn.addEventListener("click", () => setChangePasswordOpen(false));

  async function loadSettings() {
    feedback("", false, settingsStatus);
    try {
      const info = await send("get_settings");
      idleSelect.value = String(info.idle_seconds);
      clipboardSelect.value = String(info.clipboard_seconds);
      element("setting-version").textContent = "v" + info.version;
      element("setting-mode").textContent = info.portable ? "Portable" : "Встановлена (Installed)";
      element("setting-crypto").textContent = `v${info.vault_version} · Argon2id + XChaCha20-Poly1305`;
      element("setting-vault-path").textContent = info.vault_path;
      upgradeForm.hidden = info.vault_version >= 2;
      upgradeMaster.value = "";
      setChangePasswordOpen(false);
    } catch (error) {
      feedback(error.message, true, settingsStatus);
    }
  }

  changePasswordForm.addEventListener("submit", event => {
    event.preventDefault();
    run(async () => {
      const current_password = pwCurrent.value;
      const new_password = pwNew.value;
      const confirmation = pwConfirm.value;
      const result = await send("change_password", { current_password, new_password, confirmation });
      element("setting-crypto").textContent = `v${result.vault_version} · Argon2id + XChaCha20-Poly1305`;
      upgradeForm.hidden = true;
      setChangePasswordOpen(false);
      feedback("Майстер-пароль змінено, сховище та бекап оновлено.", false, settingsStatus);
    }, settingsStatus);
  });

  upgradeForm.addEventListener("submit", event => {
    event.preventDefault();
    run(async () => {
      const password = upgradeMaster.value;
      upgradeMaster.value = "";
      const result = await send("upgrade_vault", { password });
      element("setting-crypto").textContent = `v${result.vault_version} · Argon2id + XChaCha20-Poly1305`;
      upgradeForm.hidden = true;
      feedback("Сховище оновлено до v2 (128 MiB Argon2id).", false, settingsStatus);
    }, settingsStatus);
  });

  async function saveSettings() {
    await run(async () => {
      await send("save_settings", {
        idle_seconds: Number(idleSelect.value),
        clipboard_seconds: Number(clipboardSelect.value),
      });
      feedback("Налаштування збережено.", false, settingsStatus);
    }, settingsStatus);
  }

  idleSelect.addEventListener("change", saveSettings);
  clipboardSelect.addEventListener("change", saveSettings);

  checkUpdateBtn.addEventListener("click", () => {
    if (working) return;
    working = true;
    checkUpdateBtn.disabled = true;
    installUpdateBtn.hidden = true;
    updateStatus.classList.remove("error");
    updateStatus.textContent = "Перевіряємо оновлення…";
    send("check_update").then(info => {
      if (info.available) {
        updateStatus.textContent = `Доступне оновлення: v${info.latest} (поточна v${info.current}).`;
        installUpdateBtn.hidden = false;
      } else {
        updateStatus.textContent = `Ви використовуєте останню версію (v${info.current}).`;
      }
    }).catch(error => {
      updateStatus.classList.add("error");
      updateStatus.textContent = error.message;
    }).finally(() => {
      working = false;
      checkUpdateBtn.disabled = false;
    });
  });

  installUpdateBtn.addEventListener("click", () => {
    if (working) return;
    working = true;
    installUpdateBtn.disabled = true;
    checkUpdateBtn.disabled = true;
    updateStatus.classList.remove("error");
    updateStatus.textContent = "Завантаження і перевірка SHA-256…";
    send("install_update").catch(error => {
      updateStatus.classList.add("error");
      updateStatus.textContent = error.message;
      working = false;
      installUpdateBtn.disabled = false;
      checkUpdateBtn.disabled = false;
    });
  });

  renderList();
}

document.addEventListener("keydown", event => {
  if (event.key === "F5" || ((event.ctrlKey || event.metaKey) && ["r", "p"].includes(event.key.toLowerCase()))) {
    event.preventDefault();
  }
});

send("state").then(state => {
  if (state.mode === "desktop") {
    mount("unlock");
    showUnlock(state.exists);
  } else {
    showBrowser(state);
  }
}).catch(error => {
  app.querySelector(".startup").textContent = error.message;
});
