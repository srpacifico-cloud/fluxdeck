"use strict";
/* Biblioteca e Calendário */
/* ---------- Biblioteca ---------- */
const SORTS = { recent: _k("Assistidos recentemente"), added: _k("Adicionados recentemente"), name: _k("Nome (A–Z)"), rating: _k("Melhor avaliados") };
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
      <div class="libtitle"><h2>${_t("Biblioteca")}</h2><span class="chip">${_tn(items.length, "{n} item", "{n} itens")}</span></div>
      <div class="libctl">
        <div class="seg" role="tablist"><button data-t="" class="${st.type ? "" : "on"}">${_t("Todos")}</button>${types.map(t => `<button data-t="${esc(t)}" class="${st.type === t ? "on" : ""}">${esc(_t(TYPE_PT[t] || t))}</button>`).join("")}</div>
        <div class="menuwrap"><button id="libSort" class="iconbtn2" title="${_t("Ordenar: {SORTS}", { SORTS: esc(_t(SORTS[st.sort])) })}">${ICO.filter}</button>
          <div id="libMenu" class="gmenu" hidden>${Object.entries(SORTS).map(([k, v]) => `<button data-k="${k}" class="${st.sort === k ? "sel" : ""}"><span>${esc(_t(v))}</span>${st.sort === k ? ICO.check : ""}</button>`).join("")}</div></div>
      </div></div>
    <div class="grid lib" id="lGrid"></div>`;
  const save = () => { store.set("libView", st); renderLibrary(); };
  view.querySelectorAll(".libbar .seg button").forEach(b => b.onclick = () => { st.type = b.dataset.t; save(); });
  const menu = $("#libMenu");
  $("#libSort").onclick = e => { e.stopPropagation(); menu.hidden = !menu.hidden; };
  menu.querySelectorAll("button").forEach(b => b.onclick = () => { st.sort = b.dataset.k; save(); });
  if (!items.length) { $("#lGrid").outerHTML = `<div class="empty">${all.length ? _t("Nada neste filtro.") : _t("Sua biblioteca está vazia. Use o <b>+</b> nos cartões do Descobrir ou “Adicionar à biblioteca” na página do título.")}</div>`; return; }
  items.forEach(i => {
    const watchedN = Object.values(i.watched || {}).filter(Boolean).length;
    const done = i.type === "movie" ? !!i.watched?.[i.id] : false;
    $("#lGrid").append(card(i, {
      lib: true, progress: i.progress?.duration ? i.progress.time / i.progress.duration : 0,
      seen: i.type === "movie" ? done : watchedN > 0, seenCount: i.type === "movie" ? 0 : watchedN, seenTitle: i.type === "movie" ? _t("Visto") : _tn(watchedN, "{n} episódio visto", "{n} episódios vistos"),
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
      <div><h2 class="pagetitle" style="margin:0 0 4px">${_t("Calendário")}</h2><div class="subtitle">${_t("Próximos episódios das séries da sua biblioteca")}</div></div>
      <div class="seg" role="tablist"><button data-m="list" class="${st.mode === "list" ? "on" : ""}">${ICO_LIST}${_t("Lista")}</button><button data-m="grid" class="${st.mode === "grid" ? "on" : ""}">${ICO_GRID}${_t("Grade")}</button></div>
    </div><div id="calBody"></div>`;
  view.querySelectorAll(".calhead .seg button").forEach(b => b.onclick = () => { st.mode = b.dataset.m; store.set("calView", st); renderCalendar(); });
  const body = $("#calBody");
  const empty = (title, text) => {
    body.innerHTML = `<div class="emptycard"><div class="emptyic">${ICO_CAL}</div><h3>${esc(title)}</h3><p>${esc(text)}</p>
      <div class="emptyact"><button class="glass" id="goDisc">${_t("Ir para Descobrir")}</button><button class="glass" id="goLib">${_t("Abrir Biblioteca")}</button></div></div>`;
    $("#goDisc").onclick = () => (location.hash = "#/discover"); $("#goLib").onclick = () => (location.hash = "#/library");
  };
  const series = Object.values(library).filter(i => i.type === "series");
  if (!series.length) return empty(_t("Sua biblioteca ainda não tem séries"), _t("Adicione séries à biblioteca para acompanhar aqui as datas dos próximos episódios."));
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
  if (!inRange.length) return empty(_t("Nenhum lançamento nos próximos 60 dias"), _t("Quando uma série da sua biblioteca tiver episódio novo marcado, ele aparece aqui."));
  const groups = [
    [_t("Hoje"), e => diff(e) === 0], [_t("Esta semana"), e => diff(e) >= 1 && diff(e) <= 7],
    [_t("Próximos dias"), e => diff(e) > 7], [_t("Lançados recentemente"), e => diff(e) < 0],
  ];
  const when = e => { const d = diff(e); return d === 0 ? _t("Hoje") : d === 1 ? _t("Amanhã") : d === -1 ? _t("Ontem") : (x => x.charAt(0).toUpperCase() + x.slice(1))(e.date.toLocaleDateString(locale(), { weekday: "short", day: "numeric", month: "short" }).replace(/\./g, "")); };
  body.innerHTML = "";
  for (const [title, test] of groups) {
    const list = inRange.filter(test); if (!list.length) continue;
    const sec = document.createElement("section"); sec.className = "cal-group";
    sec.innerHTML = `<div class="rowhead"><h3>${esc(title)}</h3><span class="chip">${list.length}</span></div><div class="${st.mode === "grid" ? "cal-grid" : "cal-list"}"></div>`;
    list.forEach(e => {
      const n = e.v.episode ?? e.v.number, el = document.createElement("div"); el.className = "ev";
      const img = e.v.thumbnail || e.s.poster || "";
      el.innerHTML = `<div class="ev-img"><img loading="lazy" src="${esc(img)}" alt=""><span class="ev-when${diff(e) === 0 ? " today" : ""}">${esc(when(e))}</span></div>
        <div class="ev-body"><div class="ev-series">${esc(e.s.name)}</div><div class="ev-sub"><span class="ep-badge">S${e.v.season}E${n}</span><span class="ev-title">${esc(e.v.title || e.v.name || "")}</span></div>
        <div class="ev-date">${esc(e.date.toLocaleDateString(locale(), { day: "numeric", month: "long", year: "numeric" }))}</div></div>`;
      el.onclick = () => (location.hash = `#/detail/series/${encodeURIComponent(e.s.id)}`);
      $(sec.querySelector(".cal-list, .cal-grid") ? ".cal-list, .cal-grid" : "div", sec).append(el);
    });
    body.append(sec);
  }
}
