"use strict";
/* ========== Idiomas da interface ==========
   O texto-fonte do app é o português do Brasil: a própria frase é a chave.  _t("Biblioteca") -> "Library" (en).
   Cada idioma é um arquivo i18n/<codigo>.js que preenche window.I18N[<codigo>] = { "frase em português": "tradução", ... }.
   Frases com variáveis usam {nome}:  _t("Importado: {n} título(s)", { n: 4 }).
   O que não tiver tradução cai de volta para a frase original, nunca fica em branco.
   Para acrescentar um idioma: crie i18n/<codigo>.js, inclua-o no index.html e acrescente a linha em LANG_LIST. */
window.I18N = window.I18N || {};

// [código, nome na própria língua, formato regional padrão para datas e números]
const LANG_LIST = [
  ["pt", "Português (Brasil)", "pt-BR"],
  ["en", "English", "en-GB"],
  ["es", "Español", "es-ES"],
  ["fr", "Français", "fr-FR"],
  ["de", "Deutsch", "de-DE"],
  ["it", "Italiano", "it-IT"],
];
let CUR = "pt";
const TPL_CACHE = {};

const systemLang = () => { const l = String(navigator.language || "pt").toLowerCase().split("-")[0]; return LANG_LIST.some(x => x[0] === l) ? l : "en"; };
const resolveLang = pref => (!pref || pref === "auto" ? systemLang() : (LANG_LIST.some(x => x[0] === pref) || pref === "xx" ? pref : "en"));
const curLang = () => CUR;

function setLang(pref) {
  CUR = resolveLang(pref);
  document.documentElement.lang = CUR === "xx" ? "pt" : CUR;
  applyStatic();
  return CUR;
}

function fill(s, params) {
  return params ? s.replace(/\{(\w+)\}/g, (m, k) => (params[k] !== undefined && params[k] !== null ? String(params[k]) : m)) : s;
}

/* Traduz uma frase do app. `params` substitui {nome}. */
function _t(key, params) {
  const dict = window.I18N[CUR];
  const s = dict && Object.prototype.hasOwnProperty.call(dict, key) ? dict[key] : key;
  const out = fill(s, params);
  return CUR === "xx" ? "«" + out + "»" : out;      // "xx" é o idioma de teste: marca o que passou pelo t()
}

/* Marca uma frase para tradução posterior (tabelas definidas na carga do script): devolve a própria frase; traduza no uso com _t(). */
const _k = s => s;
/* Plural: _tn(n, "{n} item", "{n} itens") */
const _tn = (n, one, many, params) => _t(n === 1 ? one : many, Object.assign({ n }, params));

/* Traduz mensagens vindas do backend (Rust), que chegam em português e podem ter partes variáveis. */
function tm(msg) {
  msg = String(msg ?? "");
  const dict = window.I18N[CUR];
  if (CUR === "pt" || !dict) return msg;
  if (Object.prototype.hasOwnProperty.call(dict, msg)) return dict[msg];
  let list = TPL_CACHE[CUR];
  if (!list) {
    list = TPL_CACHE[CUR] = Object.keys(dict).filter(k => /\{\w+\}/.test(k)).map(k => {
      const names = [];
      const re = new RegExp("^" + k.replace(/[.*+?^$()|[\]\\]/g, "\\$&").replace(/\{(\w+)\}/g, (m, n) => { names.push(n); return "([\\s\\S]+?)"; }) + "$");
      return { re, names, to: dict[k] };
    });
  }
  for (const { re, names, to } of list) {
    const m = re.exec(msg);
    if (m) return fill(to, Object.fromEntries(names.map((n, i) => [n, tm(m[i + 1])])));   // as partes variáveis também podem ser mensagens
  }
  return msg;
}

/* Formato de datas e números: segue a região do sistema quando ela é do mesmo idioma (ex.: en-US), senão o padrão do idioma. */
function locale() {
  const nav = String(navigator.language || "");
  const def = (LANG_LIST.find(x => x[0] === CUR) || LANG_LIST[0])[2];
  return nav.toLowerCase().startsWith(CUR + "-") || nav.toLowerCase() === CUR ? nav : def;
}

/* Textos que já estão no HTML: <el data-i18n="frase">, data-i18n-title, data-i18n-ph (placeholder). */
function applyStatic(root) {
  const r = root || document;
  r.querySelectorAll("[data-i18n]").forEach(el => { el.textContent = _t(el.getAttribute("data-i18n")); });
  r.querySelectorAll("[data-i18n-title]").forEach(el => { el.title = _t(el.getAttribute("data-i18n-title")); });
  r.querySelectorAll("[data-i18n-ph]").forEach(el => { el.placeholder = _t(el.getAttribute("data-i18n-ph")); });
}
