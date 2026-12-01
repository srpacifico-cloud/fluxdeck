"use strict";
/* Notificações de episódios novos */
/* ========== Notificações de episódios novos ========== */
let notifs = store.get("notifs", []);       // [{id, seriesId, name, poster, videoId, season, episode, title, released, ts, read}]
let seenEps = store.get("seenEps", {});     // seriesId -> data (ms) do episódio mais novo já avisado
const saveNotifs = () => { notifs = notifs.slice(0, 100); store.set("notifs", notifs); store.set("seenEps", seenEps); drawBell(); };
function drawBell() { const n = notifs.filter(x => !x.read).length; $("#bellN").hidden = !n; $("#bellN").textContent = n > 99 ? "99+" : n; }

async function checkNewEpisodes() {
  if (settings.notifyEpisodes === false) return;
  const series = Object.values(library).filter(i => i.type === "series" && imdbOk(i.id));
  const now = Date.now(); let novos = 0;
  for (const s of series) {
    try {
      const ma = addons.find(a => supports(a, "meta", "series", s.id)); if (!ma) continue;
      const { meta } = await getJSON(`${base(ma)}/meta/series/${encodeURIComponent(s.id)}.json`);
      const eps = (meta.videos || []).filter(v => v.season > 0 && v.released && Date.parse(v.released) <= now).map(v => ({ v, t: Date.parse(v.released) })).sort((a, b) => a.t - b.t);
      if (!eps.length) continue;
      const newest = eps[eps.length - 1].t;
      if (seenEps[s.id] == null) { seenEps[s.id] = newest; continue; }            // 1ª vez: só marca a base, não avisa tudo
      for (const { v, t } of eps.filter(e => e.t > seenEps[s.id])) {
        const n = { id: `${s.id}:${v.season}:${v.episode ?? v.number}`, seriesId: s.id, name: s.name, poster: s.poster, videoId: v.id, season: v.season, episode: v.episode ?? v.number, title: v.title || v.name || "", released: t, ts: now, read: false };
        if (!notifs.some(x => x.id === n.id)) {
          notifs.unshift(n); novos++;
          invoke("notify", { title: `${_t("{name} — novo episódio", { name: s.name })}`, body: `T${n.season}E${n.episode}${n.title ? " · " + n.title : ""}` }).catch(() => {});
        }
      }
      seenEps[s.id] = newest;
    } catch {}
  }
  saveNotifs(); return novos;
}
$("#bell").onclick = () => {
  const body = $("#dlgBody");
  body.innerHTML = `<h3 style="margin:0">${_t("Notificações")}</h3><div id="nList"></div><div class="row" style="overflow:visible;gap:8px"><button id="nRead">${_t("Marcar todas como lidas")}</button><button id="nClear" class="danger">${_t("Limpar")}</button><button id="nX">${_t("Fechar")}</button></div>`;
  const list = $("#nList");
  if (!notifs.length) list.innerHTML = `<div class="empty" style="padding:24px 0">${_t("Nenhuma notificação. Você é avisado quando sai episódio novo de uma série da sua biblioteca.")}</div>`;
  notifs.forEach(n => {
    const el = document.createElement("div"); el.className = "notif" + (n.read ? "" : " unread");
    el.innerHTML = `<img src="${esc(n.poster || "")}" alt=""><div><b>${esc(n.name)}</b><div class="mut small">T${n.season}E${n.episode}${n.title ? " — " + esc(n.title) : ""}</div><div class="mut small">${new Date(n.released).toLocaleDateString(locale())}</div></div>`;
    el.onclick = () => { n.read = true; saveNotifs(); $("#dlg").close(); location.hash = `#/detail/series/${encodeURIComponent(n.seriesId)}`; };
    list.append(el);
  });
  $("#nRead").onclick = () => { notifs.forEach(n => n.read = true); saveNotifs(); $("#bell").click(); };
  $("#nClear").onclick = () => { notifs = []; saveNotifs(); $("#dlg").close(); };
  $("#nX").onclick = () => $("#dlg").close();
  $("#dlg").showModal();
};
setInterval(() => checkNewEpisodes().catch(() => {}), 3 * 3600 * 1000);
