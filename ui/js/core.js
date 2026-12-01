"use strict";
/* Base: elementos, armazenamento local, idiomas, rede com os addons e componentes (cartões, fileiras). Os arquivos de ui/js/ são scripts comuns carregados na ordem do index.html: compartilham o escopo global. */
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (s, r = document) => r.querySelector(s);
const view = $("#view");
const esc = s => String(s ?? "").replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
// imagem que não carrega: some (o logo de addon é removido). Fica aqui, e não em onerror="…", porque a CSP não aceita script inline.
document.addEventListener("error", e => {
  const t = e.target;
  if (!t || t.tagName !== "IMG") return;
  if (t.closest(".aicon")) t.remove(); else t.style.visibility = "hidden";
}, true);
const setStatus = t =>$("#status").textContent = t || "";
const CINEMETA = "https://v3-cinemeta.strem.io";

/* ---------- armazenamento local (equivale ao localStorage do Stremio) ---------- */
const store = {
  get(k, d) { try { return JSON.parse(localStorage.getItem(k)) ?? d; } catch { return d; } },
  set(k, v) { localStorage.setItem(k, JSON.stringify(v)); mirrorStore(); },
};
// cópia em arquivo (~/.config/fluxdeck/store.json): sobrevive se o WebView for limpo; ver restoreStore() em main.js
let mirrorTimer = 0;
function mirrorStore() {
  clearTimeout(mirrorTimer);
  mirrorTimer = setTimeout(() => {
    const data = {};
    for (let i = 0; i < localStorage.length; i++) { const k = localStorage.key(i); data[k] = localStorage.getItem(k); }
    invoke("store_save", { data }).catch(() => {});
  }, 1500);
}
let addons = store.get("addons2", []);          // [{url, manifest}]
let library = store.get("library", {});         // id -> item
let history = store.get("searchHistory", []);
let lastStream = store.get("lastStream", {});   // id -> chave do stream
let settings = {};
const saveLib = () => { store.set("library", library); markDirty(); };
const saveAddons = () => { store.set("addons2", addons); markDirty(); };
function removeFromLibrary(id) { delete library[id]; const r = store.get("removed", {}); r[id] = Date.now(); store.set("removed", r); saveLib(); }

/* ---------- idiomas (código ISO 639-2 -> nome e variantes usadas por mpv/OpenSubtitles) ---------- */
const LANGS = [
  ["por", "Português", ["por", "pob", "pt-br", "pt", "pt-pt"]], ["eng", "English", ["eng", "en"]],
  ["spa", "Español", ["spa", "es", "es-la", "lat"]], ["fra", "Français", ["fra", "fre", "fr"]],
  ["deu", "Deutsch", ["deu", "ger", "de"]], ["ita", "Italiano", ["ita", "it"]],
  ["jpn", _k("日本語 (Japonês)"), ["jpn", "ja"]], ["kor", _k("한국어 (Coreano)"), ["kor", "ko"]],
  ["zho", _k("中文 (Chinês)"), ["zho", "chi", "zh", "zh-cn", "zh-tw", "chs", "cht"]], ["rus", _k("Русский (Russo)"), ["rus", "ru"]],
  ["ara", _k("العربية (Árabe)"), ["ara", "ar"]], ["hin", _k("हिन्दी (Hindi)"), ["hin", "hi"]], ["tur", "Türkçe", ["tur", "tr"]],
  ["pol", "Polski", ["pol", "pl"]], ["nld", "Nederlands", ["nld", "dut", "nl"]], ["swe", "Svenska", ["swe", "sv"]],
  ["nor", "Norsk", ["nor", "no", "nob"]], ["dan", "Dansk", ["dan", "da"]], ["fin", "Suomi", ["fin", "fi"]],
  ["ces", "Čeština", ["ces", "cze", "cs"]], ["hun", "Magyar", ["hun", "hu"]], ["ell", _k("Ελληνικά (Grego)"), ["ell", "gre", "el"]],
  ["heb", _k("עברית (Hebraico)"), ["heb", "he"]], ["tha", _k("ไทย (Tailandês)"), ["tha", "th"]], ["vie", "Tiếng Việt", ["vie", "vi"]],
  ["ind", "Bahasa Indonesia", ["ind", "id"]], ["ukr", "Українська", ["ukr", "uk"]], ["ron", "Română", ["ron", "rum", "ro"]],
];
const langAliases = code => (LANGS.find(l => l[0] === code) || [code, code, [code]])[2];

/* ---------- rede ---------- */
const getJSON = async url => JSON.parse(await invoke("fetch_text", { url }));
const base = a => a.url.replace(/\/manifest\.json$/, "").replace(/\/$/, "");
const resName = r => (typeof r === "string" ? r : r.name);

async function loadManifest(url) {
  url = url.trim().replace(/^stremio:\/\//, "https://");
  const manifestUrl = url.endsWith("manifest.json") ? url : url.replace(/\/$/, "") + "/manifest.json";
  const manifest = await getJSON(manifestUrl);
  return { url: manifestUrl.replace(/\/manifest\.json$/, ""), manifest };
}

async function seedAddons() {
  if (addons.length) return;
  setStatus(_t("Importando addons…"));
  let list = [];
  try { list = JSON.parse(await (await fetch("addons.json")).text()); } catch {}
  const loaded = await Promise.all(list.map(a => loadManifest(a.url).catch(() => null)));
  addons = loaded.filter(Boolean);
  saveAddons();
  setStatus("");
}

function supports(a, resource, type, id) {
  const r = (a.manifest.resources || []).find(x => resName(x) === resource);
  if (!r) return false;
  const types = (typeof r === "object" && r.types) || a.manifest.types || [];
  if (type && types.length && !types.includes(type)) return false;
  const prefixes = (typeof r === "object" && r.idPrefixes) || a.manifest.idPrefixes;
  if (id && prefixes && !prefixes.some(p => id.startsWith(p))) return false;
  return true;
}
const extraOf = c => (c.extra || (c.extraSupported || []).map(n => ({ name: n, isRequired: (c.extraRequired || []).includes(n) }))) ;
const catalogs = () => addons.flatMap(a => (a.manifest.catalogs || []).map(c => ({ addon: a, cat: c })));
const needsOnly = (c, names) => extraOf(c).filter(e => e.isRequired).every(e => names.includes(e.name));
const hasExtra = (c, n) => extraOf(c).some(e => e.name === n);

async function fetchCatalog(addon, cat, extra = {}) {
  const ex = Object.entries(extra).filter(([, v]) => v !== "" && v != null).map(([k, v]) => `${k}=${encodeURIComponent(v)}`).join("&");
  const url = `${base(addon)}/catalog/${cat.type}/${encodeURIComponent(cat.id)}${ex ? "/" + ex : ""}.json`;
  return (await getJSON(url)).metas || [];
}

/* ---------- componentes ---------- */
function card(m, opts = {}) {
  const el = document.createElement("div");
  el.className = "card" + (opts.rich ? " rich" : "");
  const url = `#/detail/${m.type}/${encodeURIComponent(m.id)}`;
  if (opts.lib) {
    const year = String(m.year || "").split("–")[0].trim(), rate = m.rating ? `★ ${m.rating}` : "";
    const sub = [year, rate].filter(Boolean).join(" · ");
    const pct = Math.max(0, Math.min(100, Math.round((opts.progress || 0) * 100)));
    el.className = "card rich lib";
    el.innerHTML = `<div class="pw"><img class="poster" loading="lazy" src="${esc(m.poster || "")}" alt="">
        ${opts.seen ? `<span class="seen" title="${esc(opts.seenTitle || _t("Visto"))}">${ICO.eye}${opts.seenCount ? `<b>${opts.seenCount}</b>` : ""}</span>` : ""}
        <button class="qrm" title="${_t("Remover da biblioteca")}">${ICO.x}</button>
        <button class="qplay" title="${_t("Assistir")}">${ICO.play}</button>
        ${pct ? `<div class="pbar"><i style="width:${pct}%"></i></div>` : ""}</div>
      <div class="t" title="${esc(m.name)}">${esc(m.name)}</div><div class="s">${esc(sub) || "&nbsp;"}</div>`;
    $(".qplay", el).onclick = e => { e.stopPropagation(); location.hash = url + "/play"; };
    $(".qrm", el).onclick = e => { e.stopPropagation(); opts.onRemove && opts.onRemove(); };
    el.onclick = () => (location.hash = url);
    return el;
  }
  if (opts.rich) {
    const year = String(m.releaseInfo || m.year || "").split("–")[0].trim(), rate = m.imdbRating ? `★ ${m.imdbRating}` : "";
    const sub = [year, rate].filter(Boolean).join(" · ");
    const inLib = !!library[m.id];
    el.innerHTML = `<div class="pw"><img class="poster" loading="lazy" src="${esc(m.poster || "")}" alt="">
        <button class="qadd ${inLib ? "in" : ""}" title="${inLib ? _t("Remover da biblioteca") : _t("Adicionar à biblioteca")}">${inLib ? ICO.check : ICO.plus}</button>
        <button class="qplay" title="${_t("Assistir")}">${ICO.play}</button></div>
      <div class="t" title="${esc(m.name)}">${esc(m.name)}</div><div class="s">${esc(sub) || "&nbsp;"}</div>`;
    $(".qplay", el).onclick = e => { e.stopPropagation(); location.hash = url + "/play"; };
    $(".qadd", el).onclick = e => {
      e.stopPropagation(); const b = e.currentTarget;
      if (library[m.id]) removeFromLibrary(m.id); else touchLib(m);
      const now = !!library[m.id]; b.classList.toggle("in", now); b.innerHTML = now ? ICO.check : ICO.plus; b.title = now ? _t("Remover da biblioteca") : _t("Adicionar à biblioteca");
    };
    el.onclick = () => (location.hash = url);
    return el;
  }
  const prog = opts.progress ? `<div class="bar"><i style="width:${Math.min(100, opts.progress * 100)}%"></i></div>` : "";
  el.innerHTML = `<img class="poster" loading="lazy" src="${esc(m.poster || "")}" alt="">${prog}
    ${opts.badge ? `<span class="badge">${esc(opts.badge)}</span>` : ""}
    ${opts.onRemove ? `<button class="x" title="${_t("Remover")}">✕</button>` : ""}
    <div class="t" title="${esc(m.name)}">${esc(m.name)}</div>`;
  el.onclick = () => (location.hash = url);
  if (opts.onRemove) $(".x", el).onclick = e => { e.stopPropagation(); opts.onRemove(); };
  return el;
}
const TYPE_PT = { movie: _k("Filmes"), series: _k("Séries"), channel: _k("Canais"), tv: "TV" };
const NAME_PT = { popular: _k("Populares"), featured: _k("Em destaque"), new: _k("Novidades"), top: _k("Top"), trending: _k("Em alta"), "top rated": _k("Mais bem avaliados"), year: _k("Por ano"), imdbrating: _k("Mais bem avaliados") };
function rowTitle(cat) {
  const t = _t(TYPE_PT[cat.type] || cat.type), raw = String(cat.name || cat.id || "").trim(), n = NAME_PT[raw.toLowerCase()] && _t(NAME_PT[raw.toLowerCase()]);
  return n ? `${t} ${n}` : (raw && raw.toLowerCase() !== String(t).toLowerCase() ? `${raw} · ${t}` : t);
}
function rowSection(title, items, cardOpts = () => ({}), chip = "") {
  const sec = document.createElement("div");
  sec.innerHTML = `<div class="rowhead"><h3>${esc(title)}</h3>${chip ? `<span class="chip">${esc(chip)}</span>` : ""}</div><div class="row"></div>`;
  items.forEach(m => $(".row", sec).append(card(m, cardOpts(m))));
  return sec;
}
