"use strict";
/* Trakt */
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
    <p class="mut small" style="margin-top:0">${_t("Crie um app gratuito no Trakt e cole o <b>Client ID</b> abaixo. O <b>Client Secret</b> é opcional: apps novos não recebem um (a página mostra “Not issued”) e o login usa PKCE. Se o seu app tiver um segredo, pode colocar. Tudo fica só neste computador.")}
      <button id="trNew" class="ghost">${_t("Criar app no Trakt ↗")}</button></p>
    <div class="form">
      <label>Client ID</label><input data-k="traktClientId" value="${esc(settings.traktClientId)}" autocomplete="off">
      <label>${_t("Client Secret (opcional)")}</label><input type="password" data-k="traktClientSecret" value="${esc(settings.traktClientSecret)}" autocomplete="off">
      <label>${_t("Conta")}</label><div id="trState" class="mut">${traktOn ? _t("✓ Conectado") : _t("Não conectado")} <button id="trConn" class="${traktOn ? "danger" : "primary"}">${traktOn ? _t("Desconectar") : _t("Conectar")}</button></div>
      <label>${_t("Enviar o que assisto (scrobble)")}</label><div><input type="checkbox" data-k="traktScrobble" ${settings.traktScrobble ? "checked" : ""}></div>
      <label>${_t("Importar ao abrir o app")}</label><div><input type="checkbox" data-k="traktAutoSync" ${settings.traktAutoSync ? "checked" : ""}></div>
    </div>
    <div class="actions"><button id="trImp" ${traktOn ? "" : "disabled"}>${_t("⬇ Importar do Trakt")}</button>
      <button id="trExp" ${traktOn ? "" : "disabled"}>${_t("⬆ Enviar histórico ao Trakt")}</button>
      <label class="mut small"><input type="checkbox" id="trWl"> ${_t("incluir minha biblioteca na lista “quero assistir”")}</label></div></div>`;
}

function bindTrakt() {
  $("#trNew").onclick = () => invoke("open_external", { url: "https://trakt.tv/oauth/applications/new" }).catch(e => setStatus(_t("Erro: {e}", { e: tm(e) })));
  $("#trConn").onclick = async () => {
    if (traktOn) { await invoke("trakt_logout"); traktOn = false; return renderSettings(); }
    try {
      const d = await invoke("trakt_device_start");
      $("#dlgBody").innerHTML = `<h3 style="margin:0">${_t("Conectar ao Trakt")}</h3>
        <p>${_t("Abra <b>{verification_url}</b> e digite o código:", { verification_url: esc(d.verification_url) })}</p>
        <div style="font-size:34px;letter-spacing:6px;font-weight:700;text-align:center">${esc(d.user_code)}</div>
        <div class="row" style="overflow:visible;gap:8px"><button class="primary" id="trOpen">${_t("Abrir trakt.tv/activate")}</button><button id="trCancel">${_t("Cancelar")}</button></div>
        <div class="mut small" id="trWait">${_t("Aguardando você autorizar…")}</div>`;
      $("#dlg").showModal();
      let stop = false; $("#trCancel").onclick = () => { stop = true; $("#dlg").close(); };
      $("#trOpen").onclick = () => invoke("open_external", { url: "https://trakt.tv/activate" }).catch(() => {});
      const end = Date.now() + d.expires_in * 1000; let wait = d.interval * 1000;
      while (!stop && Date.now() < end) {
        await new Promise(r => setTimeout(r, wait));
        if (stop) break;
        const r = await invoke("trakt_device_poll", { deviceCode: d.device_code });
        if (r.status === "slow") wait += 1000;
        if (r.status === "ok") { traktOn = true; $("#dlg").close(); setStatus(_t("Trakt conectado.")); return renderSettings(); }
        if (r.status === "denied" || r.status === "expired") { $("#trWait").textContent = r.status === "denied" ? _t("Você negou o acesso.") : _t("O código expirou. Tente de novo."); return; }
      }
    } catch (e) { $("#dlg").open && $("#dlg").close(); setStatus(_t("Erro: {e}", { e: tm(e) })); }
  };
  $("#trImp").onclick = async () => { setStatus(_t("Importando do Trakt…")); try { const r = await traktImport(); setStatus(`${_t("Importado: {novos} título(s) novos, {vistos} item(ns) marcados como vistos.", { novos: r.novos, vistos: r.vistos })}`); } catch (e) { setStatus(_t("Erro no Trakt: {e}", { e: tm(e) })); } };
  $("#trExp").onclick = async () => { setStatus(_t("Enviando ao Trakt…")); try { const r = await traktExport($("#trWl").checked); setStatus(`${_t("Enviado: {filmes} filme(s) e {series} série(s) com histórico.", { filmes: r.filmes, series: r.series })}`); } catch (e) { setStatus(_t("Erro no Trakt: {e}", { e: tm(e) })); } };
}
