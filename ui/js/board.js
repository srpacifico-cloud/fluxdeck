"use strict";
/* Roteador e tela Início */
/* ---------- roteador ---------- */
// funções das telas moram em outros arquivos (carregados depois): por isso o roteador chama por meio de setas
const routes = {
  board: (...a) => renderBoard(...a), discover: (...a) => renderDiscover(...a), library: (...a) => renderLibrary(...a),
  calendar: (...a) => renderCalendar(...a), addons: (...a) => renderAddons(...a), settings: (...a) => renderSettings(...a),
  detail: (...a) => renderDetail(...a), search: (...a) => renderSearch(...a),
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
  catch (e) { setStatus(_t("Erro: {e}", { e: tm(e) })); }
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
      <div class="hero-in"><span class="chip">${_t("Em destaque")}</span>
        ${meta.logo ? `<img class="hero-logo" src="${esc(meta.logo)}" alt="${esc(meta.name)}">` : `<h1>${esc(meta.name)}</h1>`}
        <p class="hero-desc">${esc(meta.description || "")}</p>
        <div class="hero-meta">${meta.imdbRating ? `<span class="rate">${ICO.star}${esc(meta.imdbRating)}</span>` : ""}${bits.join('<span class="sep">•</span>')}</div>
        <div class="hero-act"><button class="primary" id="heroPlay">${ICO.play}${_t("Assistir")}</button><button class="glass" id="heroInfo">${ICO.info}${_t("Mais informações")}</button></div>
      </div>
      <div class="hero-dots">${picks.map((_, i) => `<button class="dot ${i === n ? "on" : ""}" data-i="${i}" aria-label="${_t("Destaque {v}", { v: i + 1 })}"></button>`).join("")}</div>`;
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
  const sub = [i._badge, left ? `${_t("restam {left} min", { left })}` : (i.nextVideo ? `${_t("próximo: T{season}E{episode}", { season: i.nextVideo.season, episode: i.nextVideo.episode })}` : "")].filter(Boolean).join(" · ");
  el.innerHTML = `<div class="cw-thumb"><img loading="lazy" src="${esc(i.poster || "")}" alt=""><button class="cw-play" title="${_t("Retomar")}">${ICO.play}</button></div>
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
    sec.innerHTML = `<div class="rowhead"><h3>${_t("Continuar assistindo")}</h3></div><div class="cw-row"></div>`;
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
  if (!rows.length && !cont.length) view.innerHTML += `<div class="empty">${_t("Nenhum catálogo. Instale addons na aba Addons.")}</div>`;
}
function continueWatching() {
  return Object.values(library)
    .filter(i => i.progress && i.progress.duration && i.progress.time > 5 && !i.progress.watched || (i.type === "series" && i.nextVideo))
    .sort((a, b) => (b.lastWatched || 0) - (a.lastWatched || 0))
    .slice(0, 30)
    .map(i => ({ ...i, _pct: i.progress ? i.progress.time / i.progress.duration : 0, _badge: i.progress?.label || "" }));
}
