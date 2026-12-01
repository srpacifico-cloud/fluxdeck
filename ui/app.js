"use strict";
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (s, r = document) => r.querySelector(s);
const view = $("#view");
const esc = s => String(s ?? "").replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
const setStatus = t => $("#status").textContent = t || "";
const CINEMETA = "https://v3-cinemeta.strem.io";

/* ---------- armazenamento local (equivale ao localStorage do Stremio) ---------- */
const store = {
  get(k, d) { try { return JSON.parse(localStorage.getItem(k)) ?? d; } catch { return d; } },
  set(k, v) { localStorage.setItem(k, JSON.stringify(v)); },
};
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
  ["jpn", "日本語 (Japonês)", ["jpn", "ja"]], ["kor", "한국어 (Coreano)", ["kor", "ko"]],
  ["zho", "中文 (Chinês)", ["zho", "chi", "zh", "zh-cn", "zh-tw", "chs", "cht"]], ["rus", "Русский (Russo)", ["rus", "ru"]],
  ["ara", "العربية (Árabe)", ["ara", "ar"]], ["hin", "हिन्दी (Hindi)", ["hin", "hi"]], ["tur", "Türkçe", ["tur", "tr"]],
  ["pol", "Polski", ["pol", "pl"]], ["nld", "Nederlands", ["nld", "dut", "nl"]], ["swe", "Svenska", ["swe", "sv"]],
  ["nor", "Norsk", ["nor", "no", "nob"]], ["dan", "Dansk", ["dan", "da"]], ["fin", "Suomi", ["fin", "fi"]],
  ["ces", "Čeština", ["ces", "cze", "cs"]], ["hun", "Magyar", ["hun", "hu"]], ["ell", "Ελληνικά (Grego)", ["ell", "gre", "el"]],
  ["heb", "עברית (Hebraico)", ["heb", "he"]], ["tha", "ไทย (Tailandês)", ["tha", "th"]], ["vie", "Tiếng Việt", ["vie", "vi"]],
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
  setStatus("Importando addons…");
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
    el.innerHTML = `<div class="pw"><img class="poster" loading="lazy" src="${esc(m.poster || "")}" alt="" onerror="this.style.visibility='hidden'">
        ${opts.seen ? `<span class="seen" title="${esc(opts.seenTitle || "Visto")}">${ICO.eye}${opts.seenCount ? `<b>${opts.seenCount}</b>` : ""}</span>` : ""}
        <button class="qrm" title="Remover da biblioteca">${ICO.x}</button>
        <button class="qplay" title="Assistir">${ICO.play}</button>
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
    el.innerHTML = `<div class="pw"><img class="poster" loading="lazy" src="${esc(m.poster || "")}" alt="" onerror="this.style.visibility='hidden'">
        <button class="qadd ${inLib ? "in" : ""}" title="${inLib ? "Remover da biblioteca" : "Adicionar à biblioteca"}">${inLib ? ICO.check : ICO.plus}</button>
        <button class="qplay" title="Assistir">${ICO.play}</button></div>
      <div class="t" title="${esc(m.name)}">${esc(m.name)}</div><div class="s">${esc(sub) || "&nbsp;"}</div>`;
    $(".qplay", el).onclick = e => { e.stopPropagation(); location.hash = url + "/play"; };
    $(".qadd", el).onclick = e => {
      e.stopPropagation(); const b = e.currentTarget;
      if (library[m.id]) removeFromLibrary(m.id); else touchLib(m);
      const now = !!library[m.id]; b.classList.toggle("in", now); b.innerHTML = now ? ICO.check : ICO.plus; b.title = now ? "Remover da biblioteca" : "Adicionar à biblioteca";
    };
    el.onclick = () => (location.hash = url);
    return el;
  }
  const prog = opts.progress ? `<div class="bar"><i style="width:${Math.min(100, opts.progress * 100)}%"></i></div>` : "";
  el.innerHTML = `<img class="poster" loading="lazy" src="${esc(m.poster || "")}" alt="" onerror="this.style.visibility='hidden'">${prog}
    ${opts.badge ? `<span class="badge">${esc(opts.badge)}</span>` : ""}
    ${opts.onRemove ? `<button class="x" title="Remover">✕</button>` : ""}
    <div class="t" title="${esc(m.name)}">${esc(m.name)}</div>`;
  el.onclick = () => (location.hash = url);
  if (opts.onRemove) $(".x", el).onclick = e => { e.stopPropagation(); opts.onRemove(); };
  return el;
}
const TYPE_PT = { movie: "Filmes", series: "Séries", channel: "Canais", tv: "TV" };
const NAME_PT = { popular: "Populares", featured: "Em destaque", new: "Novidades", top: "Top", trending: "Em alta", "top rated": "Mais bem avaliados", year: "Por ano", imdbrating: "Mais bem avaliados" };
function rowTitle(cat) {
  const t = TYPE_PT[cat.type] || cat.type, raw = String(cat.name || cat.id || "").trim(), n = NAME_PT[raw.toLowerCase()];
  return n ? `${t} ${n}` : (raw && raw.toLowerCase() !== String(t).toLowerCase() ? `${raw} · ${t}` : t);
}
function rowSection(title, items, cardOpts = () => ({}), chip = "") {
  const sec = document.createElement("div");
  sec.innerHTML = `<div class="rowhead"><h3>${esc(title)}</h3>${chip ? `<span class="chip">${esc(chip)}</span>` : ""}</div><div class="row"></div>`;
  items.forEach(m => $(".row", sec).append(card(m, cardOpts(m))));
  return sec;
}

/* ---------- roteador ---------- */
const routes = {
  board: renderBoard, discover: renderDiscover, library: renderLibrary, calendar: renderCalendar,
  addons: renderAddons, settings: renderSettings, detail: renderDetail, search: renderSearch,
};
let navToken = 0;
async function route() {
  const [, name = "board", ...rest] = location.hash.split("/");
  document.querySelectorAll("#side a").forEach(a => a.classList.toggle("on", a.dataset.r === name));
  const token = ++navToken;
  clearInterval(heroTimer);
  view.innerHTML = "";
  setStatus("");
  try { await (routes[name] || renderBoard)(rest.map(decodeURIComponent), token); }
  catch (e) { setStatus("Erro: " + e); }
}
window.addEventListener("hashchange", route);
$("#back").onclick = () => history_back();
function history_back() { window.history.back(); }

/* ---------- Início (Board) ---------- */
const ICO = {
  play: '<svg class="ic" viewBox="0 0 24 24"><path d="M7 4.5v15a1 1 0 0 0 1.5.86l12-7.5a1 1 0 0 0 0-1.72l-12-7.5A1 1 0 0 0 7 4.5Z"/></svg>',
  info: '<svg class="ic" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="10"/><path d="M12 16v-4M12 8h.01"/></svg>',
  star: '<svg class="ic" viewBox="0 0 24 24"><path d="M12 2.5l2.95 6.1 6.7.9-4.9 4.65 1.2 6.65L12 17.6l-5.95 3.2 1.2-6.65L2.4 9.5l6.7-.9L12 2.5Z"/></svg>',
  eye: '<svg class="ic" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12Z"/><circle cx="12" cy="12" r="3"/></svg>',
  filter: '<svg class="ic" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><polygon points="22 3 2 3 10 12.46 10 19 14 21 14 12.46 22 3"/></svg>',
  x: '<svg class="ic" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M18 6 6 18M6 6l12 12"/></svg>',
  plus: '<svg class="ic" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 5v14M5 12h14"/></svg>',
  check: '<svg class="ic" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M20 6 9 17l-5-5"/></svg>',
  monitor: '<svg class="ic" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round"><rect width="20" height="14" x="2" y="3" rx="2"/><line x1="8" x2="16" y1="21" y2="21"/><line x1="12" x2="12" y1="17" y2="21"/></svg>',
};
let heroTimer = null;
const metaCache = new Map();
async function metaFor(type, id) {
  const k = type + "|" + id; if (metaCache.has(k)) return metaCache.get(k);
  const ma = addons.find(a => supports(a, "meta", type, id)); if (!ma) return null;
  const { meta } = await getJSON(`${base(ma)}/meta/${type}/${encodeURIComponent(id)}.json`);
  metaCache.set(k, meta); return meta;
}

// banner em destaque: carrossel dos primeiros títulos de um catálogo
async function buildHero(slot, metas, token) {
  const picks = metas.filter(m => /^tt\d+$/.test(m.id || "")).slice(0, 6); if (!picks.length) return slot.remove();
  slot.className = "hero hero-slot skel";
  let idx = 0;
  const show = async n => {
    idx = n; const m = picks[n]; let full = null;
    try { full = await metaFor(m.type, m.id); } catch {}
    if (token !== navToken) return;
    const meta = { ...m, ...(full || {}), type: m.type };
    const bg = meta.background || meta.poster || "";
    const year = meta.releaseInfo || meta.year || "", genres = (meta.genres || []).slice(0, 2).join(" · "), runtime = meta.runtime || "";
    const bits = [year, genres, runtime].filter(Boolean).map(esc);
    slot.className = "hero hero-slot";
    slot.innerHTML = `<div class="hero-bg" style="background-image:url('${esc(bg).replace(/'/g, "%27")}')"></div><div class="hero-shade"></div>
      <div class="hero-in"><span class="chip">Em destaque</span>
        ${meta.logo ? `<img class="hero-logo" src="${esc(meta.logo)}" alt="${esc(meta.name)}">` : `<h1>${esc(meta.name)}</h1>`}
        <p class="hero-desc">${esc(meta.description || "")}</p>
        <div class="hero-meta">${meta.imdbRating ? `<span class="rate">${ICO.star}${esc(meta.imdbRating)}</span>` : ""}${bits.join('<span class="sep">•</span>')}</div>
        <div class="hero-act"><button class="primary" id="heroPlay">${ICO.play}Assistir</button><button class="glass" id="heroInfo">${ICO.info}Mais informações</button></div>
      </div>
      <div class="hero-dots">${picks.map((_, i) => `<button class="dot ${i === n ? "on" : ""}" data-i="${i}" aria-label="Destaque ${i + 1}"></button>`).join("")}</div>`;
    const url = `#/detail/${meta.type}/${encodeURIComponent(meta.id)}`;
    $("#heroPlay", slot).onclick = () => (location.hash = url + "/play");
    $("#heroInfo", slot).onclick = () => (location.hash = url);
    slot.querySelectorAll(".dot").forEach(d => d.onclick = () => { clearInterval(heroTimer); show(+d.dataset.i); heroTimer = setInterval(() => show((idx + 1) % picks.length), 10000); });
  };
  await show(0);
  if (picks.length > 1) heroTimer = setInterval(() => { if (!document.hidden) show((idx + 1) % picks.length); }, 10000);
}

function cwCard(i) {
  const el = document.createElement("div"); el.className = "cw";
  const pct = Math.max(0, Math.min(100, Math.round((i._pct || 0) * 100)));
  const left = i.progress?.duration ? Math.max(1, Math.round((i.progress.duration - i.progress.time) / 60)) : 0;
  const sub = [i._badge, left ? `restam ${left} min` : (i.nextVideo ? `próximo: T${i.nextVideo.season}E${i.nextVideo.episode}` : "")].filter(Boolean).join(" · ");
  el.innerHTML = `<div class="cw-thumb"><img loading="lazy" src="${esc(i.poster || "")}" alt="" onerror="this.style.visibility='hidden'"><button class="cw-play" title="Retomar">${ICO.play}</button></div>
    <div class="cw-body"><b title="${esc(i.name)}">${esc(i.name)}</b><span class="mut small">${esc(sub)}</span><div class="cw-bar"><i style="width:${pct}%"></i></div>${pct ? `<span class="cw-pct">${pct}%</span>` : ""}</div>`;
  const url = `#/detail/${i.type}/${encodeURIComponent(i.id)}`;
  el.onclick = () => (location.hash = url);
  $(".cw-play", el).onclick = e => { e.stopPropagation(); location.hash = url + "/play"; };
  return el;
}

async function renderBoard(_, token) {
  view.innerHTML = "";
  const heroSlot = document.createElement("div"); heroSlot.className = "hero hero-slot skel"; view.append(heroSlot);
  let heroStarted = false;
  const cont = continueWatching();
  if (cont.length) {
    const sec = document.createElement("div");
    sec.innerHTML = `<div class="rowhead"><h3>Continuar assistindo</h3></div><div class="cw-row"></div>`;
    cont.forEach(i => $(".cw-row", sec).append(cwCard(i)));
    view.append(sec);
  }
  const rows = catalogs().filter(({ cat }) => needsOnly(cat, ["skip"]) && !hasExtra(cat, "search") || (needsOnly(cat, ["skip"]) && cat.id === "top")).slice(0, 8);
  const slots = rows.map(() => { const d = document.createElement("div"); view.append(d); return d; });
  await Promise.all(rows.map(async ({ addon, cat }, i) => {
    try {
      const metas = (await fetchCatalog(addon, cat)).filter(m => m.id && (m.poster || m.name));
      const placeholder = metas.length <= 1 && !metas[0]?.poster;   // addons sem resultado devolvem 1 item vazio
      if (token !== navToken || !metas.length || placeholder) return;
      slots[i].replaceWith(rowSection(rowTitle(cat), metas.slice(0, 30), () => ({}), addon.manifest.name));
      if (!heroStarted && metas.some(m => /^tt\d+$/.test(m.id || ""))) { heroStarted = true; buildHero(heroSlot, metas, token); }
    } catch {}
  }));
  if (!heroStarted) heroSlot.remove();
  if (!rows.length && !cont.length) view.innerHTML += `<div class="empty">Nenhum catálogo. Instale addons na aba Addons.</div>`;
}
function continueWatching() {
  return Object.values(library)
    .filter(i => i.progress && i.progress.duration && i.progress.time > 5 && !i.progress.watched || (i.type === "series" && i.nextVideo))
    .sort((a, b) => (b.lastWatched || 0) - (a.lastWatched || 0))
    .slice(0, 30)
    .map(i => ({ ...i, _pct: i.progress ? i.progress.time / i.progress.duration : 0, _badge: i.progress?.label || "" }));
}

/* ---------- Descobrir ---------- */
const GENRE_PT = { Action: "Ação", Adventure: "Aventura", Animation: "Animação", Biography: "Biografia", Comedy: "Comédia", Crime: "Crime", Documentary: "Documentário", Drama: "Drama", Family: "Família", Fantasy: "Fantasia", History: "História", Horror: "Terror", Mystery: "Mistério", Romance: "Romance", "Sci-Fi": "Ficção científica", Sport: "Esporte", Thriller: "Suspense", War: "Guerra", Western: "Faroeste", "Reality-TV": "Reality", "Talk-Show": "Talk show", "Game-Show": "Game show", Music: "Música", Musical: "Musical", News: "Notícias" };
const catLabel = cat => { const raw = String(cat.name || cat.id || "").trim(); return NAME_PT[raw.toLowerCase()] || raw; };

async function renderDiscover() {
  const cats = catalogs().filter(({ cat }) => needsOnly(cat, ["genre", "skip"]));
  const types = [...new Set(cats.map(c => c.cat.type))];
  const st = store.get("discover", { type: types[0], idx: 0, genre: "" });
  if (!types.includes(st.type)) st.type = types[0];
  const ofType = cats.filter(c => c.cat.type === st.type);
  if (st.idx >= ofType.length) st.idx = 0;
  const cur = ofType[st.idx];
  const genreExtra = cur && extraOf(cur.cat).find(e => e.name === "genre");
  // rótulos em português; se dois catálogos ficarem com o mesmo nome, acrescenta o addon
  const labels = ofType.map(c => catLabel(c.cat)), dup = l => labels.filter(x => x === l).length > 1;
  const catOpts = ofType.map((c, i) => `<option value="${i}" ${i === st.idx ? "selected" : ""}>${esc(dup(labels[i]) ? `${labels[i]} · ${c.addon.manifest.name}` : labels[i])}</option>`).join("");
  view.innerHTML = `<h2 class="pagetitle">Descobrir</h2>
    <div class="filters">
      <div class="seg" role="tablist">${types.map(t => `<button role="tab" data-t="${esc(t)}" class="${t === st.type ? "on" : ""}">${esc(TYPE_PT[t] || t)}</button>`).join("")}</div>
      <select id="dCat" class="gsel" title="Catálogo">${catOpts}</select>
      ${genreExtra ? `<select id="dGenre" class="gsel" title="Gênero"><option value="">Todos os gêneros</option>${(genreExtra.options || []).map(g => `<option value="${esc(g)}" ${g === st.genre ? "selected" : ""}>${esc(GENRE_PT[g] || g)}</option>`).join("")}</select>` : ""}
    </div>
    <div class="grid disc" id="dGrid"></div><div class="loadmore"><button id="more" class="glass">Carregar mais</button></div>`;
  const save = () => store.set("discover", st);
  view.querySelectorAll(".seg button").forEach(b => b.onclick = () => { st.type = b.dataset.t; st.idx = 0; st.genre = ""; save(); renderDiscover(); });
  $("#dCat").onchange = e => { st.idx = +e.target.value; st.genre = ""; save(); renderDiscover(); };
  if ($("#dGenre")) $("#dGenre").onchange = e => { st.genre = e.target.value; save(); renderDiscover(); };
  if (!cur) { $("#dGrid").innerHTML = `<div class="empty">Nenhum catálogo disponível.</div>`; $("#more").hidden = true; return; }
  let skip = 0, busy = false;
  const load = async () => {
    if (busy) return; busy = true; setStatus("Carregando…");
    try {
      const metas = await fetchCatalog(cur.addon, cur.cat, { genre: st.genre, skip: skip || "" });
      metas.forEach(m => $("#dGrid").append(card(m, { rich: true })));
      skip += metas.length;
      $("#more").hidden = !metas.length;
      if (!skip) $("#dGrid").innerHTML = `<div class="empty">Nada encontrado com esses filtros.</div>`;
    } catch (e) { setStatus("Erro: " + e); }
    busy = false; if (!$("#status").textContent.startsWith("Erro")) setStatus("");
  };
  $("#more").onclick = load;
  // carrega mais sozinho quando o botão aparece na tela
  if ("IntersectionObserver" in window) new IntersectionObserver(es => { if (es.some(e => e.isIntersecting) && skip) load(); }, { root: view, rootMargin: "300px" }).observe($("#more"));
  load();
}

/* ---------- Busca ---------- */
async function renderSearch([q = ""], token) {
  view.innerHTML = `<h2>Resultados para “${esc(q)}”</h2>`;
  history = [q, ...history.filter(h => h !== q)].slice(0, 20); store.set("searchHistory", history);
  const cats = catalogs().filter(({ cat }) => hasExtra(cat, "search") && needsOnly(cat, ["search", "skip"]));
  let found = 0;
  await Promise.all(cats.map(async ({ addon, cat }) => {
    try {
      const metas = await fetchCatalog(addon, cat, { search: q });
      if (token !== navToken || !metas.length) return;
      found += metas.length;
      view.append(rowSection(rowTitle(cat), metas.slice(0, 40), () => ({}), addon.manifest.name));
    } catch {}
  }));
  if (!found) view.innerHTML += `<div class="empty">Nada encontrado.</div>`;
}
$("#q").addEventListener("keydown", e => {
  if (e.key === "Enter" && e.target.value.trim()) location.hash = `#/search/${encodeURIComponent(e.target.value.trim())}`;
});
$("#q").setAttribute("list", "hist");
document.body.insertAdjacentHTML("beforeend", `<datalist id="hist"></datalist>`);
$("#q").addEventListener("focus", () => $("#hist").innerHTML = history.map(h => `<option value="${esc(h)}">`).join(""));

/* ---------- Biblioteca ---------- */
const SORTS = { recent: "Assistidos recentemente", added: "Adicionados recentemente", name: "Nome (A–Z)", rating: "Melhor avaliados" };
let libMenuOpen = false;
function renderLibrary() {
  const st = store.get("libView", { type: "", sort: "recent" });
  if (!SORTS[st.sort]) st.sort = "recent";
  const all = Object.values(library);
  const sorters = {
    recent: (a, b) => (b.lastWatched || b.added || 0) - (a.lastWatched || a.added || 0),
    added: (a, b) => (b.added || 0) - (a.added || 0),
    name: (a, b) => a.name.localeCompare(b.name),
    rating: (a, b) => (parseFloat(b.rating) || 0) - (parseFloat(a.rating) || 0),
  };
  const types = ["movie", "series", ...new Set(all.map(i => i.type).filter(t => t !== "movie" && t !== "series"))];
  const items = all.filter(i => !st.type || i.type === st.type).sort(sorters[st.sort]);
  view.innerHTML = `<div class="libbar">
      <div class="libtitle"><h2>Biblioteca</h2><span class="chip">${items.length} ${items.length === 1 ? "item" : "itens"}</span></div>
      <div class="libctl">
        <div class="seg" role="tablist"><button data-t="" class="${st.type ? "" : "on"}">Todos</button>${types.map(t => `<button data-t="${esc(t)}" class="${st.type === t ? "on" : ""}">${esc(TYPE_PT[t] || t)}</button>`).join("")}</div>
        <div class="menuwrap"><button id="libSort" class="iconbtn2" title="Ordenar: ${esc(SORTS[st.sort])}">${ICO.filter}</button>
          <div id="libMenu" class="gmenu" hidden>${Object.entries(SORTS).map(([k, v]) => `<button data-k="${k}" class="${st.sort === k ? "sel" : ""}"><span>${esc(v)}</span>${st.sort === k ? ICO.check : ""}</button>`).join("")}</div></div>
      </div></div>
    <div class="grid lib" id="lGrid"></div>`;
  const save = () => { store.set("libView", st); renderLibrary(); };
  view.querySelectorAll(".libbar .seg button").forEach(b => b.onclick = () => { st.type = b.dataset.t; save(); });
  const menu = $("#libMenu");
  $("#libSort").onclick = e => { e.stopPropagation(); menu.hidden = !menu.hidden; };
  menu.querySelectorAll("button").forEach(b => b.onclick = () => { st.sort = b.dataset.k; save(); });
  if (!items.length) { $("#lGrid").outerHTML = `<div class="empty">${all.length ? "Nada neste filtro." : "Sua biblioteca está vazia. Use o <b>+</b> nos cartões do Descobrir ou “Adicionar à biblioteca” na página do título."}</div>`; return; }
  items.forEach(i => {
    const watchedN = Object.values(i.watched || {}).filter(Boolean).length;
    const done = i.type === "movie" ? !!i.watched?.[i.id] : false;
    $("#lGrid").append(card(i, {
      lib: true, progress: i.progress?.duration ? i.progress.time / i.progress.duration : 0,
      seen: i.type === "movie" ? done : watchedN > 0, seenCount: i.type === "movie" ? 0 : watchedN, seenTitle: i.type === "movie" ? "Visto" : `${watchedN} episódio(s) vistos`,
      onRemove: () => { removeFromLibrary(i.id); renderLibrary(); },
    }));
  });
  fillInfo().then(changed => { if (changed && location.hash.startsWith("#/library")) renderLibrary(); });
}
document.addEventListener("click", () => { const m = document.getElementById("libMenu"); if (m && !m.hidden) m.hidden = true; });

// itens vindos do Trakt/antigos não têm ano e nota: busca no Cinemeta (6 por vez)
let fillingInfo = false;
async function fillInfo() {
  if (fillingInfo) return false; fillingInfo = true; let changed = false;
  try {
    const todo = Object.values(library).filter(i => (!i.year || !i.rating) && /^tt\d+$/.test(i.id) && !i._infoTried);
    for (let k = 0; k < todo.length; k += 6) {
      await Promise.all(todo.slice(k, k + 6).map(async it => {
        it._infoTried = true;
        try {
          const m = await metaFor(it.type, it.id);
          if (m?.releaseInfo || m?.year) { library[it.id].year = String(m.releaseInfo || m.year); changed = true; }
          if (m?.imdbRating) { library[it.id].rating = String(m.imdbRating); changed = true; }
        } catch {}
      }));
    }
    if (changed) store.set("library", library);
  } finally { fillingInfo = false; }
  return changed;
}

function touchLib(meta, patch = {}) {
  const cur = library[meta.id] || { id: meta.id, type: meta.type, name: meta.name, poster: meta.poster, added: Date.now(), watched: {} };
  const yr = meta.releaseInfo || meta.year, rt = meta.imdbRating || meta.rating;
  if (yr && !cur.year) cur.year = String(yr);
  if (rt && !cur.rating) cur.rating = String(rt);
  library[meta.id] = Object.assign(cur, patch);
  const rm = store.get("removed", {}); if (rm[meta.id]) { delete rm[meta.id]; store.set("removed", rm); }
  saveLib();
  return library[meta.id];
}

/* ---------- Calendário ---------- */
const ICO_CAL = '<svg class="ic" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="4" width="18" height="18" rx="2"/><path d="M16 2v4M8 2v4M3 10h18"/><path d="M8 14h.01M12 14h.01M16 14h.01M8 18h.01M12 18h.01"/></svg>';
const ICO_LIST = '<svg class="ic" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M8 6h13M8 12h13M8 18h13M3 6h.01M3 12h.01M3 18h.01"/></svg>';
const ICO_GRID = '<svg class="ic" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="14" y="14" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/></svg>';

async function renderCalendar() {
  const st = store.get("calView", { mode: "list" });
  view.innerHTML = `<div class="calhead">
      <div><h2 class="pagetitle" style="margin:0 0 4px">Calendário</h2><div class="subtitle">Próximos episódios das séries da sua biblioteca</div></div>
      <div class="seg" role="tablist"><button data-m="list" class="${st.mode === "list" ? "on" : ""}">${ICO_LIST}Lista</button><button data-m="grid" class="${st.mode === "grid" ? "on" : ""}">${ICO_GRID}Grade</button></div>
    </div><div id="calBody"></div>`;
  view.querySelectorAll(".calhead .seg button").forEach(b => b.onclick = () => { st.mode = b.dataset.m; store.set("calView", st); renderCalendar(); });
  const body = $("#calBody");
  const empty = (title, text) => {
    body.innerHTML = `<div class="emptycard"><div class="emptyic">${ICO_CAL}</div><h3>${esc(title)}</h3><p>${esc(text)}</p>
      <div class="emptyact"><button class="glass" id="goDisc">Ir para Descobrir</button><button class="glass" id="goLib">Abrir Biblioteca</button></div></div>`;
    $("#goDisc").onclick = () => (location.hash = "#/discover"); $("#goLib").onclick = () => (location.hash = "#/library");
  };
  const series = Object.values(library).filter(i => i.type === "series");
  if (!series.length) return empty("Sua biblioteca ainda não tem séries", "Adicione séries à biblioteca para acompanhar aqui as datas dos próximos episódios.");
  body.innerHTML = `<div class="cal-skel"></div><div class="cal-skel"></div><div class="cal-skel"></div>`;
  const metaAddon = addons.find(a => supports(a, "meta", "series", series[0].id)) || addons[0];
  const evs = [];
  await Promise.all(series.map(async s => {
    try {
      const a = addons.find(a => supports(a, "meta", "series", s.id)) || metaAddon;
      const { meta } = await getJSON(`${base(a)}/meta/series/${encodeURIComponent(s.id)}.json`);
      (meta.videos || []).forEach(v => { if (v.released && v.season > 0) evs.push({ date: new Date(v.released), s, v }); });
    } catch {}
  }));
  if (!location.hash.startsWith("#/calendar")) return;
  const dayStart = d => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
  const today = dayStart(new Date());
  const diff = e => Math.round((dayStart(e.date) - today) / 864e5);
  const inRange = evs.filter(e => diff(e) >= -7 && diff(e) <= 60).sort((a, b) => a.date - b.date);
  if (!inRange.length) return empty("Nenhum lançamento nos próximos 60 dias", "Quando uma série da sua biblioteca tiver episódio novo marcado, ele aparece aqui.");
  const groups = [
    ["Hoje", e => diff(e) === 0], ["Esta semana", e => diff(e) >= 1 && diff(e) <= 7],
    ["Próximos dias", e => diff(e) > 7], ["Lançados recentemente", e => diff(e) < 0],
  ];
  const when = e => { const d = diff(e); return d === 0 ? "Hoje" : d === 1 ? "Amanhã" : d === -1 ? "Ontem" : (x => x.charAt(0).toUpperCase() + x.slice(1))(e.date.toLocaleDateString("pt-BR", { weekday: "short", day: "numeric", month: "short" }).replace(/\./g, "")); };
  body.innerHTML = "";
  for (const [title, test] of groups) {
    const list = inRange.filter(test); if (!list.length) continue;
    const sec = document.createElement("section"); sec.className = "cal-group";
    sec.innerHTML = `<div class="rowhead"><h3>${esc(title)}</h3><span class="chip">${list.length}</span></div><div class="${st.mode === "grid" ? "cal-grid" : "cal-list"}"></div>`;
    list.forEach(e => {
      const n = e.v.episode ?? e.v.number, el = document.createElement("div"); el.className = "ev";
      const img = e.v.thumbnail || e.s.poster || "";
      el.innerHTML = `<div class="ev-img"><img loading="lazy" src="${esc(img)}" alt="" onerror="this.style.visibility='hidden'"><span class="ev-when${diff(e) === 0 ? " today" : ""}">${esc(when(e))}</span></div>
        <div class="ev-body"><div class="ev-series">${esc(e.s.name)}</div><div class="ev-sub"><span class="ep-badge">S${e.v.season}E${n}</span><span class="ev-title">${esc(e.v.title || e.v.name || "")}</span></div>
        <div class="ev-date">${esc(e.date.toLocaleDateString("pt-BR", { day: "numeric", month: "long", year: "numeric" }))}</div></div>`;
      el.onclick = () => (location.hash = `#/detail/series/${encodeURIComponent(e.s.id)}`);
      $(sec.querySelector(".cal-list, .cal-grid") ? ".cal-list, .cal-grid" : "div", sec).append(el);
    });
    body.append(sec);
  }
}

/* ---------- Detalhe ---------- */
async function renderDetail([type, id, flag], token) {
  setStatus("Carregando…");
  const ma = addons.find(a => supports(a, "meta", type, id));
  let meta = null;
  if (ma) { try { meta = (await getJSON(`${base(ma)}/meta/${type}/${encodeURIComponent(id)}.json`)).meta; } catch {} }
  if (!meta) meta = library[id] || { id, type, name: id };
  if (token !== navToken) return;
  setStatus("");
  meta.type = meta.type || type;
  const inLib = !!library[meta.id];
  const trailer = (meta.trailerStreams || [])[0]?.ytId || (meta.trailers || [])[0]?.source;
  view.innerHTML = `<div class="detail"><div class="bg" style="background-image:url('${esc(meta.background || "")}')"></div><div class="in">
    <img class="big" src="${esc(meta.poster || "")}" alt="">
    <div>
      ${meta.logo ? `<img class="logo" src="${esc(meta.logo)}" alt="${esc(meta.name)}">` : `<h2 style="font-size:28px">${esc(meta.name)}</h2>`}
      <div class="meta">${[meta.releaseInfo || meta.year, meta.runtime, meta.imdbRating && `★ ${meta.imdbRating}`, meta.released && new Date(meta.released).toLocaleDateString("pt-BR")].filter(Boolean).map(esc).join(" · ")}</div>
      <div>${(meta.genres || []).map(g => `<span class="chip">${esc(g)}</span> `).join("")}</div>
      <p>${esc(settings.hideSpoilers && type === "series" && !Object.keys(library[meta.id]?.watched || {}).length ? "Sinopse oculta (esconder spoilers)." : (meta.description || ""))}</p>
      ${meta.cast?.length ? `<div class="small mut">Elenco: ${esc(meta.cast.slice(0, 8).join(", "))}</div>` : ""}
      ${meta.director?.length ? `<div class="small mut">Direção: ${esc([].concat(meta.director).join(", "))}</div>` : ""}
      <div class="actions">
        <button class="primary" id="autoPlay">▶ Reproduzir</button>
        <button id="libBtn">${inLib ? "✓ Na biblioteca" : "＋ Adicionar à biblioteca"}</button>
        ${trailer ? `<button id="trailerBtn">🎬 Trailer</button>` : ""}
        ${type === "movie" ? `<button id="watchedBtn">${library[meta.id]?.watched?.[meta.id] ? "Marcar como não visto" : "Marcar como visto"}</button>` : ""}
      </div>
    </div></div></div>
    <div id="epSec"></div><div id="streamSec"><h3>Streams</h3><div id="streamTabs"></div><div class="streams" id="streams"><div class="mut">Procurando streams…</div></div></div>`;
  if (type === "series") $("#streamSec").hidden = true;   // em séries os streams abrem ao clicar no episódio
  $("#libBtn").onclick = () => { if (library[meta.id]) removeFromLibrary(meta.id); else touchLib(meta); saveLib(); renderDetail([type, id], navToken); };
  if (trailer) $("#trailerBtn").onclick = () => invoke("play", { url: `https://www.youtube.com/watch?v=${trailer}`, title: `${meta.name} — trailer`, start: 0, subtitles: [], key: "" });
  if ($("#watchedBtn")) $("#watchedBtn").onclick = () => { const it = touchLib(meta); it.watched[meta.id] = !it.watched[meta.id]; saveLib(); renderDetail([type, id], navToken); };

  let videoId = meta.id, season = null, episode = null, title = meta.name;
  if (type === "series" && (meta.videos || []).length) {
    const vids = meta.videos.filter(v => v.season != null).sort((a, b) => a.season - b.season || (a.episode ?? a.number) - (b.episode ?? b.number));
    const seasons = [...new Set(vids.map(v => v.season))];
    const lib = library[meta.id];
    let selSeason = lib?.nextVideo?.season ?? seasons.find(s => s > 0) ?? seasons[0];
    const drawEps = () => {
      const sec = $("#epSec");
      sec.innerHTML = `<h3>Episódios</h3><div class="tabs">${seasons.map(s => `<button data-s="${s}" class="${s === selSeason ? "on" : ""}">${s === 0 ? "Especiais" : "Temporada " + s}</button>`).join("")}
        <button id="markSeason" class="ghost">✓ Marcar temporada como vista</button></div><div class="eps"></div>`;
      sec.querySelectorAll(".tabs button[data-s]").forEach(b => b.onclick = () => { selSeason = +b.dataset.s; drawEps(); });
      $("#markSeason").onclick = () => { const it = touchLib(meta); vids.filter(v => v.season === selSeason).forEach(v => it.watched[v.id] = true); saveLib(); drawEps(); };
      vids.filter(v => v.season === selSeason).forEach(v => {
        const n = v.episode ?? v.number;
        const done = !!library[meta.id]?.watched?.[v.id];
        const el = document.createElement("div");
        el.className = "ep" + (done ? " done" : "") + (v.id === videoId ? " sel" : "");
        const spoil = settings.hideSpoilers && !done;
        el.innerHTML = `<span class="n">${n}</span><img class="${spoil ? "blur" : ""}" loading="lazy" src="${esc(v.thumbnail || "")}" alt="" onerror="this.style.visibility='hidden'"><div class="tt"><b>${esc(spoil ? "Episódio " + n : (v.title || v.name || "Episódio " + n))}</b><span class="mut small">${v.released ? new Date(v.released).toLocaleDateString("pt-BR") : ""}</span></div><button class="ghost" title="Marcar visto/não visto">${done ? "✓" : "○"}</button>`;
        $("button", el).onclick = e => { e.stopPropagation(); const it = touchLib(meta); it.watched[v.id] = !it.watched[v.id]; saveLib(); drawEps(); };
        el.onclick = () => { videoId = v.id; season = v.season; episode = n; title = `${meta.name} T${v.season}E${n}`; drawEps(); openStreamsDialog(meta, { id: v.id, season: v.season, episode: n, title: v.title || v.name || "" }); };
        $(".eps", sec).append(el);
      });
    };
    const cur = lib?.nextVideo ? vids.find(v => v.id === lib.nextVideo.id) : vids.find(v => v.season === selSeason);
    if (cur) { videoId = cur.id; season = cur.season; episode = cur.episode ?? cur.number; title = `${meta.name} T${season}E${episode}`; }
    drawEps();
  }

  let currentStreams = [];
  async function loadStreams() {
    const box = $("#streams"); box.innerHTML = `<div class="mut">Procurando streams…</div>`;
    const sas = addons.filter(a => supports(a, "stream", type, videoId));
    if (!sas.length) { box.innerHTML = `<div class="mut">Nenhum addon de stream instalado.</div>`; return; }
    const res = await Promise.all(sas.map(async a => {
      try { return ((await getJSON(`${base(a)}/stream/${type}/${encodeURIComponent(videoId)}.json`)).streams || []).map(s => ({ ...s, _addon: a.manifest.name })); } catch { return []; }
    }));
    if (token !== navToken) return;
    currentStreams = res.flat().filter(s => s.infoHash || s.url || (s.externalUrl || "").startsWith("magnet:"));
    drawStreams();
  }
  function seeds(s) { const m = /👤\s*(\d+)/.exec(s.title || s.description || ""); return m ? +m[1] : 0; }
  function drawStreams() {
    const box = $("#streams");
    if (!currentStreams.length) { box.innerHTML = `<div class="mut">Nenhum stream encontrado.</div>`; return; }
    const addonsInRes = [...new Set(currentStreams.map(s => s._addon))];
    const sel = drawStreams.sel || "";
    $("#streamTabs").innerHTML = `<div class="tabs"><button data-a="" class="${sel ? "" : "on"}">Todos</button>${addonsInRes.map(a => `<button data-a="${esc(a)}" class="${sel === a ? "on" : ""}">${esc(a)}</button>`).join("")}</div>`;
    $("#streamTabs").querySelectorAll("button").forEach(b => b.onclick = () => { drawStreams.sel = b.dataset.a; drawStreams(); });
    box.innerHTML = "";
    currentStreams.filter(s => !sel || s._addon === sel).sort((a, b) => seeds(b) - seeds(a)).slice(0, 60).forEach(s => {
      const key = s.infoHash || s.url;
      const b = document.createElement("button");
      b.className = lastStream[videoId] === key ? "last" : "";
      b.textContent = `[${s._addon}] ${(s.name || "").replace(/\n/g, " ")}\n${(s.title || s.description || s.infoHash || s.url || "").trim()}`;
      b.onclick = () => startPlayback({ meta, videoId, season, episode, title, stream: s });
      box.append(b);
    });
  }
  $("#autoPlay").onclick = async () => {
    if (!currentStreams.length) await loadStreams();
    const best = [...currentStreams].sort((a, b) => seeds(b) - seeds(a))[0];
    if (best) startPlayback({ meta, videoId, season, episode, title, stream: best }); else setStatus("Nenhum stream disponível.");
  };
  if (type !== "series" || videoId !== meta.id) loadStreams();
  if (flag === "play") setTimeout(() => $("#autoPlay")?.click(), 500);
}

/* ---------- Reprodução ---------- */

/* ---------- painel de streams de um episódio ---------- */
let sdToken = 0;
async function openStreamsDialog(meta, v) {
  const token = ++sdToken, title = `${meta.name} T${v.season}E${v.episode}`;
  $("#dlgBody").innerHTML = `<div class="row" style="overflow:visible;gap:10px;align-items:center"><h3 style="margin:0;flex:1">T${v.season}E${v.episode}${v.title ? " — " + esc(v.title) : ""}</h3><button id="sdX">✕</button></div>
    <div class="actions" style="margin:0"><button class="primary" id="sdAuto" disabled>▶ Reproduzir automaticamente</button></div>
    <div id="sdTabs" class="tabs"></div><div class="streams" id="sdList"><div class="mut">Procurando streams…</div></div>`;
  $("#dlg").showModal(); $("#sdX").onclick = () => $("#dlg").close();
  const list = (await fetchStreamsFor(meta.type, v.id)).sort((a, b) => seedsOf(b) - seedsOf(a));
  if (token !== sdToken || !$("#dlg").open) return;
  const play = s => { $("#dlg").close(); startPlayback({ meta, videoId: v.id, season: v.season, episode: v.episode, title, stream: s }); };
  if (!list.length) { $("#sdList").innerHTML = `<div class="mut">Nenhum stream encontrado para este episódio.</div>`; return; }
  $("#sdAuto").disabled = false; $("#sdAuto").onclick = () => play(list[0]);
  let sel = "";
  const draw = () => {
    const addonsIn = [...new Set(list.map(s => s._addon))];
    $("#sdTabs").innerHTML = `<button data-a="" class="${sel ? "" : "on"}">Todos</button>${addonsIn.map(a => `<button data-a="${esc(a)}" class="${sel === a ? "on" : ""}">${esc(a)}</button>`).join("")}`;
    $("#sdTabs").querySelectorAll("button").forEach(b => b.onclick = () => { sel = b.dataset.a; draw(); });
    const box = $("#sdList"); box.innerHTML = "";
    list.filter(s => !sel || s._addon === sel).slice(0, 80).forEach(s => {
      const b = document.createElement("button"), key = s.infoHash || s.url;
      b.className = lastStream[v.id] === key ? "last" : "";
      b.textContent = `[${s._addon}] ${(s.name || "").replace(/\n/g, " ")}\n${(s.title || s.description || s.infoHash || s.url || "").trim()}`;
      b.onclick = () => play(s); box.append(b);
    });
  };
  draw();
}

/* ---------- tela de espera enquanto o vídeo carrega ---------- */
let playRun = 0, splashOn = false, waitTimer = null;
function showSplash(meta, title) {
  splashOn = true;
  const sp = $("#splash"); sp.hidden = false; sp.classList.remove("out");
  $("#splash-bg").style.backgroundImage = (meta.background || meta.poster) ? `url("${String(meta.background || meta.poster).replace(/"/g, "%22")}")` : "none";
  const logo = $("#splash-logo"), t = $("#splash-title");
  if (meta.logo) { logo.src = meta.logo; logo.hidden = false; t.hidden = true; } else { logo.hidden = true; t.hidden = false; t.textContent = meta.name || title; }
  $("#splash-sub").textContent = title && meta.name && title.startsWith(meta.name) ? title.slice(meta.name.length).trim() : "";
  setSplash("Procurando peers…", "");
}
const setSplash = (status, stats) => { $("#splash-status").textContent = status; $("#splash-stats").textContent = stats || ""; };
function hideSplash() {
  clearInterval(waitTimer);
  if (!splashOn) return; splashOn = false;
  const sp = $("#splash"); sp.classList.add("out"); setTimeout(() => { if (!splashOn) sp.hidden = true; }, 380);
}
let pendingTorrent = null;
async function cancelPlayback() {
  playRun++; hideSplash();
  if (typeof P !== "undefined" && P.open) { await exitPlayer(); return; }
  if (pendingTorrent != null) { invoke("stop_torrent", { id: pendingTorrent, deleteFiles: !!settings.deleteAfterPlay }).catch(() => {}); pendingTorrent = null; }
  active = null; $("#player-bar").hidden = true; setStatus("Cancelado.");
}
$("#splash-cancel").onclick = cancelPlayback;
document.addEventListener("keydown", e => { if (splashOn && e.key === "Escape") { e.preventDefault(); e.stopImmediatePropagation(); cancelPlayback(); } }, true);

async function fetchStreamsFor(type, videoId) {
  const sas = addons.filter(a => supports(a, "stream", type, videoId));
  const res = await Promise.all(sas.map(async a => { try { return ((await getJSON(`${base(a)}/stream/${type}/${encodeURIComponent(videoId)}.json`)).streams || []).map(s => ({ ...s, _addon: a.manifest.name })); } catch { return []; } }));
  return res.flat().filter(s => s.infoHash || s.url || (s.externalUrl || "").startsWith("magnet:"));
}
const seedsOf = s => { const m = /👤\s*(\d+)/.exec(s.title || s.description || ""); return m ? +m[1] : 0; };
async function playEpisodeById(meta, v) {
  setStatus(`Procurando streams de T${v.season}E${v.episode}…`);
  const list = await fetchStreamsFor(meta.type, v.id);
  // prefere o mesmo addon/qualidade do episódio anterior, senão o de mais seeds
  const prevKey = Object.values(lastStream).slice(-1)[0];
  const best = [...list].sort((a, b) => seedsOf(b) - seedsOf(a))[0];
  if (!best) { setStatus("Nenhum stream encontrado para o próximo episódio."); location.hash = `#/detail/series/${encodeURIComponent(meta.id)}`; return; }
  setStatus("");
  startPlayback({ meta, videoId: v.id, season: v.season, episode: v.episode, title: `${meta.name} T${v.season}E${v.episode}`, stream: best });
}

const magnetOf = s => s.infoHash
  ? `magnet:?xt=urn:btih:${s.infoHash}` + (s.sources || []).filter(x => x.startsWith("tracker:")).map(x => "&tr=" + encodeURIComponent(x.slice(8))).join("")
  : (s.externalUrl || s.url);
let active = null; // reprodução atual
let statsTimer = null;

async function fetchSubs(type, videoId) {
  const lang = settings.subtitleLang;
  if (!lang || lang === "off") return [];
  const want = langAliases(lang);
  const sas = addons.filter(a => supports(a, "subtitles", type, videoId));
  const res = await Promise.all(sas.map(a => getJSON(`${base(a)}/subtitles/${type}/${encodeURIComponent(videoId)}.json`).then(j => j.subtitles || []).catch(() => [])));
  const all = res.flat().filter(s => s.url && want.includes((s.lang || "").toLowerCase()));
  return all.slice(0, 3).map(s => s.url);
}

async function startPlayback({ meta, videoId, season, episode, title, stream }) {
  if (active || splashOn) { setStatus("Já existe uma reprodução em andamento."); return; }
  const run = ++playRun, aborted = () => run !== playRun;
  showSplash(meta, title);
  // antes de o torrent existir no app: mostra metadados/peers de qualquer torrent em andamento
  clearInterval(waitTimer);
  waitTimer = setInterval(async () => {
    try {
      const l = await invoke("list_torrents"), t = l[l.length - 1];
      if (t) setSplash(t.totalBytes ? "Preparando o vídeo…" : "Buscando metadados do torrent…", `${t.peers ?? 0} peers conectados`);
    } catch {}
  }, 900);
  const bar = $("#player-bar"); bar.hidden = false;
  $("#pb-title").textContent = title; $("#pb-stats").textContent = "Conectando aos peers…"; $("#pb-next").hidden = true;
  try {
    const it = touchLib(meta);
    lastStream[videoId] = stream.infoHash || stream.url; store.set("lastStream", lastStream);
    let url, torrentId = null, pInfo = null;
    const headers = Object.entries(stream.behaviorHints?.proxyHeaders?.request || stream.behaviorHints?.headers || {}).map(([k, v]) => `${k}: ${v}`);
    if (stream.url && !stream.infoHash && !stream.url.startsWith("magnet:")) url = stream.url;
    else {
      const p = await invoke("prepare_stream", { magnet: magnetOf(stream), fileIdx: stream.fileIdx ?? null, season, episode });
      url = p.url; torrentId = p.torrentId; pInfo = p; pendingTorrent = p.torrentId;
      if (aborted()) { invoke("stop_torrent", { id: p.torrentId, deleteFiles: !!settings.deleteAfterPlay }).catch(() => {}); pendingTorrent = null; return; }
      clearInterval(waitTimer); setSplash("Baixando o início do vídeo…", "");
    }
    if (aborted()) return;
    const subs = await fetchSubs(meta.type, videoId).catch(() => []);
    const prev = it.progress && it.progress.videoId === videoId && !it.watched?.[videoId] ? it.progress.time : 0;
    active = { meta, videoId, season, episode, title, torrentId, key: `${meta.id}|${videoId}` };
    if (castTarget && torrentId != null) {
      $("#pb-stats").textContent = `Transmitindo para ${castTarget.name}…`;
      await invoke("cast_start", { device: castTarget, torrentId, fileIdx: pInfo.fileIdx, name: pInfo.name, title });
      active.cast = true; castState = { time: 0, duration: 0, paused: false };
      $("#pb-cast").hidden = false;
      if (prev > 5) setTimeout(() => invoke("cast_control", { action: "seek", value: prev }).catch(() => {}), 4000);
      pollCast(); hideSplash();
    } else {
      if (castTarget) setStatus("Transmissão só funciona com torrents; abrindo neste computador.");
      if (settings.playerMode !== "external" && await embeddedReady()) {
        active.embedded = true;
        const vids = (meta.videos || []).filter(v => v.season > 0).sort((a, b) => a.season - b.season || (a.episode ?? a.number) - (b.episode ?? b.number));
        const i = vids.findIndex(v => v.id === videoId), mk = v => v && { id: v.id, season: v.season, episode: v.episode ?? v.number };
        await openEmbedded({ url, title, start: prev, subs: [], headers, key: active.key, ctx: { meta, videoId, season, episode, prevVideo: i > 0 ? mk(vids[i - 1]) : null, nextVideo: i >= 0 ? mk(vids[i + 1]) : null } });
      } else { await invoke("play", { url, title, start: prev, subtitles: subs, key: active.key, headers }); hideSplash(); }
    }
    pendingTorrent = null;
    scrobble("start", active, prev, it.progress?.duration || 0);
    clearInterval(statsTimer);
    statsTimer = setInterval(async () => {
      if (torrentId == null) return;
      try {
        const s = await invoke("torrent_stats", { id: torrentId });
        const pct = s.totalBytes ? (s.progressBytes / s.totalBytes * 100).toFixed(1) : "0";
        const txt = `⬇ ${s.downMiBs.toFixed(1)} MiB/s · ⬆ ${s.upMiBs.toFixed(1)} MiB/s · ${s.peers ?? 0} peers · ${pct}% de ${(s.totalBytes / 1048576).toFixed(0)} MiB`;
        $("#pb-stats").textContent = txt; $("#vp-net").textContent = txt;
        if (splashOn) setSplash(s.progressBytes ? "Baixando o início do vídeo…" : "Conectando aos peers…", txt);
      } catch {}
    }, 1000);
  } catch (e) { hideSplash(); setStatus("Erro: " + e); bar.hidden = true; active = null; }
}

const handlers = {};
const on = (n, fn) => { handlers[n] = fn; return listen(n, ({ payload }) => fn(payload)); };
on("player-progress", payload => {
  if (!active || payload.key !== active.key) return;
  touchLib(active.meta, { lastWatched: Date.now(), progress: { videoId: active.videoId, time: payload.time, duration: payload.duration, label: active.season != null ? `T${active.season}E${active.episode}` : "" } });
  // aviso de próximo episódio (binge)
  const left = payload.duration - payload.time;
  if (settings.bingeWatching && active.season != null && left < (settings.nextEpisodeSecs || 35)) {
    $("#pb-next").hidden = false; $("#pb-next").textContent = `Próximo episódio em ${Math.round(left)}s`;
  }
});
on("player-closed", async payload => {
  hideSplash(); clearInterval(statsTimer); clearInterval(castTimer);
  const a = active; active = null; $("#pb-cast").hidden = true;
  $("#player-bar").hidden = true;
  if (!a || payload.key !== a.key) return;
  scrobble("stop", a, payload.ended ? payload.duration : payload.time, payload.duration);
  const it = touchLib(a.meta, { lastWatched: Date.now() });
  if (payload.ended) {
    it.watched[a.videoId] = true; it.progress = null;
    if (a.season != null) {
      try {
        const ma = addons.find(x => supports(x, "meta", "series", a.meta.id));
        const { meta } = await getJSON(`${base(ma)}/meta/series/${encodeURIComponent(a.meta.id)}.json`);
        const vids = (meta.videos || []).filter(v => v.season > 0).sort((x, y) => x.season - y.season || (x.episode ?? x.number) - (y.episode ?? y.number));
        const i = vids.findIndex(v => v.id === a.videoId);
        const next = vids[i + 1];
        it.nextVideo = next ? { id: next.id, season: next.season, episode: next.episode ?? next.number } : null;
        saveLib();
        if (next && settings.bingeWatching) {
          const nv = { id: next.id, season: next.season, episode: next.episode ?? next.number };
          if (a.embedded && !P.nextDismissed) { setStatus(`Abrindo o próximo episódio: T${nv.season}E${nv.episode}…`); playEpisodeById(a.meta, nv); }
          else { setStatus(`Próximo episódio: T${nv.season}E${nv.episode}`); location.hash = `#/detail/series/${encodeURIComponent(a.meta.id)}`; }
        }
      } catch {}
    }
  }
  saveLib();
  if (a.torrentId != null && settings.deleteAfterPlay) invoke("stop_torrent", { id: a.torrentId, deleteFiles: true }).catch(() => {});
  if (location.hash.startsWith("#/library") || location.hash.startsWith("#/board") || location.hash === "") route();
});
on("player-error", payload => {
  hideSplash(); setStatus("Erro no player: " + payload); $("#player-bar").hidden = true; active = null; });


/* ---------- Transmitir (Chromecast / DLNA) ---------- */
let castTarget = null, castState = null, castTimer = null;
const castLabel = () => { $("#castBtn").innerHTML = `${ICO.monitor}<span>${esc(castTarget ? castTarget.name : "Este computador")}</span>`; };
$("#castBtn").onclick = async () => {
  $("#dlgBody").innerHTML = `<h3 style="margin:0">Reproduzir em…</h3><div id="devs" class="mut">Procurando aparelhos na rede (3s)…</div><div class="row" style="overflow:visible"><button id="devX">Fechar</button></div>`;
  $("#dlg").showModal(); $("#devX").onclick = () => $("#dlg").close();
  let devs = [];
  try { devs = await invoke("cast_discover"); } catch (e) { $("#devs").textContent = "Erro: " + e; return; }
  const box = $("#devs"); box.className = ""; box.innerHTML = "";
  const add = (label, sub, dev) => {
    const b = document.createElement("button");
    b.style.cssText = "display:block;width:100%;text-align:left;margin-top:6px";
    b.innerHTML = `${esc(label)} <span class="mut small">${esc(sub)}</span>${(castTarget?.id ?? null) === (dev?.id ?? null) ? " ✓" : ""}`;
    b.onclick = () => { castTarget = dev; castLabel(); $("#dlg").close(); };
    box.append(b);
  };
  add("Este computador", "mpv", null);
  devs.forEach(d => add(d.name, d.kind === "chromecast" ? "Chromecast" : "DLNA / UPnP", d));
  if (!devs.length) box.insertAdjacentHTML("beforeend", `<p class="mut small">Nenhum aparelho encontrado. Confira se estão na mesma rede e se o firewall libera as portas 3031 (TCP) e 5353/1900 (UDP).</p>`);
};
function pollCast() {
  clearInterval(castTimer);
  let seen = false;
  castTimer = setInterval(async () => {
    if (!active?.cast) return clearInterval(castTimer);
    try {
      const st = await invoke("cast_control", { action: "status" });
      if (!st) return;
      const state = String(st.state || "").toUpperCase();
      castState.paused = state.startsWith("PAUS");
      if (st.time != null) castState.time = st.time;
      if (st.duration) castState.duration = st.duration;
      if (["PLAYING", "BUFFERING", "PAUSED", "PAUSED_PLAYBACK"].includes(state)) seen = true;
      if (castState.duration > 0 && handlers["player-progress"]) handlers["player-progress"]({ key: active.key, time: castState.time, duration: castState.duration });
      if (seen && ["IDLE", "STOPPED", "NO_MEDIA_PRESENT"].includes(state)) finishCast(castState.duration > 0 && castState.time >= castState.duration - 30);
    } catch {}
  }, 2000);
}
function finishCast(ended) {
  clearInterval(castTimer);
  const a = active; if (!a) return;
  $("#pb-cast").hidden = true;
  handlers["player-closed"]({ key: a.key, time: castState?.time || 0, duration: castState?.duration || 0, ended });
}
$("#pb-cast").addEventListener("click", async e => {
  const a = e.target.dataset?.a; if (!a || !active?.cast) return;
  try {
    if (a === "pp") { await invoke("cast_control", { action: castState.paused ? "play" : "pause" }); }
    else if (a === "back" || a === "fwd") await invoke("cast_control", { action: "seek", value: Math.max(0, castState.time + (a === "fwd" ? 10 : -10)) });
    else if (a === "stop") { await invoke("cast_stop"); finishCast(false); }
  } catch (err) { setStatus("Cast: " + err); }
});

/* ---------- Addons ---------- */
const RES_PT = { catalog: "Catálogo", meta: "Metadados", stream: "Streams", subtitles: "Legendas", addon_catalog: "Catálogo de addons" };
const MEDIA_PT = { movie: "Filmes", series: "Séries", channel: "Canais", tv: "TV", anime: "Anime", other: "Outros", music: "Música", podcast: "Podcasts" };
const cap = t => String(t).charAt(0).toUpperCase() + String(t).slice(1);

function renderAddons() {
  view.innerHTML = `<div class="pagehead"><h2 class="pagetitle">Addons</h2><span class="chip" id="addonCount"></span></div>
    <div class="install">
      <div class="install-t"><b>Instalar um addon</b><span class="mut small">Cole o endereço do <code>manifest.json</code> ou um link <code>stremio://</code></span></div>
      <div class="install-f"><input id="addonUrl" placeholder="https://…/manifest.json  ou  stremio://…" autocomplete="off"><button class="primary" id="addonAdd">Instalar</button></div>
    </div>
    <div id="addonList"></div>`;
  const draw = () => {
    $("#addonCount").textContent = `${addons.length} instalado${addons.length === 1 ? "" : "s"}`;
    $("#addonList").innerHTML = "";
    if (!addons.length) $("#addonList").innerHTML = `<div class="empty">Nenhum addon instalado.</div>`;
    addons.forEach((a, i) => {
      const m = a.manifest, res = [...new Set((m.resources || []).map(resName))], types = [...new Set(m.types || [])];
      const el = document.createElement("div"); el.className = "addon";
      const desc = String(m.description || "").trim(), long = desc.length > 150;
      el.innerHTML = `<div class="aicon">${m.logo ? `<img src="${esc(m.logo)}" alt="" onerror="this.remove()">` : ""}<span>${esc((m.name || "?").trim().charAt(0).toUpperCase())}</span></div>
        <div class="abody">
          <div class="atop"><b>${esc(m.name)}</b>${m.version ? `<span class="ver">v${esc(m.version)}</span>` : ""}</div>
          ${desc ? `<p class="adesc">${esc(desc)}</p>${long ? `<button class="more ghost">Ver mais</button>` : ""}` : ""}
          <div class="atags">
            <div class="tgrp">${res.map(r => `<span class="pill fn">${esc(RES_PT[r] || cap(r))}</span>`).join("")}</div>
            ${res.length && types.length ? `<span class="tdiv"></span>` : ""}
            <div class="tgrp">${types.map(t => `<span class="pill ty">${esc(MEDIA_PT[t] || cap(t))}</span>`).join("")}</div>
          </div>
        </div>
        <button class="rm" title="Remover addon">Remover</button>`;
      const more = $(".more", el);
      if (more) more.onclick = () => { const open = el.classList.toggle("open"); more.textContent = open ? "Ver menos" : "Ver mais"; };
      $(".rm", el).onclick = () => { const r = store.get("removedAddons", {}); r[base(a)] = Date.now(); store.set("removedAddons", r); addons.splice(i, 1); saveAddons(); draw(); };
      $("#addonList").append(el);
    });
  };
  const add = async () => {
    const u = $("#addonUrl").value.trim(); if (!u) return;
    setStatus("Instalando…");
    try {
      const a = await loadManifest(u);
      a.addedAt = Date.now(); const ra = store.get("removedAddons", {}); delete ra[base(a)]; store.set("removedAddons", ra);
      if (!addons.some(x => base(x) === base(a))) addons.push(a);
      saveAddons(); $("#addonUrl").value = ""; setStatus(`Instalado: ${a.manifest.name}`); draw();
    } catch (e) { setStatus("Não consegui instalar: " + e); }
  };
  $("#addonAdd").onclick = add;
  $("#addonUrl").addEventListener("keydown", e => { if (e.key === "Enter") add(); });
  draw();
}

/* ---------- Configurações ---------- */
const fmtBytes = b => b >= 1073741824 ? (b / 1073741824).toFixed(1) + " GiB" : (b / 1048576).toFixed(0) + " MiB";
async function renderSettings() {
  settings = await invoke("get_settings");
  const cs = await invoke("cache_size"), tors = await invoke("list_torrents");
  const sel = (k, opts) => `<select data-k="${k}">${opts.map(([v, t]) => `<option value="${v}" ${settings[k] === v ? "selected" : ""}>${t}</option>`).join("")}</select>`;
  const num = (k, min, max) => `<input type="number" data-k="${k}" min="${min}" max="${max}" value="${settings[k]}">`;
  const txt = (k, ph = "") => `<input data-k="${k}" value="${esc(settings[k])}" placeholder="${esc(ph)}">`;
  const chk = k => `<label class="switch"><input type="checkbox" data-k="${k}" ${settings[k] ? "checked" : ""}><i></i></label>`;
  const row = (label, hint, ctl) => `<div class="srow"><div class="slabel"><b>${label}</b>${hint ? `<span>${hint}</span>` : ""}</div><div class="sctl">${ctl}</div></div>`;
  const group = (title, rows) => `<div class="sgroup"><div class="sgtitle">${title}</div>${rows}</div>`;
  const hex = (settings.subtitleColor || "#FFFFFF").slice(0, 7);
  const f = (k, label, input) => `<label>${label}</label><div>${input}</div>`;   // usado pelos painéis de Trakt/sincronização
  view.innerHTML = `<div class="calhead"><div><h2 class="pagetitle" style="margin:0 0 4px">Configurações</h2><div class="subtitle">Player, streaming, contas e dados do app</div></div></div>
  <div class="panel"><h3 class="ptitle">Player</h3>
    ${group("Reprodução",
      row("Player", "Onde o vídeo é exibido", sel("playerMode", [["embedded", "Embutido no app"], ["external", "mpv externo (janela separada)"]])) +
      row("Decodificação por hardware", "Usa a placa de vídeo para decodificar", sel("hwdec", [["auto-safe", "Automática (segura)"], ["auto", "Automática"], ["no", "Desativada"], ["vaapi", "VA-API"], ["nvdec", "NVDEC"]])) +
      row("Idioma do áudio", "Faixa escolhida ao abrir o vídeo", sel("audioLang", [["", "Original (faixa padrão do arquivo)"], ...LANGS.map(l => [l[0], l[1]])])) +
      row("Iniciar em tela cheia", "", chk("fullscreen")))}
    ${group("Legendas",
      row("Idioma das legendas", "", sel("subtitleLang", [["off", "Desativadas"], ...LANGS.map(l => [l[0], l[1]])])) +
      row("Tamanho da legenda", "Em porcentagem do tamanho padrão", `${num("subtitleSize", 30, 300)}<span class="unit">%</span>`) +
      row("Cor da legenda", "", `<span class="swatch" id="subSwatch" style="background:${esc(settings.subtitleColor || "#FFFFFF")}"></span>${txt("subtitleColor")}<input type="color" id="subColorPick" value="${esc(hex)}" title="Escolher cor">`) +
      row("Legenda em negrito", "", chk("subtitleBold")) +
      `<div class="subprev"><span id="subPrev">Exemplo de legenda — A rápida raposa marrom</span></div>`)}
    ${group("Maratona e avançado",
      row("Maratonar", "Abre o próximo episódio automaticamente", chk("bingeWatching")) +
      row("Avisar o próximo episódio", "Segundos antes do fim do episódio", `${num("nextEpisodeSecs", 5, 120)}<span class="unit">s</span>`) +
      row("Argumentos extras do mpv", "Opções avançadas, separadas por espaço", txt("mpvExtraArgs", "ex.: --deband=yes")))}
  </div>
  <div class="panel"><h3 class="ptitle">Servidor de streaming</h3>
    ${row("Máximo de peers", "Reinicie o app para aplicar", num("peerLimit", 20, 5000))}
    ${row("Apagar arquivos após assistir", "Libera espaço quando o vídeo termina", chk("deleteAfterPlay"))}
    <div class="cachebox">
      <div class="cachehead"><b>Cache de downloads</b><span>A pasta nova vale a partir do próximo vídeo</span></div>
      <div class="cachestats">
        <div class="stat"><span>Em uso</span><b>${fmtBytes(cs)}</b></div>
        <div class="stat"><span>Torrents ativos</span><b>${tors.length}</b></div>
        <div class="stat wide"><span>Pasta de cache</span><b title="${esc(settings.downloadDir || "")}">${esc(settings.downloadDir || "Pasta temporária do sistema")}</b></div>
      </div>
      <div class="cachedir"><input data-k="downloadDir" id="cacheDir" placeholder="(padrão: pasta temporária do sistema)" value="${esc(settings.downloadDir)}"><button id="pickDir">Escolher…</button><button id="resetDir" class="ghost">Padrão</button></div>
      <div class="cacheact"><button id="clearCache" class="danger">Limpar cache</button></div>
    </div>
  </div>
  <div class="panel"><h3 class="ptitle">Interface</h3>
    ${row("Esconder spoilers", "Borra imagens e títulos de episódios que você ainda não viu", chk("hideSpoilers"))}
    ${row("Avisar de episódios novos", "Das séries da sua biblioteca", chk("notifyEpisodes"))}
  </div>
  ${traktPanel(settings)}
  ${systemPanel()}
  ${syncPanel(settings)}
  <div class="panel"><h3 class="ptitle">Dados</h3>
    <div class="actions" style="margin:0"><button id="exp">Exportar biblioteca + addons</button> <button id="imp">Importar</button>
    <button class="danger" id="clrHist">Limpar histórico de busca</button></div><input type="file" id="impFile" hidden accept=".json"></div>`;
  // prévia da legenda e da cor, ao vivo
  const prev = () => {
    const el = $("#subPrev"); if (!el) return;
    const col = $('[data-k="subtitleColor"]').value || "#FFFFFF", size = +$('[data-k="subtitleSize"]').value || 100;
    el.style.color = col; el.style.fontSize = (17 * size / 100) + "px"; el.style.fontWeight = $('[data-k="subtitleBold"]').checked ? "700" : "400";
    $("#subSwatch").style.background = col;
  };
  ["subtitleColor", "subtitleSize", "subtitleBold"].forEach(k => $(`[data-k="${k}"]`).addEventListener("input", prev));
  $('[data-k="subtitleBold"]').addEventListener("change", prev);
  $("#subColorPick").addEventListener("input", e => { $('[data-k="subtitleColor"]').value = e.target.value; prev(); });
  $("#subColorPick").addEventListener("change", e => { $('[data-k="subtitleColor"]').value = e.target.value; $('[data-k="subtitleColor"]').dispatchEvent(new Event("change")); });
  prev();
  view.querySelectorAll("[data-k]").forEach(el => el.onchange = async () => {
    const k = el.dataset.k;
    settings[k] = el.type === "checkbox" ? el.checked : el.type === "number" ? +el.value : el.value;
    try { await invoke("set_settings", { settings }); setStatus("Salvo."); if (k === "downloadDir" || k === "syncDir") { if (k === "syncDir" && settings.syncDir) await syncNow(true).catch(e => setStatus("Erro: " + e)); renderSettings(); } }
    catch (e) { setStatus("Erro: " + e); settings = await invoke("get_settings"); }
  });
  $("#pickDir").onclick = async () => {
    try {
      const dir = await window.__TAURI__.dialog.open({ directory: true, multiple: false, defaultPath: settings.downloadDir || undefined, title: "Pasta de cache dos downloads" });
      if (dir) { $("#cacheDir").value = dir; $("#cacheDir").dispatchEvent(new Event("change")); }
    } catch (e) { setStatus("Não consegui abrir o seletor: " + e); }
  };
  $("#resetDir").onclick = () => { $("#cacheDir").value = ""; $("#cacheDir").dispatchEvent(new Event("change")); };
  bindTrakt(); bindSync(); bindSystem();
  $("#clearCache").onclick = async () => { await invoke("clear_cache"); renderSettings(); };
  $("#clrHist").onclick = () => { history = []; store.set("searchHistory", []); setStatus("Histórico limpo."); };
  $("#exp").onclick = () => {
    const a = document.createElement("a");
    a.href = URL.createObjectURL(new Blob([JSON.stringify({ addons, library, lastStream }, null, 1)], { type: "application/json" }));
    a.download = "fluxdeck-backup.json"; a.click();
  };
  $("#imp").onclick = () => $("#impFile").click();
  $("#impFile").onchange = async e => {
    try { const d = JSON.parse(await e.target.files[0].text()); if (d.addons) { addons = d.addons; saveAddons(); } if (d.library) { library = d.library; saveLib(); } setStatus("Importado."); } catch (err) { setStatus("Arquivo inválido: " + err); }
  };
}


/* ========== Trakt ========== */
let traktOn = false;
const trakt = (method, path, body) => invoke("trakt_request", { method, path, body: body ?? null });
const imdbOk = id => /^tt\d+$/.test(id || "");

async function scrobble(action, a, time, duration) {
  if (!traktOn || !settings.traktScrobble || !a || !imdbOk(a.meta.id)) return;
  const body = a.season != null
    ? { show: { ids: { imdb: a.meta.id } }, episode: { season: a.season, number: a.episode } }
    : { movie: { ids: { imdb: a.meta.id } } };
  const progress = duration > 0 ? Math.min(100, Math.max(0, time / duration * 100)) : 0;
  try { await trakt("POST", `/scrobble/${action}`, { ...body, progress }); } catch (e) { console.warn("trakt scrobble:", e); }
}

async function traktImport() {
  const [wm, ws, wlm, wls, pb] = await Promise.all([
    trakt("GET", "/sync/watched/movies"), trakt("GET", "/sync/watched/shows"),
    trakt("GET", "/sync/watchlist/movies"), trakt("GET", "/sync/watchlist/shows"),
    trakt("GET", "/sync/playback?extended=full"),
  ]);
  let novos = 0, vistos = 0;
  const ensure = (type, o) => {
    const id = o?.ids?.imdb; if (!imdbOk(id)) return null;
    const rm = store.get("removed", {}); if (rm[id]) { delete rm[id]; store.set("removed", rm); }
    if (!library[id]) { library[id] = { id, type, name: o.title, poster: "", added: Date.now(), watched: {} }; novos++; }
    return library[id];
  };
  wm.forEach(x => { const it = ensure("movie", x.movie); if (it && !it.watched[it.id]) { it.watched[it.id] = true; vistos++; } });
  ws.forEach(x => {
    const it = ensure("series", x.show); if (!it) return;
    (x.seasons || []).forEach(se => (se.episodes || []).forEach(ep => { const v = `${it.id}:${se.number}:${ep.number}`; if (!it.watched[v]) { it.watched[v] = true; vistos++; } }));
  });
  wlm.forEach(x => ensure("movie", x.movie)); wls.forEach(x => ensure("series", x.show));
  pb.forEach(x => {
    const when = Date.parse(x.paused_at) || Date.now();
    if (x.type === "movie") {
      const it = ensure("movie", x.movie); const dur = (x.movie.runtime || 0) * 60; if (!it || !dur) return;
      if ((it.lastWatched || 0) < when) { it.progress = { videoId: it.id, time: x.progress / 100 * dur, duration: dur, label: "" }; it.lastWatched = when; }
    } else if (x.type === "episode") {
      const it = ensure("series", x.show); const dur = (x.episode.runtime || x.show.runtime || 0) * 60; if (!it || !dur) return;
      if ((it.lastWatched || 0) < when) { it.progress = { videoId: `${it.id}:${x.episode.season}:${x.episode.number}`, time: x.progress / 100 * dur, duration: dur, label: `T${x.episode.season}E${x.episode.number}` }; it.lastWatched = when; }
    }
  });
  saveLib(); fillPosters();
  return { novos, vistos };
}

async function traktExport(withWatchlist) {
  const movies = [], shows = [], wlMovies = [], wlShows = [];
  Object.values(library).forEach(it => {
    if (!imdbOk(it.id)) return;
    if (it.type === "movie") { (withWatchlist ? wlMovies : []).push({ ids: { imdb: it.id } }); if (it.watched?.[it.id]) movies.push({ ids: { imdb: it.id } }); }
    else if (it.type === "series") {
      if (withWatchlist) wlShows.push({ ids: { imdb: it.id } });
      const seasons = {};
      Object.keys(it.watched || {}).forEach(v => { const m = /^(tt\d+):(\d+):(\d+)$/.exec(v); if (m) (seasons[m[2]] ||= []).push({ number: +m[3] }); });
      if (Object.keys(seasons).length) shows.push({ ids: { imdb: it.id }, seasons: Object.entries(seasons).map(([n, episodes]) => ({ number: +n, episodes })) });
    }
  });
  if (movies.length || shows.length) await trakt("POST", "/sync/history", { movies, shows });
  if (withWatchlist && (wlMovies.length || wlShows.length)) await trakt("POST", "/sync/watchlist", { movies: wlMovies, shows: wlShows });
  return { filmes: movies.length, series: shows.length };
}

// Trakt não manda pôsteres: busca no Cinemeta os itens que ficaram sem imagem
let fillingPosters = false;
async function fillPosters() {
  if (fillingPosters) return; fillingPosters = true;
  try {
    const todo = Object.values(library).filter(i => !i.poster && imdbOk(i.id));
    for (let k = 0; k < todo.length; k += 6) {
      await Promise.all(todo.slice(k, k + 6).map(async it => {
        try { const { meta } = await getJSON(`${CINEMETA}/meta/${it.type}/${it.id}.json`); if (meta?.poster) library[it.id].poster = meta.poster; if (meta?.name) library[it.id].name = meta.name; } catch {}
      }));
      store.set("library", library);
    }
  } finally { fillingPosters = false; }
}

function traktPanel(settings) {
  return `<div class="panel"><h3 style="margin-top:0">Trakt</h3>
    <p class="mut small" style="margin-top:0">Crie um app gratuito no Trakt e cole o <b>Client ID</b> abaixo. O <b>Client Secret</b> é opcional: apps novos não recebem um (a página mostra “Not issued”) e o login usa PKCE. Se o seu app tiver um segredo, pode colocar. Tudo fica só neste computador.
      <button id="trNew" class="ghost">Criar app no Trakt ↗</button></p>
    <div class="form">
      <label>Client ID</label><input data-k="traktClientId" value="${esc(settings.traktClientId)}" autocomplete="off">
      <label>Client Secret (opcional)</label><input type="password" data-k="traktClientSecret" value="${esc(settings.traktClientSecret)}" autocomplete="off">
      <label>Conta</label><div id="trState" class="mut">${traktOn ? "✓ Conectado" : "Não conectado"} <button id="trConn" class="${traktOn ? "danger" : "primary"}">${traktOn ? "Desconectar" : "Conectar"}</button></div>
      <label>Enviar o que assisto (scrobble)</label><div><input type="checkbox" data-k="traktScrobble" ${settings.traktScrobble ? "checked" : ""}></div>
      <label>Importar ao abrir o app</label><div><input type="checkbox" data-k="traktAutoSync" ${settings.traktAutoSync ? "checked" : ""}></div>
    </div>
    <div class="actions"><button id="trImp" ${traktOn ? "" : "disabled"}>⬇ Importar do Trakt</button>
      <button id="trExp" ${traktOn ? "" : "disabled"}>⬆ Enviar histórico ao Trakt</button>
      <label class="mut small"><input type="checkbox" id="trWl"> incluir minha biblioteca na lista “quero assistir”</label></div></div>`;
}

function bindTrakt() {
  $("#trNew").onclick = () => invoke("open_trakt_url", { url: "https://trakt.tv/oauth/applications/new" }).catch(e => setStatus("Erro: " + e));
  $("#trConn").onclick = async () => {
    if (traktOn) { await invoke("trakt_logout"); traktOn = false; return renderSettings(); }
    try {
      const d = await invoke("trakt_device_start");
      $("#dlgBody").innerHTML = `<h3 style="margin:0">Conectar ao Trakt</h3>
        <p>Abra <b>${esc(d.verification_url)}</b> e digite o código:</p>
        <div style="font-size:34px;letter-spacing:6px;font-weight:700;text-align:center">${esc(d.user_code)}</div>
        <div class="row" style="overflow:visible;gap:8px"><button class="primary" id="trOpen">Abrir trakt.tv/activate</button><button id="trCancel">Cancelar</button></div>
        <div class="mut small" id="trWait">Aguardando você autorizar…</div>`;
      $("#dlg").showModal();
      let stop = false; $("#trCancel").onclick = () => { stop = true; $("#dlg").close(); };
      $("#trOpen").onclick = () => invoke("open_trakt_url", { url: "https://trakt.tv/activate" }).catch(() => {});
      const end = Date.now() + d.expires_in * 1000; let wait = d.interval * 1000;
      while (!stop && Date.now() < end) {
        await new Promise(r => setTimeout(r, wait));
        if (stop) break;
        const r = await invoke("trakt_device_poll", { deviceCode: d.device_code });
        if (r.status === "slow") wait += 1000;
        if (r.status === "ok") { traktOn = true; $("#dlg").close(); setStatus("Trakt conectado."); return renderSettings(); }
        if (r.status === "denied" || r.status === "expired") { $("#trWait").textContent = r.status === "denied" ? "Você negou o acesso." : "O código expirou. Tente de novo."; return; }
      }
    } catch (e) { $("#dlg").open && $("#dlg").close(); setStatus("Erro: " + e); }
  };
  $("#trImp").onclick = async () => { setStatus("Importando do Trakt…"); try { const r = await traktImport(); setStatus(`Importado: ${r.novos} título(s) novos, ${r.vistos} item(ns) marcados como vistos.`); } catch (e) { setStatus("Erro no Trakt: " + e); } };
  $("#trExp").onclick = async () => { setStatus("Enviando ao Trakt…"); try { const r = await traktExport($("#trWl").checked); setStatus(`Enviado: ${r.filmes} filme(s) e ${r.series} série(s) com histórico.`); } catch (e) { setStatus("Erro no Trakt: " + e); } };
}

/* ========== Sincronização por pasta (Syncthing / Nextcloud / Dropbox…) ========== */
const deviceId = (() => { let d = localStorage.deviceId; if (!d) { d = Math.random().toString(36).slice(2, 10); localStorage.deviceId = d; } return d; })();
let syncDirty = false, syncTimer = null, syncBusy = false, syncLast = store.get("syncMeta", { mtime: 0, at: 0 });
function markDirty() { syncDirty = true; if (!settings?.syncDir) return; clearTimeout(syncTimer); syncTimer = setTimeout(() => syncNow().catch(() => {}), 4000); }

function snapshot() {
  const lib = Object.fromEntries(Object.entries(library).filter(([id]) => !id.startsWith("local:")));
  return { version: 1, updatedAt: Date.now(), device: deviceId, library: lib, removed: store.get("removed", {}),
    addons: addons.map(a => ({ url: a.url, manifest: a.manifest, addedAt: a.addedAt || 0 })), removedAddons: store.get("removedAddons", {}), lastStream };
}
const stamp = it => Math.max(it.lastWatched || 0, it.added || 0);
function mergeSnapshot(r) {
  const removed = { ...r.removed }, localRemoved = store.get("removed", {});
  for (const [id, ts] of Object.entries(localRemoved)) removed[id] = Math.max(removed[id] || 0, ts);
  for (const [id, ri] of Object.entries(r.library || {})) {
    const li = library[id];
    if (!li) { if ((removed[id] || 0) > stamp(ri)) continue; library[id] = ri; continue; }
    const newer = (ri.lastWatched || 0) > (li.lastWatched || 0);
    li.watched = { ...(ri.watched || {}), ...(li.watched || {}) };
    for (const [v, ok] of Object.entries(ri.watched || {})) if (ok) li.watched[v] = true;
    li.added = Math.min(li.added || Infinity, ri.added || Infinity); if (!isFinite(li.added)) li.added = Date.now();
    if (newer) { li.progress = ri.progress; li.nextVideo = ri.nextVideo; li.lastWatched = ri.lastWatched; }
    if (!li.poster && ri.poster) li.poster = ri.poster;
  }
  for (const [id, ts] of Object.entries(removed)) if (library[id] && stamp(library[id]) < ts) delete library[id];
  for (const id of Object.keys(removed)) if (library[id] && stamp(library[id]) >= removed[id]) delete removed[id];
  store.set("removed", removed);
  // addons
  const rmA = { ...r.removedAddons }, localA = store.get("removedAddons", {});
  for (const [u, ts] of Object.entries(localA)) rmA[u] = Math.max(rmA[u] || 0, ts);
  for (const ra of r.addons || []) {
    const have = addons.find(a => base(a) === base(ra));
    if (!have && (rmA[base(ra)] || 0) < (ra.addedAt || 0) + 1 && ra.manifest) addons.push({ url: ra.url, manifest: ra.manifest, addedAt: ra.addedAt || 0 });
  }
  addons = addons.filter(a => (rmA[base(a)] || 0) <= (a.addedAt || 0));
  store.set("removedAddons", rmA);
  lastStream = { ...(r.lastStream || {}), ...lastStream }; store.set("lastStream", lastStream);
  store.set("library", library); store.set("addons2", addons);
}
const comparable = o => JSON.stringify({ l: o.library, r: o.removed, a: (o.addons || []).map(a => a.url).sort(), ra: o.removedAddons });

async function syncNow(force = false) {
  if (!settings?.syncDir || syncBusy) return null;
  syncBusy = true;
  try {
    const f = await invoke("sync_read");
    let changedLocal = false;
    if (f.exists && f.content) {
      const remote = JSON.parse(f.content), before = comparable(snapshot());
      mergeSnapshot(remote);
      changedLocal = comparable(snapshot()) !== before;
    }
    const snap = snapshot();
    const remoteCmp = f.exists && f.content ? comparable(JSON.parse(f.content)) : null;
    if (force || syncDirty || remoteCmp !== comparable(snap)) {
      const mtime = await invoke("sync_write", { content: JSON.stringify(snap) });
      syncLast = { mtime, at: Date.now() };
    } else syncLast = { mtime: f.mtime, at: Date.now() };
    store.set("syncMeta", syncLast); syncDirty = false;
    if (changedLocal && /^#\/(board|library|detail|calendar)/.test(location.hash)) route();
    return { changedLocal };
  } finally { syncBusy = false; }
}
// vê se outro computador alterou o arquivo
setInterval(async () => {
  if (!settings?.syncDir || syncBusy) return;
  try { const f = await invoke("sync_read"); if (f.exists && f.mtime !== syncLast.mtime) await syncNow(); } catch {}
}, 45000);

function syncPanel(settings) {
  return `<div class="panel"><h3 style="margin-top:0">Sincronizar entre computadores</h3>
    <p class="mut small" style="margin-top:0">Escolha uma pasta que já é sincronizada por Syncthing, Nextcloud, Dropbox etc. O app grava lá <code>fluxdeck-sync.json</code> com biblioteca, progresso e addons, e junta os dados dos dois lados. Chaves do Trakt e configurações <b>não</b> vão para a pasta.</p>
    <div class="form"><label>Pasta de sincronização</label>
      <div class="row" style="gap:8px;overflow:visible"><input data-k="syncDir" id="syncDir" style="flex:1" placeholder="(desativado)" value="${esc(settings.syncDir)}"><button id="pickSync">📁 Escolher…</button><button id="offSync" class="ghost">Desativar</button></div>
      <label>Estado</label><div class="mut small" id="syncState">${settings.syncDir ? (syncLast.at ? "Última sincronização: " + new Date(syncLast.at).toLocaleString("pt-BR") : "Ainda não sincronizou.") : "Desativada."} ${settings.syncDir ? '<button id="syncNow">Sincronizar agora</button>' : ""}</div></div></div>`;
}
function bindSync() {
  $("#pickSync").onclick = async () => {
    try { const dir = await window.__TAURI__.dialog.open({ directory: true, multiple: false, defaultPath: settings.syncDir || undefined, title: "Pasta de sincronização" }); if (dir) { $("#syncDir").value = dir; $("#syncDir").dispatchEvent(new Event("change")); } }
    catch (e) { setStatus("Não consegui abrir o seletor: " + e); }
  };
  $("#offSync").onclick = () => { $("#syncDir").value = ""; $("#syncDir").dispatchEvent(new Event("change")); };
  if ($("#syncNow")) $("#syncNow").onclick = async () => { setStatus("Sincronizando…"); try { await syncNow(true); setStatus("Sincronizado."); renderSettings(); } catch (e) { setStatus("Erro: " + e); } };
}


/* ========== Notificações de episódios novos ========== */
let notifs = store.get("notifs", []);       // [{id, seriesId, name, poster, videoId, season, episode, title, released, ts, read}]
let seenEps = store.get("seenEps", {});     // seriesId -> data (ms) do episódio mais novo já avisado
const saveNotifs = () => { notifs = notifs.slice(0, 100); store.set("notifs", notifs); store.set("seenEps", seenEps); drawBell(); };
function drawBell() { const n = notifs.filter(x => !x.read).length; $("#bellN").hidden = !n; $("#bellN").textContent = n > 99 ? "99+" : n; }

async function checkNewEpisodes() {
  if (settings.notifyEpisodes === false) return;
  const series = Object.values(library).filter(i => i.type === "series" && imdbOk(i.id));
  const now = Date.now(); let novos = 0;
  for (const s of series) {
    try {
      const ma = addons.find(a => supports(a, "meta", "series", s.id)); if (!ma) continue;
      const { meta } = await getJSON(`${base(ma)}/meta/series/${encodeURIComponent(s.id)}.json`);
      const eps = (meta.videos || []).filter(v => v.season > 0 && v.released && Date.parse(v.released) <= now).map(v => ({ v, t: Date.parse(v.released) })).sort((a, b) => a.t - b.t);
      if (!eps.length) continue;
      const newest = eps[eps.length - 1].t;
      if (seenEps[s.id] == null) { seenEps[s.id] = newest; continue; }            // 1ª vez: só marca a base, não avisa tudo
      for (const { v, t } of eps.filter(e => e.t > seenEps[s.id])) {
        const n = { id: `${s.id}:${v.season}:${v.episode ?? v.number}`, seriesId: s.id, name: s.name, poster: s.poster, videoId: v.id, season: v.season, episode: v.episode ?? v.number, title: v.title || v.name || "", released: t, ts: now, read: false };
        if (!notifs.some(x => x.id === n.id)) {
          notifs.unshift(n); novos++;
          invoke("notify", { title: `${s.name} — novo episódio`, body: `T${n.season}E${n.episode}${n.title ? " · " + n.title : ""}` }).catch(() => {});
        }
      }
      seenEps[s.id] = newest;
    } catch {}
  }
  saveNotifs(); return novos;
}
$("#bell").onclick = () => {
  const body = $("#dlgBody");
  body.innerHTML = `<h3 style="margin:0">Notificações</h3><div id="nList"></div><div class="row" style="overflow:visible;gap:8px"><button id="nRead">Marcar todas como lidas</button><button id="nClear" class="danger">Limpar</button><button id="nX">Fechar</button></div>`;
  const list = $("#nList");
  if (!notifs.length) list.innerHTML = `<div class="empty" style="padding:24px 0">Nenhuma notificação. Você é avisado quando sai episódio novo de uma série da sua biblioteca.</div>`;
  notifs.forEach(n => {
    const el = document.createElement("div"); el.className = "notif" + (n.read ? "" : " unread");
    el.innerHTML = `<img src="${esc(n.poster || "")}" alt="" onerror="this.style.visibility='hidden'"><div><b>${esc(n.name)}</b><div class="mut small">T${n.season}E${n.episode}${n.title ? " — " + esc(n.title) : ""}</div><div class="mut small">${new Date(n.released).toLocaleDateString("pt-BR")}</div></div>`;
    el.onclick = () => { n.read = true; saveNotifs(); $("#dlg").close(); location.hash = `#/detail/series/${encodeURIComponent(n.seriesId)}`; };
    list.append(el);
  });
  $("#nRead").onclick = () => { notifs.forEach(n => n.read = true); saveNotifs(); $("#bell").click(); };
  $("#nClear").onclick = () => { notifs = []; saveNotifs(); $("#dlg").close(); };
  $("#nX").onclick = () => $("#dlg").close();
  $("#dlg").showModal();
};
setInterval(() => checkNewEpisodes().catch(() => {}), 3 * 3600 * 1000);


/* ========== Arquivos locais, arrastar e soltar, links externos ========== */
async function playLocalPath(path) {
  const kind = await invoke("path_kind", { path });
  if (kind === "sub") {                                   // legenda solta durante a reprodução
    if (P.open) { await pcmd("sub-add", path, "select"); toast("Legenda adicionada"); setTimeout(loadTracks, 400); } else setStatus("Abra um vídeo primeiro e solte a legenda nele.");
    return;
  }
  if (kind !== "media") return setStatus("Formato não suportado. Use vídeo, .zip, .7z ou .rar.");
  setStatus("Preparando arquivo…");
  try {
    const r = await invoke("open_local", { path });
    const meta = { id: "local:" + r.path, type: "movie", name: r.title, poster: "" };
    setStatus("");
    startPlayback({ meta, videoId: meta.id, season: null, episode: null, title: r.title, stream: { url: r.path } });
  } catch (e) { setStatus("Erro: " + e); }
}
$("#openFile").onclick = async () => {
  try {
    const f = await window.__TAURI__.dialog.open({ multiple: false, title: "Abrir vídeo ou arquivo compactado", filters: [{ name: "Vídeo e compactados", extensions: ["mkv", "mp4", "avi", "webm", "mov", "m4v", "ts", "wmv", "flv", "mpg", "mpeg", "m2ts", "zip", "7z", "rar"] }] });
    if (f) playLocalPath(f);
  } catch (e) { setStatus("Não consegui abrir o seletor: " + e); }
};
listen("tauri://drag-drop", ({ payload }) => (payload.paths || []).slice(0, 1).forEach(playLocalPath));

// links magnet:, stremio:// e arquivos passados por outro lançamento do app
async function handleExternalOpen(arg) {
  if (!arg) return;
  if (arg.startsWith("magnet:")) return openMagnet(arg);
  if (arg.startsWith("stremio:")) {
    const rest = arg.replace(/^stremio:\/*/, "");
    if (/^detail\//.test(rest)) { const [, type, id] = rest.split("/"); if (type && id) location.hash = `#/detail/${type}/${encodeURIComponent(decodeURIComponent(id))}`; return; }
    if (/^(discover|library|board|addons|settings|calendar)/.test(rest)) { location.hash = "#/" + rest.split("/")[0]; return; }
    // stremio://<host>/manifest.json  => instalar addon (com confirmação)
    const url = "https://" + rest;
    $("#dlgBody").innerHTML = `<h3 style="margin:0">Instalar addon?</h3><p class="mut" style="word-break:break-all">${esc(url)}</p><div class="row" style="overflow:visible;gap:8px"><button class="primary" id="adOk">Instalar</button><button id="adNo">Cancelar</button></div>`;
    $("#dlg").showModal(); $("#adNo").onclick = () => $("#dlg").close();
    $("#adOk").onclick = async () => {
      $("#dlg").close(); setStatus("Instalando…");
      try { const a = await loadManifest(url); a.addedAt = Date.now(); if (!addons.some(x => base(x) === base(a))) addons.push(a); saveAddons(); setStatus(`Addon instalado: ${a.manifest.name}`); location.hash = "#/addons"; }
      catch (e) { setStatus("Não consegui instalar: " + e); }
    };
    return;
  }
  playLocalPath(arg);   // caminho de arquivo (Abrir com…)
}
listen("open-external", ({ payload }) => handleExternalOpen(payload));

// teclas de mídia / MPRIS
listen("mpris", ({ payload }) => {
  if (!P.open) return;
  if (payload === "stop") exitPlayer(); else if (payload === "next") playOther(P.ctx?.nextVideo); else if (payload === "previous") playOther(P.ctx?.prevVideo);
});

function systemPanel() {
  return `<div class="panel"><h3 style="margin-top:0">Integração com o sistema</h3>
    <p class="mut small" style="margin-top:0">Registre o app para abrir links <code>magnet:</code> e <code>stremio://</code> (o navegador passa a abrir o FluxDeck). Isso cria <code>~/.local/share/applications/fluxdeck.desktop</code> e muda o aplicativo padrão desses dois tipos de link. Dá para desfazer aqui mesmo.</p>
    <div class="actions"><button id="regH">Registrar como app padrão de magnet: e stremio://</button><button id="unregH" class="ghost">Remover registro</button></div>
    <div class="mut small" id="regState"></div></div>`;
}
async function bindSystem() {
  const draw = async () => { $("#regState").textContent = (await invoke("handlers_registered").catch(() => false)) ? "✓ Registrado como app padrão." : "Não registrado."; };
  $("#regH").onclick = async () => {
    const ok = await window.__TAURI__.dialog.confirm("Isto define o FluxDeck como aplicativo padrão para links magnet: e stremio://. Continuar?", { title: "Registrar como app padrão", kind: "warning" }).catch(() => false);
    if (!ok) return;
    try { await invoke("register_handlers"); setStatus("Registrado."); } catch (e) { setStatus("Erro: " + e); } draw();
  };
  $("#unregH").onclick = async () => { try { await invoke("unregister_handlers"); setStatus("Registro removido."); } catch (e) { setStatus("Erro: " + e); } draw(); };
  draw();
}

/* ---------- Magnet manual ---------- */
$("#mag").onclick = () => {
  $("#dlgBody").innerHTML = `<h3 style="margin:0">Abrir magnet link</h3><input id="magIn" placeholder="magnet:?xt=urn:btih:…"><div class="row" style="gap:8px;overflow:visible"><button class="primary" id="magGo">Reproduzir</button><button id="magX">Fechar</button></div>`;
  $("#dlg").showModal();
  $("#magX").onclick = () => $("#dlg").close();
  $("#magGo").onclick = () => { const v = $("#magIn").value.trim(); $("#dlg").close(); if (v) openMagnet(v); };
};
function openMagnet(m) {
  const meta = { id: "magnet:" + m.slice(0, 60), type: "movie", name: "Magnet" };
  startPlayback({ meta, videoId: meta.id, season: null, episode: null, title: "Magnet", stream: { url: m } });
}

/* ---------- teclado ---------- */
document.addEventListener("keydown", e => {
  if (e.key === "/" && document.activeElement.tagName !== "INPUT") { e.preventDefault(); $("#q").focus(); }
  if (e.key === "Escape") { if ($("#dlg").open) return; if (document.activeElement === $("#q")) $("#q").blur(); else history_back(); }
});

/* ---------- início ---------- */
(async () => {
  settings = await invoke("get_settings").catch(() => ({}));
  await seedAddons();
  traktOn = await invoke("trakt_status").catch(() => false);
  syncNow().catch(() => {});
  if (traktOn && settings.traktAutoSync) traktImport().catch(() => {});
  fillPosters(); drawBell();
  setTimeout(() => checkNewEpisodes().catch(() => {}), 8000);
  const lm = await invoke("take_launch_magnet").catch(() => null);
  if (!location.hash) location.hash = "#/board";
  route();
  if (lm) handleExternalOpen(lm);
})();
