// Carrega os scripts do index.html, na ordem, num ambiente falso (DOM e Tauri de mentira) e falha se algum der erro ao
// carregar. Pega o que `node --check` não pega: referência a algo definido em outro arquivo que ainda não carregou
// (foi o que quebrou o roteador quando o app.js foi dividido).
const fs = require("fs"), vm = require("vm"), path = require("path");
const ui = path.join(__dirname, "..", "ui");
const html = fs.readFileSync(path.join(ui, "index.html"), "utf8");
const scripts = [...html.matchAll(/<script src="([^"]+)"><\/script>/g)].map(m => m[1]);

// objeto que aceita qualquer acesso/chamada/atribuição (serve de document, elementos, etc.)
const dummy = () => {
  const f = function () {};
  const p = new Proxy(f, {
    get: (_, k) => (k === Symbol.toPrimitive ? () => "" : k === "length" ? 0 : k === "then" ? undefined : k === Symbol.iterator ? function* () {} : p),
    set: () => true,
    apply: () => p,
    construct: () => p,
  });
  return p;
};
const store = new Map();
const sandbox = {
  console, setTimeout: () => 0, clearTimeout() {}, setInterval: () => 0, clearInterval() {}, requestAnimationFrame: () => 0, cancelAnimationFrame() {},
  document: dummy(), navigator: { language: "pt-BR" }, location: { hash: "", href: "" }, history: dummy(),
  localStorage: { getItem: k => (store.has(k) ? store.get(k) : null), setItem: (k, v) => store.set(k, String(v)), key: i => [...store.keys()][i] ?? null, get length() { return store.size; } },
  fetch: async () => ({ text: async () => "[]", json: async () => ({}) }), addEventListener() {}, removeEventListener() {},
  Notification: dummy(), URL, URLSearchParams, Intl, JSON, Date, Math, Promise, Map, Set, Object, Array, String, Number, Boolean, RegExp, Error, Symbol,
  __TAURI__: { core: { invoke: async cmd => (cmd === "get_settings" ? {} : null) }, event: { listen: async () => () => {} }, dialog: { open: async () => null } },
};
sandbox.window = sandbox;
vm.createContext(sandbox);

process.on("unhandledRejection", () => {});   // o início assíncrono do app roda contra dados falsos; só importa o carregamento
const errors = [];
for (const s of scripts) {
  try { vm.runInContext(fs.readFileSync(path.join(ui, s), "utf8"), sandbox, { filename: s }); }
  catch (e) { errors.push(`${s}: ${e.name}: ${e.message}`); }
}
if (errors.length) { console.error("erro ao carregar:\n  " + errors.join("\n  ")); process.exit(1); }
console.log(`ok  ${scripts.length} scripts carregam na ordem do index.html`);
