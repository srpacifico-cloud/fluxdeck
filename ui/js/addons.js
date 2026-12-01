"use strict";
/* Addons */
/* ---------- Addons ---------- */
const RES_PT = { catalog: _k("Catálogo"), meta: _k("Metadados"), stream: "Streams", subtitles: _k("Legendas"), addon_catalog: _k("Catálogo de addons") };
const MEDIA_PT = { movie: _k("Filmes"), series: _k("Séries"), channel: _k("Canais"), tv: "TV", anime: _k("Anime"), other: _k("Outros"), music: _k("Música"), podcast: _k("Podcasts") };
const cap = t => String(t).charAt(0).toUpperCase() + String(t).slice(1);

function renderAddons() {
  view.innerHTML = `<div class="pagehead"><h2 class="pagetitle">${_t("Addons")}</h2><span class="chip" id="addonCount"></span></div>
    <div class="install">
      <div class="install-t"><b>${_t("Instalar um addon")}</b><span class="mut small">${_t("Cole o endereço do <code>manifest.json</code> ou um link <code>stremio://</code>")}</span></div>
      <div class="install-f"><input id="addonUrl" placeholder="${_t("https://…/manifest.json  ou  stremio://…")}" autocomplete="off"><button class="primary" id="addonAdd">${_t("Instalar")}</button></div>
    </div>
    <div id="addonList"></div>`;
  const draw = () => {
    $("#addonCount").textContent = _tn(addons.length, "{n} instalado", "{n} instalados");
    $("#addonList").innerHTML = "";
    if (!addons.length) $("#addonList").innerHTML = `<div class="empty">${_t("Nenhum addon instalado.")}</div>`;
    addons.forEach((a, i) => {
      const m = a.manifest, res = [...new Set((m.resources || []).map(resName))], types = [...new Set(m.types || [])];
      const el = document.createElement("div"); el.className = "addon";
      const desc = String(m.description || "").trim(), long = desc.length > 150;
      el.innerHTML = `<div class="aicon">${m.logo ? `<img src="${esc(m.logo)}" alt="">` : ""}<span>${esc((m.name || "?").trim().charAt(0).toUpperCase())}</span></div>
        <div class="abody">
          <div class="atop"><b>${esc(m.name)}</b>${m.version ? `<span class="ver">v${esc(m.version)}</span>` : ""}</div>
          ${desc ? `<p class="adesc">${esc(desc)}</p>${long ? `<button class="more ghost">${_t("Ver mais")}</button>` : ""}` : ""}
          <div class="atags">
            <div class="tgrp">${res.map(r => `<span class="pill fn">${esc(_t(RES_PT[r] || cap(r)))}</span>`).join("")}</div>
            ${res.length && types.length ? `<span class="tdiv"></span>` : ""}
            <div class="tgrp">${types.map(t => `<span class="pill ty">${esc(_t(MEDIA_PT[t] || cap(t)))}</span>`).join("")}</div>
          </div>
        </div>
        <button class="rm" title="${_t("Remover addon")}">${_t("Remover")}</button>`;
      const more = $(".more", el);
      if (more) more.onclick = () => { const open = el.classList.toggle("open"); more.textContent = open ? _t("Ver menos") : _t("Ver mais"); };
      $(".rm", el).onclick = () => { const r = store.get("removedAddons", {}); r[base(a)] = Date.now(); store.set("removedAddons", r); addons.splice(i, 1); saveAddons(); draw(); };
      $("#addonList").append(el);
    });
  };
  const add = async () => {
    const u = $("#addonUrl").value.trim(); if (!u) return;
    setStatus(_t("Instalando…"));
    try {
      const a = await loadManifest(u);
      a.addedAt = Date.now(); const ra = store.get("removedAddons", {}); delete ra[base(a)]; store.set("removedAddons", ra);
      if (!addons.some(x => base(x) === base(a))) addons.push(a);
      saveAddons(); $("#addonUrl").value = ""; setStatus(`${_t("Instalado: {name}", { name: a.manifest.name })}`); draw();
    } catch (e) { setStatus(_t("Não consegui instalar: {e}", { e: tm(e) })); }
  };
  $("#addonAdd").onclick = add;
  $("#addonUrl").addEventListener("keydown", e => { if (e.key === "Enter") add(); });
  draw();
}
