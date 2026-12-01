"use strict";
/* Reprodução: lista de streams, tela de espera, abrir o player */
/* ---------- Reprodução ---------- */

/* ---------- painel de streams de um episódio ---------- */
let sdToken = 0;
async function openStreamsDialog(meta, v) {
  const token = ++sdToken, title = `${meta.name} T${v.season}E${v.episode}`;
  $("#dlgBody").innerHTML = `<div class="row" style="overflow:visible;gap:10px;align-items:center"><h3 style="margin:0;flex:1">T${v.season}E${v.episode}${v.title ? " — " + esc(v.title) : ""}</h3><button id="sdX">✕</button></div>
    <div class="actions" style="margin:0"><button class="primary" id="sdAuto" disabled>${_t("▶ Reproduzir automaticamente")}</button></div>
    <div id="sdTabs" class="tabs"></div><div class="streams" id="sdList"><div class="mut">${_t("Procurando streams…")}</div></div>`;
  $("#dlg").showModal(); $("#sdX").onclick = () => $("#dlg").close();
  const list = (await fetchStreamsFor(meta.type, v.id)).sort((a, b) => seedsOf(b) - seedsOf(a));
  if (token !== sdToken || !$("#dlg").open) return;
  const play = s => { $("#dlg").close(); startPlayback({ meta, videoId: v.id, season: v.season, episode: v.episode, title, stream: s }); };
  if (!list.length) { $("#sdList").innerHTML = `<div class="mut">${_t("Nenhum stream encontrado para este episódio.")}</div>`; return; }
  $("#sdAuto").disabled = false; $("#sdAuto").onclick = () => play(list[0]);
  let sel = "";
  const draw = () => {
    const addonsIn = [...new Set(list.map(s => s._addon))];
    $("#sdTabs").innerHTML = `<button data-a="" class="${sel ? "" : "on"}">${_t("Todos")}</button>${addonsIn.map(a => `<button data-a="${esc(a)}" class="${sel === a ? "on" : ""}">${esc(a)}</button>`).join("")}`;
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
  setSplash(_t("Procurando peers…"), "");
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
  active = null; $("#player-bar").hidden = true; setStatus(_t("Cancelado."));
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
  setStatus(`${_t("Procurando streams de T{season}E{episode}…", { season: v.season, episode: v.episode })}`);
  const list = await fetchStreamsFor(meta.type, v.id);
  // prefere o mesmo addon/qualidade do episódio anterior, senão o de mais seeds
  const prevKey = Object.values(lastStream).slice(-1)[0];
  const best = [...list].sort((a, b) => seedsOf(b) - seedsOf(a))[0];
  if (!best) { setStatus(_t("Nenhum stream encontrado para o próximo episódio.")); location.hash = `#/detail/series/${encodeURIComponent(meta.id)}`; return; }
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
  if (active || splashOn) { setStatus(_t("Já existe uma reprodução em andamento.")); return; }
  const run = ++playRun, aborted = () => run !== playRun;
  showSplash(meta, title);
  // antes de o torrent existir no app: mostra metadados/peers de qualquer torrent em andamento
  clearInterval(waitTimer);
  waitTimer = setInterval(async () => {
    try {
      const l = await invoke("list_torrents"), t = l[l.length - 1];
      if (t) setSplash(t.totalBytes ? _t("Preparando o vídeo…") : _t("Buscando metadados do torrent…"), `${t.peers ?? 0} ${_t("peers conectados")}`);
    } catch {}
  }, 900);
  const bar = $("#player-bar"); bar.hidden = false;
  $("#pb-title").textContent = title; $("#pb-stats").textContent = _t("Conectando aos peers…"); $("#pb-next").hidden = true;
  try {
    const it = touchLib(meta);
    lastStream[videoId] = stream.infoHash || stream.url; store.set("lastStream", lastStream);
    let url, torrentId = null, pInfo = null;
    const headers = Object.entries(stream.behaviorHints?.proxyHeaders?.request || stream.behaviorHints?.headers || {}).map(([k, v]) => `${k}: ${v}`);
    if (stream.url && !stream.infoHash && !stream.url.startsWith("magnet:")) url = stream.url;
    else {
      const p = await invoke("prepare_stream", { magnet: magnetOf(stream), fileIdx: stream.fileIdx ?? null, season, episode });
      url = p.url; torrentId = p.torrentId; pInfo = p; pendingTorrent = p.torrentId;
      headers.push(...(p.headers || []));   // senha da API local do torrent
      if (aborted()) { invoke("stop_torrent", { id: p.torrentId, deleteFiles: !!settings.deleteAfterPlay }).catch(() => {}); pendingTorrent = null; return; }
      clearInterval(waitTimer); setSplash(_t("Baixando o início do vídeo…"), "");
    }
    if (aborted()) return;
    const subs = await fetchSubs(meta.type, videoId).catch(() => []);
    const prev = it.progress && it.progress.videoId === videoId && !it.watched?.[videoId] ? it.progress.time : 0;
    active = { meta, videoId, season, episode, title, torrentId, key: `${meta.id}|${videoId}` };
    if (castTarget && torrentId != null) {
      $("#pb-stats").textContent = `${_t("Transmitindo para {name}…", { name: castTarget.name })}`;
      await invoke("cast_start", { device: castTarget, torrentId, fileIdx: pInfo.fileIdx, name: pInfo.name, title });
      active.cast = true; castState = { time: 0, duration: 0, paused: false };
      $("#pb-cast").hidden = false;
      if (prev > 5) setTimeout(() => invoke("cast_control", { action: "seek", value: prev }).catch(() => {}), 4000);
      pollCast(); hideSplash();
    } else {
      if (castTarget) setStatus(_t("Transmissão só funciona com torrents; abrindo neste computador."));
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
        const txt = `${_t("⬇ {v} MiB/s · ⬆ {v2} MiB/s ·", { v: s.downMiBs.toFixed(1), v2: s.upMiBs.toFixed(1) })} ${s.peers ?? 0} ${_t("peers · {pct}% de {v} MiB", { pct, v: (s.totalBytes / 1048576).toFixed(0) })}`;
        $("#pb-stats").textContent = txt; $("#vp-net").textContent = txt;
        if (splashOn) setSplash(s.progressBytes ? _t("Baixando o início do vídeo…") : _t("Conectando aos peers…"), txt);
      } catch {}
    }, 1000);
  } catch (e) { hideSplash(); setStatus(_t("Erro: {e}", { e: tm(e) })); bar.hidden = true; active = null; }
}

const handlers = {};
const on = (n, fn) => { handlers[n] = fn; return listen(n, ({ payload }) => fn(payload)); };
on("player-progress", payload => {
  if (!active || payload.key !== active.key) return;
  touchLib(active.meta, { lastWatched: Date.now(), progress: { videoId: active.videoId, time: payload.time, duration: payload.duration, label: active.season != null ? `T${active.season}E${active.episode}` : "" } });
  // aviso de próximo episódio (binge)
  const left = payload.duration - payload.time;
  if (settings.bingeWatching && active.season != null && left < (settings.nextEpisodeSecs || 35)) {
    $("#pb-next").hidden = false; $("#pb-next").textContent = `${_t("Próximo episódio em {left}s", { left: Math.round(left) })}`;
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
          if (a.embedded && !P.nextDismissed) { setStatus(`${_t("Abrindo o próximo episódio: T{season}E{episode}…", { season: nv.season, episode: nv.episode })}`); playEpisodeById(a.meta, nv); }
          else { setStatus(`${_t("Próximo episódio: T{season}E{episode}", { season: nv.season, episode: nv.episode })}`); location.hash = `#/detail/series/${encodeURIComponent(a.meta.id)}`; }
        }
      } catch {}
    }
  }
  saveLib();
  if (a.torrentId != null && settings.deleteAfterPlay) invoke("stop_torrent", { id: a.torrentId, deleteFiles: true }).catch(() => {});
  if (location.hash.startsWith("#/library") || location.hash.startsWith("#/board") || location.hash === "") route();
});
on("player-error", payload => {
  hideSplash(); setStatus(_t("Erro no player: {e}", { e: tm(payload) })); $("#player-bar").hidden = true; active = null; });
