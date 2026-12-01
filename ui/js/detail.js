"use strict";
/* Detalhe de filme/série */
/* ---------- Detalhe ---------- */
async function renderDetail([type, id, flag], token) {
  setStatus(_t("Carregando…"));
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
      <div class="meta">${[meta.releaseInfo || meta.year, meta.runtime, meta.imdbRating && `★ ${meta.imdbRating}`, meta.released && new Date(meta.released).toLocaleDateString(locale())].filter(Boolean).map(esc).join(" · ")}</div>
      <div>${(meta.genres || []).map(g => `<span class="chip">${esc(g)}</span> `).join("")}</div>
      <p>${esc(settings.hideSpoilers && type === "series" && !Object.keys(library[meta.id]?.watched || {}).length ? _t("Sinopse oculta (esconder spoilers).") : (meta.description || ""))}</p>
      ${meta.cast?.length ? `<div class="small mut">${_t("Elenco: {v}", { v: esc(meta.cast.slice(0, 8).join(", ")) })}</div>` : ""}
      ${meta.director?.length ? `<div class="small mut">${_t("Direção: {v}", { v: esc([].concat(meta.director).join(", ")) })}</div>` : ""}
      <div class="actions">
        <button class="primary" id="autoPlay">${_t("▶ Reproduzir")}</button>
        <button id="libBtn">${inLib ? _t("✓ Na biblioteca") : _t("＋ Adicionar à biblioteca")}</button>
        ${trailer ? `<button id="trailerBtn">${_t("🎬 Trailer")}</button>` : ""}
        ${type === "movie" ? `<button id="watchedBtn">${library[meta.id]?.watched?.[meta.id] ? _t("Marcar como não visto") : _t("Marcar como visto")}</button>` : ""}
      </div>
    </div></div></div>
    <div id="epSec"></div><div id="streamSec"><h3>Streams</h3><div id="streamTabs"></div><div class="streams" id="streams"><div class="mut">${_t("Procurando streams…")}</div></div></div>`;
  if (type === "series") $("#streamSec").hidden = true;   // em séries os streams abrem ao clicar no episódio
  $("#libBtn").onclick = () => { if (library[meta.id]) removeFromLibrary(meta.id); else touchLib(meta); saveLib(); renderDetail([type, id], navToken); };
  if (trailer) $("#trailerBtn").onclick = () => invoke("play", { url: `https://www.youtube.com/watch?v=${trailer}`, title: `${_t("{name} — trailer", { name: meta.name })}`, start: 0, subtitles: [], key: "" });
  if ($("#watchedBtn")) $("#watchedBtn").onclick = () => { const it = touchLib(meta); it.watched[meta.id] = !it.watched[meta.id]; saveLib(); renderDetail([type, id], navToken); };

  let videoId = meta.id, season = null, episode = null, title = meta.name;
  if (type === "series" && (meta.videos || []).length) {
    const vids = meta.videos.filter(v => v.season != null).sort((a, b) => a.season - b.season || (a.episode ?? a.number) - (b.episode ?? b.number));
    const seasons = [...new Set(vids.map(v => v.season))];
    const lib = library[meta.id];
    let selSeason = lib?.nextVideo?.season ?? seasons.find(s => s > 0) ?? seasons[0];
    const drawEps = () => {
      const sec = $("#epSec");
      sec.innerHTML = `<h3>${_t("Episódios")}</h3><div class="tabs">${seasons.map(s => `<button data-s="${s}" class="${s === selSeason ? "on" : ""}">${s === 0 ? _t("Especiais") : _t("Temporada {s}", { s: s })}</button>`).join("")}
        <button id="markSeason" class="ghost">${_t("✓ Marcar temporada como vista")}</button></div><div class="eps"></div>`;
      sec.querySelectorAll(".tabs button[data-s]").forEach(b => b.onclick = () => { selSeason = +b.dataset.s; drawEps(); });
      $("#markSeason").onclick = () => { const it = touchLib(meta); vids.filter(v => v.season === selSeason).forEach(v => it.watched[v.id] = true); saveLib(); drawEps(); };
      vids.filter(v => v.season === selSeason).forEach(v => {
        const n = v.episode ?? v.number;
        const done = !!library[meta.id]?.watched?.[v.id];
        const el = document.createElement("div");
        el.className = "ep" + (done ? " done" : "") + (v.id === videoId ? " sel" : "");
        const spoil = settings.hideSpoilers && !done;
        el.innerHTML = `<span class="n">${n}</span><img class="${spoil ? "blur" : ""}" loading="lazy" src="${esc(v.thumbnail || "")}" alt=""><div class="tt"><b>${esc(spoil ? _t("Episódio {n}", { n }) : (v.title || v.name || _t("Episódio {n}", { n: n })))}</b><span class="mut small">${v.released ? new Date(v.released).toLocaleDateString(locale()) : ""}</span></div><button class="ghost" title="${_t("Marcar visto/não visto")}">${done ? "✓" : "○"}</button>`;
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
    const box = $("#streams"); box.innerHTML = `<div class="mut">${_t("Procurando streams…")}</div>`;
    const sas = addons.filter(a => supports(a, "stream", type, videoId));
    if (!sas.length) { box.innerHTML = `<div class="mut">${_t("Nenhum addon de stream instalado.")}</div>`; return; }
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
    if (!currentStreams.length) { box.innerHTML = `<div class="mut">${_t("Nenhum stream encontrado.")}</div>`; return; }
    const addonsInRes = [...new Set(currentStreams.map(s => s._addon))];
    const sel = drawStreams.sel || "";
    $("#streamTabs").innerHTML = `<div class="tabs"><button data-a="" class="${sel ? "" : "on"}">${_t("Todos")}</button>${addonsInRes.map(a => `<button data-a="${esc(a)}" class="${sel === a ? "on" : ""}">${esc(a)}</button>`).join("")}</div>`;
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
    if (best) startPlayback({ meta, videoId, season, episode, title, stream: best }); else setStatus(_t("Nenhum stream disponível."));
  };
  if (type !== "series" || videoId !== meta.id) loadStreams();
  if (flag === "play") setTimeout(() => $("#autoPlay")?.click(), 500);
}
