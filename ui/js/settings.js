"use strict";
/* Configurações */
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
  view.innerHTML = `<div class="calhead"><div><h2 class="pagetitle" style="margin:0 0 4px">${_t("Configurações")}</h2><div class="subtitle">${_t("Player, streaming, contas e dados do app")}</div></div></div>
  <div class="panel"><h3 class="ptitle">${_t("Player")}</h3>
    ${group(_t("Idioma"),
      row(_t("Idioma do aplicativo"), _t("Muda os textos do FluxDeck na hora"), sel("uiLang", [["auto", _t("Automático (idioma do sistema)")], ...LANG_LIST.map(l => [l[0], l[1]])]))) +
    group(_t("Reprodução"),
      row(_t("Player"), _t("Onde o vídeo é exibido"), sel("playerMode", [["embedded", _t("Embutido no app")], ["external", _t("mpv externo (janela separada)")]])) +
      row(_t("Decodificação por hardware"), _t("Usa a placa de vídeo para decodificar"), sel("hwdec", [["auto-safe", _t("Automática (segura)")], ["auto", _t("Automática")], ["no", _t("Desativada")], ["vaapi", "VA-API"], ["nvdec", "NVDEC"]])) +
      row(_t("Idioma do áudio"), _t("Faixa escolhida ao abrir o vídeo"), sel("audioLang", [["", _t("Original (faixa padrão do arquivo)")], ...LANGS.map(l => [l[0], l[1]])])) +
      row(_t("Iniciar em tela cheia"), "", chk("fullscreen")))}
    ${group(_t("Legendas"),
      row(_t("Idioma das legendas"), "", sel("subtitleLang", [["off", _t("Desativadas")], ...LANGS.map(l => [l[0], l[1]])])) +
      row(_t("Tamanho da legenda"), _t("Em porcentagem do tamanho padrão"), `${num("subtitleSize", 30, 300)}<span class="unit">%</span>`) +
      row(_t("Cor da legenda"), "", `<span class="swatch" id="subSwatch" style="background:${esc(settings.subtitleColor || "#FFFFFF")}"></span>${txt("subtitleColor")}<input type="color" id="subColorPick" value="${esc(hex)}" title="${_t("Escolher cor")}">`) +
      row(_t("Legenda em negrito"), "", chk("subtitleBold")) +
      `<div class="subprev"><span id="subPrev">${_t("Exemplo de legenda — A rápida raposa marrom")}</span></div>`)}
    ${group(_t("Maratona e avançado"),
      row(_t("Maratonar"), _t("Abre o próximo episódio automaticamente"), chk("bingeWatching")) +
      row(_t("Avisar o próximo episódio"), _t("Segundos antes do fim do episódio"), `${num("nextEpisodeSecs", 5, 120)}<span class="unit">s</span>`) +
      row(_t("Argumentos extras do mpv"), _t("Opções avançadas, separadas por espaço"), txt("mpvExtraArgs", _t("ex.: --deband=yes"))))}
  </div>
  <div class="panel"><h3 class="ptitle">${_t("Servidor de streaming")}</h3>
    ${row(_t("Máximo de peers"), _t("Reinicie o app para aplicar"), num("peerLimit", 20, 5000))}
    ${row(_t("Apagar arquivos após assistir"), _t("Libera espaço quando o vídeo termina"), chk("deleteAfterPlay"))}
    <div class="cachebox">
      <div class="cachehead"><b>${_t("Cache de downloads")}</b><span>${_t("A pasta nova vale a partir do próximo vídeo")}</span></div>
      <div class="cachestats">
        <div class="stat"><span>${_t("Em uso")}</span><b>${fmtBytes(cs)}</b></div>
        <div class="stat"><span>${_t("Torrents ativos")}</span><b>${tors.length}</b></div>
        <div class="stat wide"><span>${_t("Pasta de cache")}</span><b title="${esc(settings.downloadDir || "")}">${esc(settings.downloadDir || _t("Pasta temporária do sistema"))}</b></div>
      </div>
      <div class="cachedir"><input data-k="downloadDir" id="cacheDir" placeholder="${_t("(padrão: pasta temporária do sistema)")}" value="${esc(settings.downloadDir)}"><button id="pickDir">${_t("Escolher…")}</button><button id="resetDir" class="ghost">${_t("Padrão")}</button></div>
      <div class="cacheact"><button id="clearCache" class="danger">${_t("Limpar cache")}</button></div>
    </div>
  </div>
  <div class="panel"><h3 class="ptitle">${_t("Interface")}</h3>
    ${row(_t("Esconder spoilers"), _t("Borra imagens e títulos de episódios que você ainda não viu"), chk("hideSpoilers"))}
    ${row(_t("Avisar de episódios novos"), _t("Das séries da sua biblioteca"), chk("notifyEpisodes"))}
  </div>
  ${translatePanel(settings)}
  ${traktPanel(settings)}
  ${systemPanel()}
  ${syncPanel(settings)}
  <div class="panel"><h3 class="ptitle">${_t("Dados")}</h3>
    <div class="actions" style="margin:0"><button id="exp">${_t("Exportar biblioteca + addons")}</button> <button id="imp">${_t("Importar")}</button>
    <button class="danger" id="clrHist">${_t("Limpar histórico de busca")}</button></div><input type="file" id="impFile" hidden accept=".json"></div>`;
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
    try { await invoke("set_settings", { settings }); setStatus(_t("Salvo.")); if (k === "uiLang") { setLang(settings.uiLang); castLabel(); renderSettings(); return; } if (k === "downloadDir" || k === "syncDir") { if (k === "syncDir" && settings.syncDir) await syncNow(true).catch(e => setStatus(_t("Erro: {e}", { e: tm(e) }))); renderSettings(); } }
    catch (e) { setStatus(_t("Erro: {e}", { e: tm(e) })); settings = await invoke("get_settings"); }
  });
  $("#pickDir").onclick = async () => {
    try {
      const dir = await window.__TAURI__.dialog.open({ directory: true, multiple: false, defaultPath: settings.downloadDir || undefined, title: _t("Pasta de cache dos downloads") });
      if (dir) { $("#cacheDir").value = dir; $("#cacheDir").dispatchEvent(new Event("change")); }
    } catch (e) { setStatus(_t("Não consegui abrir o seletor: {e}", { e: tm(e) })); }
  };
  $("#resetDir").onclick = () => { $("#cacheDir").value = ""; $("#cacheDir").dispatchEvent(new Event("change")); };
  bindTrakt(); bindSync(); bindSystem(); bindTranslate();
  $("#clearCache").onclick = async () => { await invoke("clear_cache"); renderSettings(); };
  $("#clrHist").onclick = () => { history = []; store.set("searchHistory", []); setStatus(_t("Histórico limpo.")); };
  $("#exp").onclick = () => {
    const a = document.createElement("a");
    a.href = URL.createObjectURL(new Blob([JSON.stringify({ addons, library, lastStream }, null, 1)], { type: "application/json" }));
    a.download = "fluxdeck-backup.json"; a.click();
  };
  $("#imp").onclick = () => $("#impFile").click();
  $("#impFile").onchange = async e => {
    try { const d = JSON.parse(await e.target.files[0].text()); if (d.addons) { addons = d.addons; saveAddons(); } if (d.library) { library = d.library; saveLib(); } setStatus(_t("Importado.")); } catch (err) { setStatus(_t("Arquivo inválido: {e}", { e: tm(err) })); }
  };
}
