"use strict";
/* ===== Player embutido (libmpv por baixo da interface) — controles estilo Stremio ===== */
const vp = $("#vp");
const VI = {"play": "<svg class=\"vi-ic\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.75\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><polygon points=\"6 3 20 12 6 21 6 3\"/></svg>", "pause": "<svg class=\"vi-ic\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.75\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><rect x=\"14\" y=\"4\" width=\"4\" height=\"16\" rx=\"1\"/><rect x=\"6\" y=\"4\" width=\"4\" height=\"16\" rx=\"1\"/></svg>", "vol2": "<svg class=\"vi-ic\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.75\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><polygon points=\"11 5 6 9 2 9 2 15 6 15 11 19 11 5\"/><path d=\"M15.54 8.46a5 5 0 0 1 0 7.07\"/><path d=\"M19.07 4.93a10 10 0 0 1 0 14.14\"/></svg>", "vol1": "<svg class=\"vi-ic\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.75\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><polygon points=\"11 5 6 9 2 9 2 15 6 15 11 19 11 5\"/><path d=\"M15.54 8.46a5 5 0 0 1 0 7.07\"/></svg>", "volx": "<svg class=\"vi-ic\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.75\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><polygon points=\"11 5 6 9 2 9 2 15 6 15 11 19 11 5\"/><line x1=\"22\" x2=\"16\" y1=\"9\" y2=\"15\"/><line x1=\"16\" x2=\"22\" y1=\"9\" y2=\"15\"/></svg>", "max": "<svg class=\"vi-ic\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.75\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><path d=\"M8 3H5a2 2 0 0 0-2 2v3\"/><path d=\"M21 8V5a2 2 0 0 0-2-2h-3\"/><path d=\"M3 16v3a2 2 0 0 0 2 2h3\"/><path d=\"M16 21h3a2 2 0 0 0 2-2v-3\"/></svg>", "min": "<svg class=\"vi-ic\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.75\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><path d=\"M8 3v3a2 2 0 0 1-2 2H3\"/><path d=\"M21 8h-3a2 2 0 0 1-2-2V3\"/><path d=\"M3 16h3a2 2 0 0 1 2 2v3\"/><path d=\"M16 21v-3a2 2 0 0 1 2-2h3\"/></svg>", "gauge": "<svg class=\"vi-ic\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.75\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><path d=\"m12 14 4-4\"/><path d=\"M3.34 19a10 10 0 1 1 17.32 0\"/></svg>"};
const VI_LG = {"play": "<svg class=\"vi-ic lg\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.75\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><polygon points=\"6 3 20 12 6 21 6 3\"/></svg>", "pause": "<svg class=\"vi-ic lg\" viewBox=\"0 0 24 24\" fill=\"none\" stroke=\"currentColor\" stroke-width=\"1.75\" stroke-linecap=\"round\" stroke-linejoin=\"round\"><rect x=\"14\" y=\"4\" width=\"4\" height=\"16\" rx=\"1\"/><rect x=\"6\" y=\"4\" width=\"4\" height=\"16\" rx=\"1\"/></svg>"};
const fmtTitle = t => String(t || "").replace(/\s+T(\d+)E(\d+)$/, " — T$1:E$2");

const P = { open: false, time: 0, dur: 0, pause: false, vol: +(localStorage.vol ?? 100), mute: false, speed: 1, buffering: false, seeking: false,
            aid: "auto", sid: "no", subDelay: 0, cache: 0, tracks: [], ctx: null, idleTimer: null, nextTimer: null, nextDismissed: false, onlineSubs: null };
const setHTML = (el, html) => { if (el._h !== html) { el.innerHTML = html; el._h = html; } };
const fmt = s => { s = Math.max(0, Math.floor(s || 0)); const h = Math.floor(s / 3600), m = Math.floor(s / 60) % 60, sec = s % 60; return (h ? h + ":" + String(m).padStart(2, "0") : m) + ":" + String(sec).padStart(2, "0"); };
let embeddedOk = null;
const embeddedReady = async () => { if (embeddedOk) return true; embeddedOk = await invoke("player_ready").catch(() => false); return embeddedOk; };
const pset = (name, value) => invoke("player_set", { name, value }).catch(e => toast(_t("Erro: {e}", { e: tm(e) })));
const pcmd = (...args) => invoke("player_cmd", { args: args.map(String) }).catch(e => toast(_t("Erro: {e}", { e: tm(e) })));

function toast(t, ms = 1400) {
  const el = $("#vp-toast"); el.textContent = t; el.classList.add("on");
  clearTimeout(toast.t); toast.t = setTimeout(() => el.classList.remove("on"), ms);
}

/* ---------- abrir / fechar ---------- */
async function openEmbedded(req) {
  // req: { url, title, start, subs, key, ctx: { meta, videoId, season, episode, prevVideo, nextVideo } }
  Object.assign(P, { open: true, time: 0, dur: 0, pause: false, buffering: true, aid: "auto", sid: "no", tracks: [], ctx: req.ctx, nextDismissed: false, onlineSubs: null, subDelay: 0, cache: 0, started: false, url: req.url, headers: req.headers || [] });
  document.body.classList.add("playing"); vp.hidden = false; vp.classList.remove("idle"); subPosNow = null;
  $("#vp-title").textContent = fmtTitle(req.title); $("#vp-next").hidden = true; $("#vp-menu").hidden = true; $("#vp-spin").hidden = false;
  $("#vp-prev").style.display = req.ctx?.prevVideo ? "" : "none"; $("#vp-nextep").style.display = req.ctx?.nextVideo ? "" : "none";
  drawControls(); bumpIdle();
  await invoke("player_set", { name: "volume", value: P.vol }).catch(() => {});
  await invoke("media_meta", { title: req.title, cover: req.ctx?.meta?.poster || null }).catch(() => {});
  await invoke("player_load", { url: req.url, title: req.title, start: req.start || 0, key: req.key, subtitles: req.subs || [], headers: req.headers || [] });
}

function closeEmbeddedUI() {
  if (!P.open) return;
  P.open = false; clearTimeout(P.idleTimer); clearTimeout(P.nextTimer);
  vp.hidden = true; document.body.classList.remove("playing"); $("#vp-menu").hidden = true; fs = false;
  invoke("set_fullscreen", { on: false }).catch(() => {});
}

// sair pelo usuário: para o mpv e fecha pelo mesmo caminho do fim normal (salva progresso, scrobble, limpa torrent)
async function exitPlayer() {
  if (!P.open) return;
  await invoke("player_stop").catch(() => {});
  const a = active;
  closeEmbeddedUI();
  if (a && handlers["player-closed"]) handlers["player-closed"]({ key: a.key, time: P.time, duration: P.dur, ended: false });
}

/* ---------- eventos do mpv ---------- */
listen("mpv-prop", ({ payload: { name, value } }) => {
  if (!P.open) return;
  switch (name) {
    case "time-pos": P.time = value ?? P.time; if (!P.started && value > 0) { P.started = true; hideSplash(); } break;
    case "duration": P.dur = value ?? 0; break;
    case "pause": P.pause = !!value; break;
    case "volume": P.vol = value ?? P.vol; break;
    case "mute": P.mute = !!value; break;
    case "speed": P.speed = value ?? 1; break;
    case "paused-for-cache": P.buffering = !!value; break;
    case "seeking": P.seeking = !!value; break;
    case "aid": P.aid = value; break;
    case "sid": P.sid = value; break;
    case "sub-delay": P.subDelay = value ?? 0; break;
    case "demuxer-cache-time": P.cache = value ?? 0; break;
    case "track-list/count": loadTracks(); break;
  }
  drawControls();
});
listen("mpv-loaded", async () => { if (P.open) { P.buffering = false; await loadTracks(); pickPreferredTracks(); drawControls(); subPosNow = null; applySubPos(true); autoSubs(); } });
listen("player-closed", () => { if (P.open) closeEmbeddedUI(); });   // fim do arquivo (o app.js cuida do resto)

async function loadTracks() { try { P.tracks = await invoke("player_tracks"); } catch { P.tracks = []; } if (!$("#vp-menu").hidden) drawMenu(P.menu); }

// aplica as preferências de idioma das Configurações quando o arquivo abre
let prefApplied = "";
function pickPreferredTracks() {
  const key = (P.ctx?.videoId || "") + "|" + P.tracks.length;
  if (prefApplied === key) return; prefApplied = key;
  const lang = l => (l || "").toLowerCase();
  const audios = P.tracks.filter(t => t.type === "audio");
  if (settings.audioLang && audios.length > 1) {
    const want = langAliases(settings.audioLang), t = audios.find(t => want.includes(lang(t.lang)));
    if (t && !t.selected) pset("aid", t.id);
  }
  const subs = P.tracks.filter(t => t.type === "sub");
  if (settings.subtitleLang === "off") return pset("sid", "no");
  const want = langAliases(settings.subtitleLang || "por");
  const cands = subs.filter(t => want.includes(lang(t.lang)));
  const t = cands.find(t => !t.forced) || cands[0];
  if (t && !t.selected) pset("sid", t.id);
}


/* ---------- tradução automática de legendas ---------- */
const tgtCode = () => (settings.subtitleLang && settings.subtitleLang !== "off" ? settings.subtitleLang : "por");
const tgtName = () => (LANGS.find(l => l[0] === tgtCode()) || [0, tgtCode()])[1];
const engineName = () => settings.translateEngine === "deepl" ? "DeepL" : settings.translateEngine === "ai" ? ({ claude: "Claude", gemini: "Gemini", gpt: "GPT", deepseek: "DeepSeek", ollama: _t("Ollama (local)") }[settings.aiProvider] || "IA") : "Google";

// legendas de texto embutidas no arquivo (as de imagem, como PGS/DVD, não dá para traduzir); `index` é a ordem entre as legendas do arquivo
const BITMAP_SUBS = ["hdmv_pgs_subtitle", "pgssub", "dvd_subtitle", "dvdsub", "dvb_subtitle", "dvbsub", "xsub", "vobsub"];
function embeddedSubs() {
  return (P.tracks || []).filter(t => t.type === "sub" && !t.external).map((t, index) => ({ ...t, index }))
    .filter(t => !BITMAP_SUBS.includes((t.codec || "").toLowerCase()));
}
// qual legenda serve de origem: a online em inglês; senão a primeira online que não seja do idioma de destino;
// senão uma legenda de texto embutida no vídeo (inglês de preferência)
function pickTranslateSource() {
  const want = langAliases(tgtCode()), list = (P.onlineSubs || []).filter(s => !want.includes((s.lang || "").toLowerCase()));
  const en = langAliases("eng");
  const online = list.find(s => en.includes((s.lang || "").toLowerCase())) || list[0];
  if (online) return online;
  const emb = embeddedSubs().filter(t => !want.includes((t.lang || "").toLowerCase()));
  const pick = emb.find(t => en.includes((t.lang || "").toLowerCase()) && !t.forced) || emb.find(t => !t.forced) || emb[0];
  return pick ? { embedded: true, index: pick.index, lang: pick.lang || "", title: pick.title || "" } : null;
}
async function translateSub(src, quiet = false) {
  if (P.translating || !src) return;
  P.translating = true; P.trPct = 0; P.trKey = String(Date.now());
  const code = tgtCode(), name = tgtName();
  if (!quiet) toast(`${_t("Traduzindo a legenda para {name}…", { name })}`, 2200);
  try {
    let url = src.url;
    if (src.embedded) {
      toast(_t("Extraindo a legenda do vídeo…"), 4000);
      url = await invoke("extract_embedded_sub", { url: P.url, subIndex: src.index, headers: P.headers || [], key: P.trKey });
      if (!P.open) return;
    }
    const r = await invoke("translate_subtitle", { url, target: code, title: P.ctx?.meta?.name || "", key: P.trKey, force: false });
    if (!P.open) return;
    await pcmd("sub-add", r.path, "select", `${name} (traduzida)`, code);
    toast(r.cached ? _t("Legenda traduzida carregada (já estava pronta)") : `${_t("Legenda traduzida para {name} pronta", { name })}`, 2800);
    setTimeout(loadTracks, 500);
  } catch (e) { if (P.open) toast(_t("Tradução falhou: {e}", { e: tm(e) }), 6000); }
  finally { P.translating = false; if (P.open && !$("#vp-menu").hidden && P.menu === "subs") drawMenu("subs"); }
}
const cancelTranslate = () => { invoke("translate_cancel", { key: P.trKey }).catch(() => {}); toast(_t("Cancelando a tradução…"), 1500); };
listen("translate-progress", ({ payload }) => {
  if (!P.open || payload.key !== P.trKey) return;
  P.trPct = Math.round(payload.done / Math.max(1, payload.total) * 100);
  toast(`${_t("Traduzindo a legenda… {trPct}%", { trPct: P.trPct })}`, 1600);
  const b = document.querySelector("#vp-menu .trbtn span"); if (b) b.textContent = `${_t("Traduzindo… {trPct}% (clique para cancelar)", { trPct: P.trPct })}`;
});

// ao abrir o vídeo: usa a legenda online no seu idioma, ou (se ligado) traduz sozinho
async function autoSubs() {
  if (!P.ctx || settings.subtitleLang === "off") return;
  const want = langAliases(tgtCode()), keyAtStart = P.ctx.videoId;
  await new Promise(r => setTimeout(r, 1500));
  await loadTracks();
  if (!P.open || P.ctx?.videoId !== keyAtStart) return;
  if (P.tracks.some(t => t.type === "sub" && want.includes((t.lang || "").toLowerCase()))) return;       // o arquivo já tem
  const online = await fetchAllSubs().catch(() => []);
  if (!P.open || P.ctx?.videoId !== keyAtStart) return;
  P.onlineSubs = online;
  const mine = online.find(s => want.includes((s.lang || "").toLowerCase()));
  if (mine) { await pcmd("sub-add", mine.url, "select", tgtName(), mine.lang); setTimeout(loadTracks, 500); return; }
  if (settings.translateAuto && settings.translateEngine && settings.translateEngine !== "off") translateSub(pickTranslateSource(), true);
}

/* ---------- desenho dos controles ---------- */
function drawControls() {
  if (!P.open) return;
  $("#vp-cur").textContent = fmt(P.time); $("#vp-dur").textContent = fmt(P.dur);
  const pct = P.dur ? Math.min(100, P.time / P.dur * 100) : 0;
  $("#vp-prog").style.width = pct + "%"; $("#vp-buf").style.width = (P.dur ? Math.min(100, Math.max(P.cache, P.time) / P.dur * 100) : 0) + "%";
  setHTML($("#vp-pp"), P.pause ? VI_LG.play : VI_LG.pause); $("#vp-pp").title = P.pause ? _t("Reproduzir (espaço)") : _t("Pausar (espaço)");
  vp.classList.toggle("paused", P.pause && !P.buffering);
  setHTML($("#vp-mute"), P.mute || P.vol === 0 ? VI.volx : P.vol < 50 ? VI.vol1 : VI.vol2);
  if (document.activeElement !== $("#vp-vol")) $("#vp-vol").value = P.mute ? 0 : P.vol;
  setHTML($("#vp-spd"), `${VI.gauge}<b>${(P.speed % 1 ? P.speed.toFixed(2).replace(/0$/, "") : P.speed)}×</b>`);
  setHTML($("#vp-fs"), fs ? VI.min : VI.max);
  $("#vp-spin").hidden = !(P.buffering || P.seeking) || P.pause;
  // aviso do próximo episódio
  const left = P.dur - P.time, c = P.ctx;
  if (c?.nextVideo && settings.bingeWatching && P.dur > 60 && left < (settings.nextEpisodeSecs || 35) && !P.nextDismissed) {
    $("#vp-next").hidden = false; $("#vp-next-t").textContent = `${_t("Próximo episódio: T{season}E{episode} — em {v}s", { season: c.nextVideo.season, episode: c.nextVideo.episode, v: Math.max(0, Math.round(left)) })}`;
  } else $("#vp-next").hidden = true;
}
$("#vp-vol").oninput = e => { const v = +e.target.value; P.vol = v; localStorage.vol = v; pset("volume", v); if (P.mute) { P.mute = false; pset("mute", false); } drawControls(); };

/* ---------- ações ---------- */
const togglePause = () => { P.pause = !P.pause; pset("pause", P.pause); drawControls(); };
const seekBy = s => { pcmd("seek", s, "relative"); toast((s > 0 ? "+" : "") + s + "s"); };
const seekTo = t => { P.time = t; pcmd("seek", t, "absolute"); drawControls(); };
const setVol = v => { v = Math.max(0, Math.min(130, v)); P.vol = v; localStorage.vol = v; pset("volume", v); toast(_t("Volume {v}%", { v: Math.round(v) })); drawControls(); };
const toggleMute = () => { P.mute = !P.mute; pset("mute", P.mute); drawControls(); };
let fs = false;
const toggleFs = async () => { try { fs = await invoke("toggle_fullscreen"); } catch (e) { toast(_t("Tela cheia: {e}", { e: tm(e) })); } drawControls(); applySubPos(); };
const SPEEDS = [0.5, 0.75, 1, 1.25, 1.5, 1.75, 2];
const setSpeed = s => { P.speed = s; pset("speed", s); toast(_t("Velocidade {s}×", { s })); drawControls(); };

function playOther(v) {
  if (!v || !P.ctx) return;
  const c = P.ctx; exitPlayer().then(() => playEpisodeById(c.meta, v));
}
$("#vp-prev").onclick = () => playOther(P.ctx?.prevVideo);
$("#vp-nextep").onclick = () => playOther(P.ctx?.nextVideo);
$("#vp-next-go").onclick = () => playOther(P.ctx?.nextVideo);
$("#vp-next-x").onclick = () => { P.nextDismissed = true; $("#vp-next").hidden = true; };
$("#vp-pp").onclick = togglePause; $("#vp-b10").onclick = () => seekBy(-10); $("#vp-f10").onclick = () => seekBy(10);
$("#vp-mute").onclick = toggleMute; $("#vp-fs").onclick = toggleFs; $("#vp-back").onclick = exitPlayer;

// barra de progresso: clique e arrastar
const bar = $("#vp-bar");
const barPos = e => { const r = bar.getBoundingClientRect(); return Math.max(0, Math.min(1, (e.clientX - r.left) / r.width)); };
let dragging = false;
bar.addEventListener("mousedown", e => { dragging = true; seekTo(barPos(e) * P.dur); });
window.addEventListener("mousemove", e => { if (dragging) seekTo(barPos(e) * P.dur); });
window.addEventListener("mouseup", () => dragging = false);
bar.addEventListener("mousemove", e => { const p = barPos(e); const tip = $("#vp-tip"); tip.style.left = p * 100 + "%"; tip.textContent = fmt(p * P.dur); });

// clique no vídeo: pausa; duplo clique: tela cheia
let clickT = null;
vp.addEventListener("click", e => {
  if (e.target !== vp) return;
  if (!$("#vp-menu").hidden) { $("#vp-menu").hidden = true; return; }
  if (clickT) { clearTimeout(clickT); clickT = null; toggleFs(); } else clickT = setTimeout(() => { clickT = null; togglePause(); }, 230);
});

/* ---------- menus: legendas, áudio, velocidade ---------- */
const trackLabel = t => {
  const l = LANGS.find(x => langAliases(x[0]).includes((t.lang || "").toLowerCase()));
  return `${l ? l[1] : t.lang || _t("Desconhecido")}${t.title ? " — " + t.title : ""}${t.forced ? _t(" (forçada)") : ""}${t.external ? " ↗" : ""}`;
};
function menuBtn(label, sel, fn, extra = "") { const b = document.createElement("button"); b.className = sel ? "sel" : ""; b.innerHTML = `<span>${esc(label)}</span><span>${sel ? "✓" : esc(extra)}</span>`; b.onclick = fn; return b; }

async function drawMenu(kind) {
  P.menu = kind; const m = $("#vp-menu"); m.hidden = false; m.innerHTML = "";
  if (kind === "audio") {
    m.insertAdjacentHTML("beforeend", _t("<h4>Áudio</h4>"));
    const list = P.tracks.filter(t => t.type === "audio");
    if (!list.length) m.insertAdjacentHTML("beforeend", `<div class="mut small" style="padding:8px 10px">${_t("Nenhuma faixa de áudio.")}</div>`);
    list.forEach(t => m.append(menuBtn(trackLabel(t), t.selected, async () => { await pset("aid", t.id); setTimeout(loadTracks, 200); }, `${(t.codec || "").toUpperCase()}${t.channels ? " " + t.channels + "ch" : ""}`)));
    m.insertAdjacentHTML("beforeend", `<h4>${_t("Sincronia do áudio")}</h4>`);
    adjRow(m, _t("Atraso"), () => (P.audioDelay || 0), d => { P.audioDelay = Math.round(((P.audioDelay || 0) + d) * 10) / 10; pset("audio-delay", P.audioDelay); drawMenu("audio"); }, 0.1, "s");
  } else if (kind === "subs") {
    m.insertAdjacentHTML("beforeend", _t("<h4>Legendas</h4>"));
    const list = P.tracks.filter(t => t.type === "sub");
    m.append(menuBtn(_t("Desativadas"), !list.some(t => t.selected), async () => { await pset("sid", "no"); setTimeout(loadTracks, 200); }));
    list.forEach(t => m.append(menuBtn(trackLabel(t), t.selected, async () => { await pset("sid", t.id); setTimeout(loadTracks, 200); }, (t.codec || "").toUpperCase())));
    m.insertAdjacentHTML("beforeend", _t("<h4>Ajustes</h4>"));
    adjRow(m, _t("Atraso"), () => P.subDelay || 0, d => { const v = Math.round(((P.subDelay || 0) + d) * 10) / 10; pset("sub-delay", v); P.subDelay = v; drawMenu("subs"); }, 0.1, "s");
    adjRow(m, _t("Tamanho"), () => P.subScale ?? (settings.subtitleSize || 100) / 100, d => { P.subScale = Math.max(0.3, Math.round(((P.subScale ?? (settings.subtitleSize || 100) / 100) + d) * 100) / 100); pset("sub-scale", P.subScale); drawMenu("subs"); }, 0.1, "×");
    adjRow(m, _t("Posição"), () => P.subPos ?? 100, d => { P.subPos = Math.max(40, Math.min(100, (P.subPos ?? 100) + d)); subPosNow = null; applySubPos(true); drawMenu("subs"); }, 5, "%");
    // legendas online (addons de legendas, p.ex. OpenSubtitles)
    m.insertAdjacentHTML("beforeend", `<h4>${_t("Legendas online")}</h4><div class="mut small" id="osLoad" style="padding:4px 10px">${_t("Buscando…")}</div>`);
    if (!P.onlineSubs) P.onlineSubs = await fetchAllSubs().catch(() => []);
    const box = $("#osLoad"); if (!box) return;
    box.remove();
    if (!P.onlineSubs.length) m.insertAdjacentHTML("beforeend", `<div class="mut small" style="padding:4px 10px">${_t("Nenhuma legenda online encontrada.")}</div>`);
    const byLang = {}; P.onlineSubs.forEach(s => (byLang[s.lang] ||= []).push(s));
    const prefer = langAliases(settings.subtitleLang || "por");
    Object.entries(byLang).sort(([a], [b]) => (prefer.includes(b.toLowerCase()) ? 1 : 0) - (prefer.includes(a.toLowerCase()) ? 1 : 0)).forEach(([lg, arr]) => {
      const l = LANGS.find(x => langAliases(x[0]).includes(lg.toLowerCase()));
      m.append(menuBtn(`${l ? l[1] : lg} (${arr.length})`, false, async () => { await pcmd("sub-add", arr[0].url, "select", arr[0].id || "online", lg); toast(_t("Legenda carregada")); setTimeout(loadTracks, 400); }, "＋"));
    });
    // tradução automática
    if (settings.translateEngine && settings.translateEngine !== "off") {
      m.insertAdjacentHTML("beforeend", `<h4>${_t("Tradução automática")}</h4>`);
      const src = pickTranslateSource();
      const b = menuBtn(P.translating ? `${_t("Traduzindo…")} ${P.trPct || 0}${_t("% (clique para cancelar)")}` : `${_t("Traduzir para {v}", { v: tgtName() })}`, false, () => (P.translating ? cancelTranslate() : translateSub(src)), engineName());
      b.classList.add("trbtn");
      if (!src && !P.translating) { b.disabled = true; b.style.opacity = ".5"; b.title = _t("Não há legenda online nem de texto no vídeo para usar como origem"); }
      m.append(b);
      m.insertAdjacentHTML("beforeend", `<div class="mut small" style="padding:2px 10px 6px">${src ? `${_t("Origem:")} ${esc((LANGS.find(l => langAliases(l[0]).includes((src.lang || "").toLowerCase())) || [0, src.lang || "?"])[1])}${src.embedded ? ` ${_t("(embutida no vídeo)")}` : ""}. ` : ""}${settings.translateEngine === "ai" && settings.aiProvider === "ollama" ? _t("A tradução roda no seu computador.") : `${_t("O texto vai para {v}.", { v: esc(engineName()) })}`}</div>`);
    }
  } else if (kind === "speed") {
    m.insertAdjacentHTML("beforeend", _t("<h4>Velocidade</h4>"));
    SPEEDS.forEach(s => m.append(menuBtn(s + "×", Math.abs(P.speed - s) < 0.01, () => { setSpeed(s); $("#vp-menu").hidden = true; })));
  }
}
function adjRow(m, label, get, step, size, unit) {
  const d = document.createElement("div"); d.className = "adj";
  d.innerHTML = `<span>${label}</span><button>−</button><b style="min-width:62px;text-align:center">${(+get()).toFixed(unit === "%" ? 0 : 1)}${unit}</b><button>+</button>`;
  const [minus, plus] = d.querySelectorAll("button"); minus.onclick = () => step(-size); plus.onclick = () => step(size);
  m.append(d);
}
async function fetchAllSubs() {
  const c = P.ctx; if (!c) return [];
  const type = c.meta.type, sas = addons.filter(a => supports(a, "subtitles", type, c.videoId));
  const res = await Promise.all(sas.map(a => getJSON(`${base(a)}/subtitles/${type}/${encodeURIComponent(c.videoId)}.json`).then(j => j.subtitles || []).catch(() => [])));
  return res.flat().filter(s => s.url && s.lang);
}
const toggleMenu = k => { if (!$("#vp-menu").hidden && P.menu === k) $("#vp-menu").hidden = true; else drawMenu(k); bumpIdle(); };
$("#vp-subs").onclick = () => toggleMenu("subs"); $("#vp-aud").onclick = () => toggleMenu("audio"); $("#vp-spd").onclick = () => toggleMenu("speed");

/* ---------- esconder controles quando parado o mouse ---------- */
// posição da legenda: sobe o suficiente para a barra flutuante não ficar por cima e volta quando os controles somem
let subPosNow = null, subAnim = null;
function subLiftPct() {
  const bar = $("#vp-bottom").getBoundingClientRect(), H = window.innerHeight || 1;
  return Math.max(0, (H - bar.top) / H * 100 - 2);     // % da altura ocupada pela barra, menos a margem que a legenda já tem
}
function applySubPos(instant = false) {
  if (!P.open) return;
  const base = P.subPos ?? 100, visible = !vp.classList.contains("idle");
  const target = Math.max(35, Math.round(base - (visible ? subLiftPct() : 0)));
  if (subPosNow === target) return;
  clearInterval(subAnim);
  const from = subPosNow ?? base, steps = instant ? 1 : 6; let i = 0;
  subAnim = setInterval(() => {
    i++; const v = Math.round(from + (target - from) * i / steps);
    invoke("player_set", { name: "sub-pos", value: v }).catch(() => {});
    subPosNow = v; if (i >= steps) { clearInterval(subAnim); subPosNow = target; }
  }, 40);
}

function bumpIdle() { const was = vp.classList.contains("idle"); vp.classList.remove("idle"); if (was) applySubPos(); clearTimeout(P.idleTimer); P.idleTimer = setTimeout(() => { if ($("#vp-menu").hidden) { vp.classList.add("idle"); applySubPos(); } }, 3000); }
vp.addEventListener("mousemove", bumpIdle); vp.addEventListener("mousedown", bumpIdle);

/* ---------- atalhos (como no Stremio) ---------- */
let resizeT = null;
window.addEventListener("resize", () => { clearTimeout(resizeT); resizeT = setTimeout(() => { if (P.open) { subPosNow = null; applySubPos(true); } }, 200); });

document.addEventListener("keydown", e => {
  if (!P.open) return;
  if (e.target.tagName === "INPUT" && e.target.type !== "range") return;
  const k = e.key; let used = true;
  if (k === " " || k === "k") togglePause();
  else if (k === "ArrowLeft") seekBy(e.shiftKey ? -60 : -10);
  else if (k === "ArrowRight") seekBy(e.shiftKey ? 60 : 10);
  else if (k === "ArrowUp") setVol(P.vol + 5);
  else if (k === "ArrowDown") setVol(P.vol - 5);
  else if (k === "m") { toggleMute(); toast(P.mute ? _t("Mudo") : _t("Som")); }
  else if (k === "f") toggleFs();
  else if (k === "c") toggleMenu("subs");
  else if (k === "a") toggleMenu("audio");
  else if (k === "]") setSpeed(Math.min(2, Math.round((P.speed + 0.25) * 100) / 100));
  else if (k === "[") setSpeed(Math.max(0.25, Math.round((P.speed - 0.25) * 100) / 100));
  else if (k === "n" && P.ctx?.nextVideo) playOther(P.ctx.nextVideo);
  else if (k === "p" && P.ctx?.prevVideo) playOther(P.ctx.prevVideo);
  else if (k === "z") pset("sub-delay", Math.round((P.subDelay - 0.1) * 10) / 10), toast(_t("Atraso da legenda −0,1s"));
  else if (k === "x") pset("sub-delay", Math.round((P.subDelay + 0.1) * 10) / 10), toast(_t("Atraso da legenda +0,1s"));
  else if (k === "Escape") { if (!$("#vp-menu").hidden) $("#vp-menu").hidden = true; else if (fs) toggleFs(); else exitPlayer(); }
  else used = false;
  if (used) { e.preventDefault(); e.stopImmediatePropagation(); bumpIdle(); }
}, true);
