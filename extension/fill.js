// executeScript serializes this function. It cannot capture module state.
function fillPage(expectedOrigin, username, password, preferredField, preferredUsername) {
  if (location.origin !== expectedOrigin) return "navigated";

  function visible(input) {
    const style = getComputedStyle(input);
    const rect = input.getBoundingClientRect();
    return !input.matches(":disabled, [readonly]") && !input.closest("[inert], [hidden]")
      && input.getClientRects().length > 0 && rect.width > 0 && rect.height > 0
      && style.visibility === "visible" && Number(style.opacity) > 0;
  }

  function autocomplete(input, token) {
    return input.autocomplete.toLowerCase().split(/\s+/).includes(token);
  }

  const usernameOnly = password === null;
  const passwords = [...document.querySelectorAll('input[type="password"]')].filter(input =>
    visible(input) && (!preferredField || input.form === preferredField.form));
  const marked = passwords.filter(input => autocomplete(input, "current-password"));
  const eligible = marked.length ? marked : passwords.filter(input => !autocomplete(input, "new-password"));
  const passwordField = usernameOnly ? null : preferredField
    ? eligible.find(field => field === preferredField)
    : eligible.length === 1 ? eligible[0] : null;
  if (usernameOnly ? !preferredUsername || !username : !passwordField) return "no_form";
  const form = (passwordField ?? preferredUsername).form;
  // A form's submit button can override its action.
  if (form) {
    const target = form.getAttribute("action") || location.href;
    const targets = [target, ...[...form.elements]
      .filter(control => control.type === "submit" || control.type === "image")
      .map(control => control.getAttribute("formaction")).filter(Boolean)];
    for (const action of targets) {
      try {
        if (new URL(action, document.baseURI).origin !== expectedOrigin) return "other_site";
      } catch {
        return "other_site";
      }
    }
  }
  const inputs = (form ? [...form.elements] : [...document.querySelectorAll("input")])
    .filter(input => input instanceof HTMLInputElement && visible(input)
      && ["text", "email", "tel"].includes(input.type)
      && !autocomplete(input, "one-time-code"));
  const named = inputs.filter(input => autocomplete(input, "username"));
  const preceding = passwordField ? inputs.filter(input => input.compareDocumentPosition(passwordField)
    & Node.DOCUMENT_POSITION_FOLLOWING) : [];
  if (preferredUsername && !inputs.includes(preferredUsername)) return "no_form";
  const usernameField = preferredUsername ?? (named.length === 1 ? named[0] : named.length === 0 &&
    (form ? preceding.length > 0 : preceding.length === 1) ? preceding.at(-1) : null);
  const setValue = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
  const fields = usernameField && username ? [[usernameField, username]] : [];
  if (passwordField) fields.push([passwordField, password]);
  for (const [input, value] of fields) setValue.call(input, value);
  for (const [input] of fields) {
    input.dispatchEvent(new Event("input", { bubbles: true, composed: true }));
    input.dispatchEvent(new Event("change", { bubbles: true }));
  }
  return usernameOnly ? "username_only" : username && !usernameField ? "password_only" : "filled";
}

globalThis.aegisFillPage = fillPage;
