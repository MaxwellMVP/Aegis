export function siteOrigin(url) {
  try {
    const parsed = new URL(url);
    const local = parsed.hostname === "localhost" || parsed.hostname === "[::1]"
      || parsed.hostname.startsWith("127.") && /^127\.\d+\.\d+\.\d+$/.test(parsed.hostname);
    if (!parsed.username && !parsed.password &&
        (parsed.protocol === "https:" || parsed.protocol === "http:" && local)) {
      return parsed.origin;
    }
  } catch {
    // Some browser pages do not provide a web address.
  }
  return null;
}
