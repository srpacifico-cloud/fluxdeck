"use strict";
/* Descobrir e Busca */
/* ---------- Descobrir ---------- */
const GENRE_PT = { Action: _k("Ação"), Adventure: _k("Aventura"), Animation: _k("Animação"), Biography: _k("Biografia"), Comedy: _k("Comédia"), Crime: _k("Crime"), Documentary: _k("Documentário"), Drama: _k("Drama"), Family: _k("Família"), Fantasy: _k("Fantasia"), History: _k("História"), Horror: _k("Terror"), Mystery: _k("Mistério"), Romance: _k("Romance"), "Sci-Fi": _k("Ficção científica"), Sport: _k("Esporte"), Thriller: _k("Suspense"), War: _k("Guerra"), Western: _k("Faroeste"), "Reality-TV": _k("Reality"), "Talk-Show": _k("Talk show"), "Game-Show": _k("Game show"), Music: _k("Música"), Musical: _k("Musical"), News: _k("Notícias") };
const catLabel = cat => { const raw = String(cat.name || cat.id || "").trim(); return _t(NAME_PT[raw.toLowerCase()] || raw); };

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
  view.innerHTML = `<h2 class="pagetitle">${_t("Descobrir")}</h2>
    <div class="filters">
      <div class="seg" role="tablist">${types.map(t => `<button role="tab" data-t="${esc(t)}" class="${t === st.type ? "on" : ""}">${esc(_t(TYPE_PT[t] || t))}</button>`).join("")}</div>
      <select id="dCat" class="gsel" title="${_t("Catálogo")}">${catOpts}</select>
      ${genreExtra ? `<select id="dGenre" class="gsel" title="${_t("Gênero")}"><option value="">${_t("Todos os gêneros")}</option>${(genreExtra.options || []).map(g => `<option value="${esc(g)}" ${g === st.genre ? "selected" : ""}>${esc(_t(GENRE_PT[g] || g))}</option>`).join("")}</select>` : ""}
    </div>
    <div class="grid disc" id="dGrid"></div><div class="loadmore"><button id="more" class="glass">${_t("Carregar mais")}</button></div>`;
  const save = () => store.set("discover", st);
  view.querySelectorAll(".seg button").forEach(b => b.onclick = () => { st.type = b.dataset.t; st.idx = 0; st.genre = ""; save(); renderDiscover(); });
  $("#dCat").onchange = e => { st.idx = +e.target.value; st.genre = ""; save(); renderDiscover(); };
  if ($("#dGenre")) $("#dGenre").onchange = e => { st.genre = e.target.value; save(); renderDiscover(); };
  if (!cur) { $("#dGrid").innerHTML = `<div class="empty">${_t("Nenhum catálogo disponível.")}</div>`; $("#more").hidden = true; return; }
  let skip = 0, busy = false;
  const load = async () => {
    if (busy) return; busy = true; setStatus(_t("Carregando…"));
    try {
      const metas = await fetchCatalog(cur.addon, cur.cat, { genre: st.genre, skip: skip || "" });
      metas.forEach(m => $("#dGrid").append(card(m, { rich: true })));
      skip += metas.length;
      $("#more").hidden = !metas.length;
      if (!skip) $("#dGrid").innerHTML = `<div class="empty">${_t("Nada encontrado com esses filtros.")}</div>`;
    } catch (e) { setStatus(_t("Erro: {e}", { e: tm(e) })); }
    busy = false; if (!$("#status").textContent.startsWith(_t("Erro"))) setStatus("");
  };
  $("#more").onclick = load;
  // carrega mais sozinho quando o botão aparece na tela
  if ("IntersectionObserver" in window) new IntersectionObserver(es => { if (es.some(e => e.isIntersecting) && skip) load(); }, { root: view, rootMargin: "300px" }).observe($("#more"));
  load();
}

/* ---------- Busca ---------- */
async function renderSearch([q = ""], token) {
  view.innerHTML = `<h2>${_t("Resultados para “{q}”", { q: esc(q) })}</h2>`;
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
  if (!found) view.innerHTML += `<div class="empty">${_t("Nada encontrado.")}</div>`;
}
$("#q").addEventListener("keydown", e => {
  if (e.key === "Enter" && e.target.value.trim()) location.hash = `#/search/${encodeURIComponent(e.target.value.trim())}`;
});
$("#q").setAttribute("list", "hist");
document.body.insertAdjacentHTML("beforeend", `<datalist id="hist"></datalist>`);
$("#q").addEventListener("focus", () => $("#hist").innerHTML = history.map(h => `<option value="${esc(h)}">`).join(""));
