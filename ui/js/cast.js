"use strict";
/* Transmitir (Chromecast / DLNA) */
/* ---------- Transmitir (Chromecast / DLNA) ---------- */
let castTarget = null, castState = null, castTimer = null;
const castLabel = () => { $("#castBtn").innerHTML = `${ICO.monitor}<span>${esc(castTarget ? castTarget.name : _t("Este computador"))}</span>`; };
$("#castBtn").onclick = async () => {
  $("#dlgBody").innerHTML = `<h3 style="margin:0">${_t("Reproduzir em…")}</h3><div id="devs" class="mut">${_t("Procurando aparelhos na rede (3s)…")}</div><div class="row" style="overflow:visible"><button id="devX">${_t("Fechar")}</button></div>`;
  $("#dlg").showModal(); $("#devX").onclick = () => $("#dlg").close();
  let devs = [];
  try { devs = await invoke("cast_discover"); } catch (e) { $("#devs").textContent = _t("Erro: {e}", { e: tm(e) }); return; }
  const box = $("#devs"); box.className = ""; box.innerHTML = "";
  const add = (label, sub, dev) => {
    const b = document.createElement("button");
    b.style.cssText = "display:block;width:100%;text-align:left;margin-top:6px";
    b.innerHTML = `${esc(label)} <span class="mut small">${esc(sub)}</span>${(castTarget?.id ?? null) === (dev?.id ?? null) ? " ✓" : ""}`;
    b.onclick = () => { castTarget = dev; castLabel(); $("#dlg").close(); };
    box.append(b);
  };
  add(_t("Este computador"), "mpv", null);
  devs.forEach(d => add(d.name, d.kind === "chromecast" ? "Chromecast" : _t("DLNA / UPnP"), d));
  if (!devs.length) box.insertAdjacentHTML("beforeend", `<p class="mut small">${_t("Nenhum aparelho encontrado. Confira se estão na mesma rede e se o firewall libera as portas 3031 (TCP) e 5353/1900 (UDP).")}</p>`);
};
function pollCast() {
  clearInterval(castTimer);
  let seen = false;
  castTimer = setInterval(async () => {
    if (!active?.cast) return clearInterval(castTimer);
    try {
      const st = await invoke("cast_control", { action: "status" });
      if (!st) return;
      const state = String(st.state || "").toUpperCase();
      castState.paused = state.startsWith("PAUS");
      if (st.time != null) castState.time = st.time;
      if (st.duration) castState.duration = st.duration;
      if (["PLAYING", "BUFFERING", "PAUSED", "PAUSED_PLAYBACK"].includes(state)) seen = true;
      if (castState.duration > 0 && handlers["player-progress"]) handlers["player-progress"]({ key: active.key, time: castState.time, duration: castState.duration });
      if (seen && ["IDLE", "STOPPED", "NO_MEDIA_PRESENT"].includes(state)) finishCast(castState.duration > 0 && castState.time >= castState.duration - 30);
    } catch {}
  }, 2000);
}
function finishCast(ended) {
  clearInterval(castTimer);
  const a = active; if (!a) return;
  $("#pb-cast").hidden = true;
  handlers["player-closed"]({ key: a.key, time: castState?.time || 0, duration: castState?.duration || 0, ended });
}
$("#pb-cast").addEventListener("click", async e => {
  const a = e.target.dataset?.a; if (!a || !active?.cast) return;
  try {
    if (a === "pp") { await invoke("cast_control", { action: castState.paused ? "play" : "pause" }); }
    else if (a === "back" || a === "fwd") await invoke("cast_control", { action: "seek", value: Math.max(0, castState.time + (a === "fwd" ? 10 : -10)) });
    else if (a === "stop") { await invoke("cast_stop"); finishCast(false); }
  } catch (err) { setStatus(_t("Cast: {e}", { e: tm(err) })); }
});
