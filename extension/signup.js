(() => {
  const groups = [
    "ABCDEFGHJKLMNPQRSTUVWXYZ", "abcdefghijkmnopqrstuvwxyz", "23456789", "!@#%_+-",
  ];
  const alphabet = groups.join("");
  const signupSignal = /sign[\s_/-]?up|registration|regist(?:er|ration)|create[\s_/-]?(?:an?[\s_/-]?)?account|реєстрац|зареєстру|створити обліков|створити акаунт/i;
  const loginSignal = /(?:^|[\s_/-])(?:log[\s_-]?in|sign[\s_-]?in|вхід|увійти|увійдіть|identifier)(?:$|[\s_/-])/i;
  const loginName = /^(?:user(?:[-_]?name)?|login|email|identifier|логін|пошта)$/i;
  const valueSetter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
  let panel;
  let button;
  let message;
  let anchor;
  let mode;
  let pending = false;
  let watchingPosition = false;
  let watchTimer;
  const watchedFields = new Map();

  function token(input, name) {
    return input.autocomplete.toLowerCase().split(/\s+/).includes(name);
  }

  function writable(input) {
    const style = getComputedStyle(input);
    const rect = input.getBoundingClientRect();
    return !input.matches(":disabled, [readonly]") && input.getClientRects().length > 0
      && rect.width > 0 && rect.height > 0
      && !input.closest("[hidden], [inert]")
      && style.visibility === "visible" && Number(style.opacity) > 0;
  }

  function formSignal(form, pattern) {
    return pattern.test(location.pathname)
      || pattern.test(form?.getAttribute("action") ?? "")
      || (form && [...form.elements].some(field => field.type === "submit"
        && pattern.test(field instanceof HTMLInputElement ? field.value : field.textContent)));
  }

  function registrationFields(input) {
    if (!(input instanceof HTMLInputElement) || input.type !== "password" || !writable(input)) return [];
    const fields = input.form ? [...input.form.elements].filter(field =>
      field instanceof HTMLInputElement && field.type === "password" && writable(field)) : [input];
    if (fields.some(field => token(field, "current-password"))) return [];
    const newPassword = fields.filter(field => token(field, "new-password"));
    if (newPassword.length) {
      const confirmations = fields.filter(field => !newPassword.includes(field)
        && /confirm|repeat|retype|повтор/i.test(field.name + " " + field.id + " " + field.placeholder));
      const result = [...newPassword, ...confirmations];
      return result.length <= 2 && result.includes(input) ? result : [];
    }
    if (!input.form || fields.length > 2) return [];
    return formSignal(input.form, signupSignal) ? fields : [];
  }

  function sameOriginForm(form) {
    if (!form) return true;
    const actions = [form.getAttribute("action"), ...[...form.elements]
      .filter(control => ["submit", "image"].includes(control.type))
      .map(control => control.getAttribute("formaction"))].filter(Boolean);
    return actions.every(action => {
      try { return new URL(action, document.baseURI).origin === location.origin; }
      catch { return false; }
    });
  }

  function formMode(input) {
    if (registrationFields(input).length) return "registration";
    return loginTarget(input) ? "login" : null;
  }

  function loginTarget(input) {
    if (!(input instanceof HTMLInputElement) || !["password", "text", "email", "tel"].includes(input.type)
        || !writable(input)) return null;
    const form = input.form;
    const controls = form ? [...form.elements] : [...document.querySelectorAll("input")].filter(field => !field.form);
    const passwords = controls.filter(field =>
      field instanceof HTMLInputElement && field.type === "password" && writable(field));
    if (passwords.some(field => token(field, "new-password"))) return null;
    if (input.type === "password") return { form, password: input, username: null };

    if (token(input, "one-time-code") || formSignal(form, signupSignal)) return null;
    const markedUsername = token(input, "username");
    const looksLikeUsername = markedUsername || input.type === "email"
      || token(input, "email") || loginName.test(input.name) || loginName.test(input.id);
    if (!looksLikeUsername) return null;

    const markedPasswords = passwords.filter(field => token(field, "current-password"));
    const candidates = markedPasswords.length ? markedPasswords : passwords;
    if (candidates.length === 1 && (form || markedUsername || formSignal(form, loginSignal))) {
      return { form, password: candidates[0], username: input };
    }
    if (passwords.length === 0 && (markedUsername || formSignal(form, loginSignal))) {
      return { form, password: null, username: input };
    }
    return null;
  }

  function identifier(input, requireValue = true) {
    const inputs = (input.form ? [...input.form.elements] : [...document.querySelectorAll("input")])
      .filter(candidate => candidate instanceof HTMLInputElement && writable(candidate)
        && ["email", "text", "tel"].includes(candidate.type) && !token(candidate, "one-time-code"));
    const usable = field => !requireValue || field.value.trim();
    const username = inputs.filter(field => token(field, "username"));
    if (username.length === 1 && usable(username[0])) return username[0];
    const email = inputs.filter(field => field.type === "email" || token(field, "email"));
    if (email.length === 1 && usable(email[0])) return email[0];
    const named = inputs.filter(field =>
      /^(?:user(?:[-_]?name)?|login|email|phone|телефон|логін|пошта)$/i.test(field.name || field.id));
    if (named.length === 1 && usable(named[0])) return named[0];
    return null;
  }

  function randomIndex(size) {
    const byte = new Uint8Array(1);
    const limit = 256 - (256 % size);
    do { crypto.getRandomValues(byte); } while (byte[0] >= limit);
    return byte[0] % size;
  }

  function generate(length) {
    const result = groups.map(group => group[randomIndex(group.length)]);
    while (result.length < length) result.push(alphabet[randomIndex(alphabet.length)]);
    for (let end = result.length - 1; end > 0; end--) {
      const index = randomIndex(end + 1);
      [result[end], result[index]] = [result[index], result[end]];
    }
    return result.join("");
  }

  function initialize() {
    panel = document.createElement("div");
    panel.hidden = true;
    const root = panel.attachShadow({ mode: "closed" });
    const styles = new CSSStyleSheet();
    styles.replaceSync(`
      :host { all: initial; position: fixed; z-index: 2147483647; display: block; width: min(270px, calc(100vw - 16px)); }
      :host([hidden]) { display: none; }
      section { color: #f6edda; background: #201510; border: 1px solid #5a3b2b; border-radius: 9px;
        box-shadow: 0 5px 20px #0005; padding: 10px; font: 13px/1.4 system-ui, sans-serif; }
      button { width: 100%; padding: 8px; border: 0; border-radius: 5px; cursor: pointer; font: inherit;
        font-weight: 650; background: #eba269; color: #2a140a; }
      button:focus-visible { outline: 2px solid white; outline-offset: 2px; }
      button:disabled { cursor: wait; opacity: .7; }
      .status { display: flex; align-items: center; gap: 6px; margin-top: 6px; }
      canvas { flex: 0 0 20px; width: 20px; height: 20px; }
      canvas[hidden] { display: none; }
      p { margin: 0; overflow-wrap: anywhere; }
    `);
    root.adoptedStyleSheets = [styles];
    const card = document.createElement("section");
    button = document.createElement("button");
    button.type = "button";
    button.addEventListener("click", event => {
      if (!event.isTrusted || pending) return;
      if (mode === "login") fillLogin();
      else saveAndFill();
    });
    message = document.createElement("p");
    message.setAttribute("role", "status");
    message.textContent = "Пароль нового облікового запису";
    const status = document.createElement("div");
    status.className = "status";
    const mark = document.createElement("canvas");
    mark.width = mark.height = 32;
    mark.hidden = true;
    mark.setAttribute("aria-hidden", "true");
    status.append(mark, message);
    card.append(button, status);
    root.append(card);
    document.documentElement.append(panel);
    // Painting decoded pixels keeps the mark visible under a page's img-src policy.
    chrome.runtime.sendMessage({ action: "inline_icon" }).then(pixels => {
      if (!Array.isArray(pixels) || pixels.length !== 32 * 32 * 4) return;
      const context = mark.getContext("2d");
      if (!context) return;
      context.putImageData(new ImageData(Uint8ClampedArray.from(pixels), 32, 32), 0, 0);
      mark.hidden = false;
      position();
    }).catch(() => {});
  }

  function position() {
    if (!panel || panel.hidden || !anchor?.isConnected) return;
    const rect = anchor.getBoundingClientRect();
    const width = panel.offsetWidth;
    const right = rect.right + width + 16 <= window.innerWidth;
    const leftSide = rect.left >= width + 16;
    const left = right ? rect.right + 8 : leftSide ? rect.left - width - 8
      : Math.max(8, Math.min(rect.left, window.innerWidth - width - 8));
    const top = right || leftSide ? Math.max(8, Math.min(rect.top, window.innerHeight - panel.offsetHeight - 8))
      : rect.bottom + panel.offsetHeight + 12 <= window.innerHeight
      ? rect.bottom + 6 : Math.max(8, rect.top - panel.offsetHeight - 6);
    panel.style.left = left + "px";
    panel.style.top = top + "px";
  }

  function hide(force = false) {
    if (!panel || (pending && !force)) return;
    panel.hidden = true;
    anchor = null;
    clearInterval(watchTimer);
    watchedFields.clear();
  }

  function checkForFill() {
    if (!anchor?.isConnected || [...watchedFields].some(([field, original]) =>
      field.isConnected && field.value && field.value !== original)) {
      hide(true);
    }
  }

  function offer(input) {
    const action = formMode(input);
    if (!action) return hide();
    const target = action === "login" ? loginTarget(input) : null;
    const passwords = target ? [target.password] : registrationFields(input);
    if (passwords.some(field => field?.value) || input.matches(":autofill")) return hide();
    show(input, action);
    const fields = target ? [input, target.password, target.username ?? identifier(input, false)] : passwords;
    watchedFields.clear();
    for (const field of fields) if (field) watchedFields.set(field, field.value);
    clearInterval(watchTimer);
    watchTimer = setInterval(checkForFill, 200);
  }

  function show(input, action) {
    if (!panel) initialize();
    if (!watchingPosition) {
      window.addEventListener("resize", position);
      window.addEventListener("scroll", position, true);
      watchingPosition = true;
    }
    anchor = input;
    mode = action;
    panel.hidden = false;
    button.hidden = false;
    button.textContent = action === "login" ? "Заповнити з Aegis" : "Згенерувати й зберегти в Aegis";
    message.textContent = action === "login" ? "Обери збережений обліковий запис" : "Пароль нового облікового запису";
    position();
  }

  async function fillLogin() {
    const input = anchor;
    const target = loginTarget(input);
    if (!target) return;
    const { form, password, username } = target;
    const usernameOnly = !password;
    const currentUsername = username?.value;
    const origin = location.origin;
    if (!sameOriginForm(form)) {
      message.textContent = "Форма надсилає дані на інший сайт.";
      return;
    }
    if (password?.value) {
      message.textContent = "Очисть поле пароля, щоб заповнити форму з Aegis.";
      return;
    }
    pending = true;
    button.disabled = true;
    message.textContent = "Обери обліковий запис у вікні Aegis.";
    let result;
    try {
      result = await chrome.runtime.sendMessage({ action: "fill_login", usernameOnly });
      if (result?.status === "no_match") {
        hide(true);
        return;
      }
      if (result?.status !== (usernameOnly ? "username" : "fill")) {
        message.textContent = result?.status === "cancelled" ? "Заповнення скасовано."
          : result?.message ?? "Не вдалося зв’язатися з Aegis.";
        return;
      }
      const current = loginTarget(input);
      if (anchor !== input || !input.isConnected || !current || current.form !== form || current.password !== password
          || current.username !== username || password?.value || username?.value !== currentUsername
          || formMode(input) !== "login") {
        message.textContent = "Форма змінилася. Відкрий Aegis ще раз.";
        return;
      }
      const outcome = globalThis.aegisFillPage(origin, result.username, usernameOnly ? null : result.password, password, username);
      if (["filled", "password_only", "username_only"].includes(outcome)) {
        hide(true);
      } else {
        message.textContent = "Цю форму не вдалося заповнити.";
      }
    } catch {
      message.textContent = "Не вдалося зв’язатися з Aegis. Онови сторінку і спробуй ще раз.";
    } finally {
      if (result?.status === "fill" || result?.status === "username") {
        result.username = "";
        result.password = "";
      }
      pending = false;
      button.disabled = false;
      position();
    }
  }

  async function saveAndFill() {
    const input = anchor;
    const fields = registrationFields(input);
    const form = input?.form;
    if (!fields.length || !sameOriginForm(form)) {
      message.textContent = "Для цієї форми генерація недоступна.";
      return;
    }
    const login = identifier(input);
    const username = login?.value.trim();
    if (!username || username.length > 512) {
      message.textContent = "Спочатку введи логін або email у формі, потім повернись до пароля.";
      return;
    }
    if (fields.some(field => field.value)) {
      message.textContent = "Очисть поля пароля, щоб згенерувати новий.";
      return;
    }
    const minimum = Math.max(12, ...fields.map(field => field.minLength));
    const maximum = Math.min(64, ...fields.map(field => field.maxLength >= 0 ? field.maxLength : 64));
    if (minimum > maximum) {
      message.textContent = "Обмеження довжини пароля на цьому сайті не підтримуються.";
      return;
    }
    let password = generate(Math.max(minimum, Math.min(20, maximum)));
    pending = true;
    button.disabled = true;
    message.textContent = "Підтвердь збереження у вікні Aegis.";
    try {
      const result = await chrome.runtime.sendMessage({ action: "save_registration", username, password });
      if (result?.status !== "saved") {
        message.textContent = result?.status === "cancelled" ? "Збереження скасовано."
          : result?.message ?? "Не вдалося зв’язатися з Aegis.";
        return;
      }
      const current = registrationFields(input);
      const sameFields = current.length === fields.length && fields.every((field, index) => field === current[index]);
      if (anchor !== input || !sameFields || input.form !== form || !sameOriginForm(form) || !login.isConnected
          || login.value.trim() !== username || fields.some(field => field.value)) {
        message.textContent = "Пароль збережено в Aegis. Форма змінилася, тож встав його вручну.";
        return;
      }
      for (const field of fields) valueSetter.call(field, password);
      for (const field of fields) {
        field.dispatchEvent(new Event("input", { bubbles: true, composed: true }));
        field.dispatchEvent(new Event("change", { bubbles: true }));
      }
      hide(true);
    } catch {
      message.textContent = "Не вдалося зв’язатися з Aegis. Онови сторінку і спробуй ще раз.";
    } finally {
      password = "";
      pending = false;
      button.disabled = false;
      position();
    }
  }

  document.addEventListener("focusin", event => {
    if (pending || event.target === panel) return;
    offer(event.target);
  }, true);
  for (const eventName of ["input", "change"]) {
    document.addEventListener(eventName, event => {
      if (watchedFields.has(event.target)) checkForFill();
    }, true);
  }
  document.addEventListener("pointerdown", event => {
    if (event.target !== panel && event.target !== anchor && !formMode(event.target)) hide();
  }, true);
  document.addEventListener("keydown", event => {
    if (event.key === "Escape") hide();
  }, true);
  offer(document.activeElement);
})();
