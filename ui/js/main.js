"use strict";
/* Magnet manual, atalhos de teclado e início do app (carrega por último) */
/* ---------- Magnet manual ---------- */
$("#mag").onclick = () => {
  $("#dlgBody").innerHTML = `<h3 style="margin:0">${_t("Abrir magnet link")}</h3><input id="magIn" placeholder="magnet:?xt=urn:btih:…"><div class="row" style="gap:8px;overflow:visible"><button class="primary" id="magGo">${_t("Reproduzir")}</button><button id="magX">${_t("Fechar")}</button></div>`;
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

/* Se o localStorage veio vazio (WebView limpo) mas existe a cópia em arquivo, restaura e recarrega uma vez. */
async function restoreStore() {
  if (localStorage.getItem("library") || localStorage.getItem("addons2")) return false;
  const saved = await invoke("store_load").catch(() => null);
  if (!saved || !(saved.library || saved.addons2)) return false;
  for (const [k, v] of Object.entries(saved)) if (typeof v === "string") localStorage.setItem(k, v);
  location.reload();
  return true;
}

/* ---------- início ---------- */
(async () => {
  settings = await invoke("get_settings").catch(() => ({}));
  if (await restoreStore()) return;
  mirrorStore();                      // garante a primeira cópia em arquivo para quem já tinha dados
  setLang(settings.uiLang || "auto"); castLabel();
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
