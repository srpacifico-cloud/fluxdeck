"use strict";
/* Sincronização por pasta */
/* ========== Sincronização por pasta (Syncthing / Nextcloud / Dropbox…) ========== */
const deviceId = (() => { let d = localStorage.deviceId; if (!d) { d = Math.random().toString(36).slice(2, 10); localStorage.deviceId = d; } return d; })();
let syncDirty = false, syncTimer = null, syncBusy = false, syncLast = store.get("syncMeta", { mtime: 0, at: 0 });
function markDirty() { syncDirty = true; if (!settings?.syncDir) return; clearTimeout(syncTimer); syncTimer = setTimeout(() => syncNow().catch(() => {}), 4000); }

function snapshot() {
  const lib = Object.fromEntries(Object.entries(library).filter(([id]) => !id.startsWith("local:")));
  return { version: 1, updatedAt: Date.now(), device: deviceId, library: lib, removed: store.get("removed", {}),
    addons: addons.map(a => ({ url: a.url, manifest: a.manifest, addedAt: a.addedAt || 0 })), removedAddons: store.get("removedAddons", {}), lastStream };
}
const stamp = it => Math.max(it.lastWatched || 0, it.added || 0);
function mergeSnapshot(r) {
  const removed = { ...r.removed }, localRemoved = store.get("removed", {});
  for (const [id, ts] of Object.entries(localRemoved)) removed[id] = Math.max(removed[id] || 0, ts);
  for (const [id, ri] of Object.entries(r.library || {})) {
    const li = library[id];
    if (!li) { if ((removed[id] || 0) > stamp(ri)) continue; library[id] = ri; continue; }
    const newer = (ri.lastWatched || 0) > (li.lastWatched || 0);
    li.watched = { ...(ri.watched || {}), ...(li.watched || {}) };
    for (const [v, ok] of Object.entries(ri.watched || {})) if (ok) li.watched[v] = true;
    li.added = Math.min(li.added || Infinity, ri.added || Infinity); if (!isFinite(li.added)) li.added = Date.now();
    if (newer) { li.progress = ri.progress; li.nextVideo = ri.nextVideo; li.lastWatched = ri.lastWatched; }
    if (!li.poster && ri.poster) li.poster = ri.poster;
  }
  for (const [id, ts] of Object.entries(removed)) if (library[id] && stamp(library[id]) < ts) delete library[id];
  for (const id of Object.keys(removed)) if (library[id] && stamp(library[id]) >= removed[id]) delete removed[id];
  store.set("removed", removed);
  // addons
  const rmA = { ...r.removedAddons }, localA = store.get("removedAddons", {});
  for (const [u, ts] of Object.entries(localA)) rmA[u] = Math.max(rmA[u] || 0, ts);
  for (const ra of r.addons || []) {
    const have = addons.find(a => base(a) === base(ra));
    if (!have && (rmA[base(ra)] || 0) < (ra.addedAt || 0) + 1 && ra.manifest) addons.push({ url: ra.url, manifest: ra.manifest, addedAt: ra.addedAt || 0 });
  }
  addons = addons.filter(a => (rmA[base(a)] || 0) <= (a.addedAt || 0));
  store.set("removedAddons", rmA);
  lastStream = { ...(r.lastStream || {}), ...lastStream }; store.set("lastStream", lastStream);
  store.set("library", library); store.set("addons2", addons);
}
const comparable = o => JSON.stringify({ l: o.library, r: o.removed, a: (o.addons || []).map(a => a.url).sort(), ra: o.removedAddons });

async function syncNow(force = false) {
  if (!settings?.syncDir || syncBusy) return null;
  syncBusy = true;
  try {
    const f = await invoke("sync_read");
    let changedLocal = false;
    if (f.exists && f.content) {
      const remote = JSON.parse(f.content), before = comparable(snapshot());
      mergeSnapshot(remote);
      changedLocal = comparable(snapshot()) !== before;
    }
    const snap = snapshot();
    const remoteCmp = f.exists && f.content ? comparable(JSON.parse(f.content)) : null;
    if (force || syncDirty || remoteCmp !== comparable(snap)) {
      const mtime = await invoke("sync_write", { content: JSON.stringify(snap) });
      syncLast = { mtime, at: Date.now() };
    } else syncLast = { mtime: f.mtime, at: Date.now() };
    store.set("syncMeta", syncLast); syncDirty = false;
    if (changedLocal && /^#\/(board|library|detail|calendar)/.test(location.hash)) route();
    return { changedLocal };
  } finally { syncBusy = false; }
}
// vê se outro computador alterou o arquivo
setInterval(async () => {
  if (!settings?.syncDir || syncBusy) return;
  try { const f = await invoke("sync_read"); if (f.exists && f.mtime !== syncLast.mtime) await syncNow(); } catch {}
}, 45000);

function syncPanel(settings) {
  return `<div class="panel"><h3 style="margin-top:0">${_t("Sincronizar entre computadores")}</h3>
    <p class="mut small" style="margin-top:0">${_t("Escolha uma pasta que já é sincronizada por Syncthing, Nextcloud, Dropbox etc. O app grava lá <code>fluxdeck-sync.json</code> com biblioteca, progresso e addons, e junta os dados dos dois lados. Chaves do Trakt e configurações <b>não</b> vão para a pasta.")}</p>
    <div class="form"><label>${_t("Pasta de sincronização")}</label>
      <div class="row" style="gap:8px;overflow:visible"><input data-k="syncDir" id="syncDir" style="flex:1" placeholder="${_t("(desativado)")}" value="${esc(settings.syncDir)}"><button id="pickSync">${_t("📁 Escolher…")}</button><button id="offSync" class="ghost">${_t("Desativar")}</button></div>
      <label>${_t("Estado")}</label><div class="mut small" id="syncState">${settings.syncDir ? (syncLast.at ? _t("Última sincronização: {when}", { when: new Date(syncLast.at).toLocaleString(locale()) }) : _t("Ainda não sincronizou.")) : _t("Desativada.")} ${settings.syncDir ? `<button id="syncNow">${_t("Sincronizar agora")}</button>` : ""}</div></div></div>`;
}
function bindSync() {
  $("#pickSync").onclick = async () => {
    try { const dir = await window.__TAURI__.dialog.open({ directory: true, multiple: false, defaultPath: settings.syncDir || undefined, title: _t("Pasta de sincronização") }); if (dir) { $("#syncDir").value = dir; $("#syncDir").dispatchEvent(new Event("change")); } }
    catch (e) { setStatus(_t("Não consegui abrir o seletor: {e}", { e: tm(e) })); }
  };
  $("#offSync").onclick = () => { $("#syncDir").value = ""; $("#syncDir").dispatchEvent(new Event("change")); };
  if ($("#syncNow")) $("#syncNow").onclick = async () => { setStatus(_t("Sincronizando…")); try { await syncNow(true); setStatus(_t("Sincronizado.")); renderSettings(); } catch (e) { setStatus(_t("Erro: {e}", { e: tm(e) })); } };
}
