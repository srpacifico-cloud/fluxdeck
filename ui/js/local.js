"use strict";
/* Arquivos locais, arrastar e soltar, links externos */
/* ========== Arquivos locais, arrastar e soltar, links externos ========== */
async function playLocalPath(path) {
  const kind = await invoke("path_kind", { path });
  if (kind === "sub") {                                   // legenda solta durante a reprodução
    if (P.open) { await pcmd("sub-add", path, "select"); toast(_t("Legenda adicionada")); setTimeout(loadTracks, 400); } else setStatus(_t("Abra um vídeo primeiro e solte a legenda nele."));
    return;
  }
  if (kind !== "media") return setStatus(_t("Formato não suportado. Use vídeo, .zip, .7z ou .rar."));
  setStatus(_t("Preparando arquivo…"));
  try {
    const r = await invoke("open_local", { path });
    const meta = { id: "local:" + r.path, type: "movie", name: r.title, poster: "" };
    setStatus("");
    startPlayback({ meta, videoId: meta.id, season: null, episode: null, title: r.title, stream: { url: r.path } });
  } catch (e) { setStatus(_t("Erro: {e}", { e: tm(e) })); }
}
$("#openFile").onclick = async () => {
  try {
    const f = await window.__TAURI__.dialog.open({ multiple: false, title: _t("Abrir vídeo ou arquivo compactado"), filters: [{ name: _t("Vídeo e compactados"), extensions: ["mkv", "mp4", "avi", "webm", "mov", "m4v", "ts", "wmv", "flv", "mpg", "mpeg", "m2ts", "zip", "7z", "rar"] }] });
    if (f) playLocalPath(f);
  } catch (e) { setStatus(_t("Não consegui abrir o seletor: {e}", { e: tm(e) })); }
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
    $("#dlgBody").innerHTML = `<h3 style="margin:0">${_t("Instalar addon?")}</h3><p class="mut" style="word-break:break-all">${esc(url)}</p><div class="row" style="overflow:visible;gap:8px"><button class="primary" id="adOk">${_t("Instalar")}</button><button id="adNo">${_t("Cancelar")}</button></div>`;
    $("#dlg").showModal(); $("#adNo").onclick = () => $("#dlg").close();
    $("#adOk").onclick = async () => {
      $("#dlg").close(); setStatus(_t("Instalando…"));
      try { const a = await loadManifest(url); a.addedAt = Date.now(); if (!addons.some(x => base(x) === base(a))) addons.push(a); saveAddons(); setStatus(`${_t("Addon instalado: {name}", { name: a.manifest.name })}`); location.hash = "#/addons"; }
      catch (e) { setStatus(_t("Não consegui instalar: {e}", { e: tm(e) })); }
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
  return `<div class="panel"><h3 style="margin-top:0">${_t("Integração com o sistema")}</h3>
    <p class="mut small" style="margin-top:0">${_t("Registre o app para abrir links <code>magnet:</code> e <code>stremio://</code> (o navegador passa a abrir o FluxDeck). Isso cria <code>~/.local/share/applications/fluxdeck.desktop</code> e muda o aplicativo padrão desses dois tipos de link. Dá para desfazer aqui mesmo.")}</p>
    <div class="actions"><button id="regH">${_t("Registrar como app padrão de magnet: e stremio://")}</button><button id="unregH" class="ghost">${_t("Remover registro")}</button></div>
    <div class="mut small" id="regState"></div></div>`;
}
async function bindSystem() {
  const draw = async () => { $("#regState").textContent = (await invoke("handlers_registered").catch(() => false)) ? _t("✓ Registrado como app padrão.") : _t("Não registrado."); };
  $("#regH").onclick = async () => {
    const ok = await window.__TAURI__.dialog.confirm(_t("Isto define o FluxDeck como aplicativo padrão para links magnet: e stremio://. Continuar?"), { title: _t("Registrar como app padrão"), kind: "warning" }).catch(() => false);
    if (!ok) return;
    try { await invoke("register_handlers"); setStatus(_t("Registrado.")); } catch (e) { setStatus(_t("Erro: {e}", { e: tm(e) })); } draw();
  };
  $("#unregH").onclick = async () => { try { await invoke("unregister_handlers"); setStatus(_t("Registro removido.")); } catch (e) { setStatus(_t("Erro: {e}", { e: tm(e) })); } draw(); };
  draw();
}
