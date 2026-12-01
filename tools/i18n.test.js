// Testes do núcleo de idiomas: node tools/i18n.test.js
const fs = require("fs"), vm = require("vm"), assert = require("assert");
function load(nav) {
  const doc = { documentElement: {}, querySelectorAll: () => [] };
  const ctx = { window: {}, document: doc, navigator: { language: nav } };
  ctx.window = ctx;
  vm.createContext(ctx);
  vm.runInContext(fs.readFileSync(__dirname + "/../ui/i18n.js", "utf8") + "\nthis.api = { t: _t, tm, setLang, resolveLang, locale, curLang, systemLang, LANG_LIST };", ctx);
  ctx.I18N.en = { "Biblioteca": "Library", "Importado: {n} título(s)": "Imported: {n} title(s)", "{a}: chave recusada (HTTP {code}).": "{a}: key rejected (HTTP {code}).", "Sem conexão": "No connection" };
  ctx.I18N.es = { "Biblioteca": "Biblioteca" };
  return ctx.api;
}
let n = 0; const ok = (name, fn) => { fn(); n++; console.log("ok  " + name); };

ok("português devolve a própria frase e preenche {variáveis}", () => {
  const a = load("pt-BR"); a.setLang("pt");
  assert.strictEqual(a.t("Biblioteca"), "Biblioteca");
  assert.strictEqual(a.t("Importado: {n} título(s)", { n: 4 }), "Importado: 4 título(s)");
});
ok("inglês traduz, preenche e cai para o original se faltar", () => {
  const a = load("en-GB"); a.setLang("en");
  assert.strictEqual(a.t("Biblioteca"), "Library");
  assert.strictEqual(a.t("Importado: {n} título(s)", { n: 2 }), "Imported: 2 title(s)");
  assert.strictEqual(a.t("Frase sem tradução {x}", { x: 1 }), "Frase sem tradução 1");
  assert.strictEqual(a.t("Sem {faltando}"), "Sem {faltando}");
});
ok("automático usa o idioma do sistema; desconhecido vira inglês", () => {
  assert.strictEqual(load("es-MX").resolveLang("auto"), "es");
  assert.strictEqual(load("ja-JP").resolveLang("auto"), "en");
  assert.strictEqual(load("pt-PT").resolveLang("auto"), "pt");
  assert.strictEqual(load("fr").resolveLang("zz"), "en");
});
ok("tm traduz mensagem do backend com partes variáveis", () => {
  const a = load("en"); a.setLang("en");
  assert.strictEqual(a.tm("Google: chave recusada (HTTP 403)."), "Google: key rejected (HTTP 403).");
  assert.strictEqual(a.tm("Sem conexão"), "No connection");
  assert.strictEqual(a.tm("Mensagem desconhecida (x)"), "Mensagem desconhecida (x)");
  const p = load("pt"); p.setLang("pt"); assert.strictEqual(p.tm("Sem conexão"), "Sem conexão");
});
ok("formato regional segue o sistema quando o idioma bate", () => {
  const a = load("en-US"); a.setLang("en"); assert.strictEqual(a.locale(), "en-US");
  const b = load("pt-BR"); b.setLang("en"); assert.strictEqual(b.locale(), "en-GB");
  const c = load("es-AR"); c.setLang("es"); assert.strictEqual(c.locale(), "es-AR");
});
ok("idioma de teste xx marca o que passou por t()", () => {
  const a = load("pt"); a.setLang("xx"); assert.strictEqual(a.t("Olá {n}", { n: 1 }), "«Olá 1»");
});
console.log(`\n${n} testes passaram`);
