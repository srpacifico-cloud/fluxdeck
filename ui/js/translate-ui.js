"use strict";
/* Tradução de legendas (Configurações) */
/* ========== Tradução de legendas (Configurações) ========== */
const AI_PROVIDERS = [
  ["claude", _k("Claude (Anthropic)"), "https://console.anthropic.com"],
  ["gemini", _k("Gemini (Google)"), "https://aistudio.google.com/apikey"],
  ["gpt", _k("GPT (OpenAI)"), "https://platform.openai.com/api-keys"],
  ["deepseek", "DeepSeek", "https://platform.deepseek.com/api_keys"],
  ["ollama", _k("Ollama (roda no seu computador, sem chave)"), "https://ollama.com/download"],
];
const OLLAMA_SUGGEST = [
  ["gemma3:4b", _k("gemma3:4b — 3,4 GB · rápido, para PCs modestos")],
  ["gemma3:12b", _k("gemma3:12b — 8,2 GB · recomendado para placas de 10 GB ou mais")],
  ["llama3.1:8b", _k("llama3.1:8b — 4,9 GB · bom equilíbrio")],
  ["qwen3:8b", _k("qwen3:8b — 5,2 GB · multilíngue")],
];
const capProv = p => ({ claude: "Claude", gemini: "Gemini", gpt: "GPT", deepseek: "DeepSeek", ollama: "Ollama" }[p] || p);
const pickModel = (prov, list) => {
  const pref = { claude: [/haiku/i, /sonnet/i], gemini: [/flash(?!.*(lite|image|tts|live))/i, /flash/i], gpt: [/mini/i, /^gpt/i], deepseek: [/flash/i, /chat/i], ollama: [/gemma3:12b/i, /gemma/i, /llama3/i, /qwen/i] }[prov] || [];
  for (const re of pref) { const m = list.filter(x => re.test(x)).sort().reverse(); if (m.length) return m[0]; }
  return list[0] || "";
};
const keyField = k => `<input type="password" data-k="${k}" value="${esc(settings[k] || "")}" placeholder="${_t("cole a chave aqui")}" autocomplete="off" spellcheck="false">`;

function translatePanel(st) {
  const row = (label, hint, ctl, attrs = "") => `<div class="srow" ${attrs}><div class="slabel"><b>${label}</b>${hint ? `<span>${hint}</span>` : ""}</div><div class="sctl">${ctl}</div></div>`;
  const opt = (v, t, cur) => `<option value="${v}" ${cur === v ? "selected" : ""}>${t}</option>`;
  const modelSel = p => { const k = "aiModel" + ({ claude: "Claude", gemini: "Gemini", gpt: "Gpt", deepseek: "Deepseek", ollama: "Ollama" }[p]); const cur = st[k] || ""; return `<select data-k="${k}" data-model="${p}">${cur ? opt(cur, cur, cur) : opt("", _t("— clique em “Atualizar lista” —"), "")}</select><button class="mini" data-refresh="${p}" title="${_t("Pergunta à API quais modelos ela oferece")}">${_t("Atualizar lista")}</button>`; };
  return `<div class="panel"><h3 class="ptitle">${_t("Tradução de legendas")}</h3>
    <p class="mut small" style="margin:0 0 6px">${_t("Quando um filme não tem legenda no seu idioma, o player pode traduzir uma legenda existente (normalmente a em inglês) e carregá-la na hora.")}</p>
    ${row(_t("Motor de tradução"), _t("Quem faz a tradução"), `<select data-k="translateEngine">${opt("off", _t("Desligado"), st.translateEngine)}${opt("google", _t("Google Tradutor (sem chave)"), st.translateEngine)}${opt("deepl", _t("DeepL (chave gratuita ou paga)"), st.translateEngine)}${opt("ai", _t("API de IA (Claude, Gemini, GPT, DeepSeek)"), st.translateEngine)}</select>`)}
    <div id="trDeepl">
      ${row(_t("Chave do DeepL"), _t("A chave gratuita termina em <code>:fx</code> (500 mil caracteres por mês)"), keyField("deeplKey") + `<button class="mini" data-link="https://www.deepl.com/pro-api">${_t("Obter chave ↗")}</button>`)}
      ${row(_t("Uso do mês"), _t("Quanto da cota já foi gasto"), `<span id="deeplUsage" class="mut small">—</span><button class="mini" id="deeplCheck">${_t("Verificar")}</button>`)}
    </div>
    <div id="trAi">
      ${row(_t("Provedor de IA"), _t("Cada provedor tem a sua própria chave"), `<select data-k="aiProvider">${AI_PROVIDERS.map(([v, t]) => opt(v, _t(t), st.aiProvider)).join("")}</select>`)}
      ${AI_PROVIDERS.map(([v, t, link]) => v === "ollama" ? `<div class="provrow" data-prov="ollama">
        <div class="ollbox" id="ollStatus">${_t("Verificando o Ollama…")}</div>
        ${row(_t("Endereço do Ollama"), _t("Normalmente não precisa mudar"), `<input data-k="aiUrlOllama" value="${esc(st.aiUrlOllama || "http://localhost:11434")}" spellcheck="false"><button class="mini" id="ollCheck">${_t("Verificar")}</button>`)}
        ${row(_t("Modelo"), _t("Os modelos que você já baixou no Ollama"), modelSel("ollama"))}
        ${row(_t("Baixar um modelo"), `<span id="ollHw">${_t("Detectando sua placa de vídeo…")}</span>`, `<select id="ollSuggest">${OLLAMA_SUGGEST.map(([m, t2]) => `<option value="${m}">${_t(t2)}</option>`).join("")}</select><button class="mini" id="ollGet">${_t("Baixar")}</button>`)}
        <div class="pullrow" id="ollPullRow" hidden><div class="pullbar"><i id="ollBar"></i></div><span id="ollPullTxt" class="mut small"></span><button class="mini danger" id="ollCancel">${_t("Cancelar")}</button></div>
      </div>` : `<div class="provrow" data-prov="${v}">
        ${row("Chave da API de " + capProv(v), _t("Fica só neste computador"), keyField("aiKey" + ({ claude: "Claude", gemini: "Gemini", gpt: "Gpt", deepseek: "Deepseek" }[v])) + `<button class="mini" data-link="${link}">${_t("Obter chave ↗")}</button>`)}
        ${row(_t("Modelo"), _t("A lista vem da própria API, depois de cadastrar a chave"), modelSel(v))}
      </div>`).join("")}
    </div>
    ${row(_t("Testar"), _t("Traduz uma frase de exemplo com o motor escolhido"), `<span id="trTestOut" class="mut small"></span><button class="mini" id="trTest">${_t("Testar")}</button>`)}
    ${row(_t("Traduzir automaticamente"), _t("Quando não houver legenda no seu idioma, traduz sozinho ao abrir o vídeo"), `<label class="switch"><input type="checkbox" data-k="translateAuto" ${st.translateAuto ? "checked" : ""}><i></i></label>`)}
    <p class="mut small" style="margin:10px 0 0">${_t("O texto da legenda é enviado ao serviço escolhido (com o Ollama, nada sai do seu computador). As chaves ficam só em <code>~/.config/fluxdeck</code> (permissão 0600). A legenda traduzida é guardada e não é traduzida de novo.")}</p>
  </div>`;
}


// Ollama: detecta se está rodando, ensina a instalar, baixa modelos com progresso
function bindOllama(loadModels) {
  const box = $("#ollStatus"); let busy = false;
  const fmtGB = b => (b / 1e9).toFixed(1).replace(".", ",") + " GB";
  const check = async () => {
    if (!box) return;
    box.innerHTML = _t("Verificando o Ollama…");
    const st = await invoke("ollama_status").catch(() => ({ running: false }));
    if (st.running) {
      const n = (st.models || []).length;
      box.className = "ollbox ok";
      box.innerHTML = `<b>${_t("● Ollama rodando")}</b>${st.version ? ` <span class="mut">${_t("(versão {version})", { version: esc(st.version) })}</span>` : ""} — ${n ? _tn(n, "{n} modelo instalado", "{n} modelos instalados") : _t("<b>nenhum modelo instalado ainda</b>: baixe um abaixo")}.`;
      if (n) loadModels("ollama");
    } else {
      box.className = "ollbox off";
      box.innerHTML = `<b>${_t("○ Não encontrei o Ollama em")} ${esc(settings.aiUrlOllama || "http://localhost:11434")}.</b>
        <div class="steps">${_t("Para rodar a tradução no seu computador, sem enviar nada para a internet:")}
          <ol><li>${_t("Abra o terminal e rode (ele pede a sua senha): <code id=\"ollCmd\">curl -fsSL https://ollama.com/install.sh | sh</code>")} <button class="mini" id="ollCopy">${_t("Copiar")}</button></li>
              <li>${_t("Volte aqui e clique em <b>Verificar</b>. Se ele estiver instalado mas fechado, rode <code>ollama serve</code>.")}</li>
              <li>${_t("Baixe um modelo na linha “Baixar um modelo”.")}</li></ol>
          <button class="mini" data-link="https://ollama.com/download">${_t("Página do Ollama ↗")}</button></div>`;
      box.querySelector("[data-link]").onclick = e => invoke("open_external", { url: e.target.dataset.link }).catch(() => {});
      $("#ollCopy").onclick = async e => { try { await navigator.clipboard.writeText($("#ollCmd").textContent); e.target.textContent = _t("Copiado ✓"); } catch { e.target.textContent = _t("Selecione e copie"); } };
    }
  };
  $("#ollCheck").onclick = check;
  $('[data-k="aiUrlOllama"]').addEventListener("change", () => setTimeout(check, 200));
  // recomendação conforme a placa de vídeo
  invoke("hw_info").then(hw => {
    const vram = (hw.vramMiB || 0) / 1024, rec = vram >= 10 ? "gemma3:12b" : "gemma3:4b";
    $("#ollHw").textContent = hw.gpu ? `${_t("Sua placa: {gpu} ({vram} GB). Recomendado: {rec}.", { gpu: hw.gpu, vram: Math.round(vram), rec })}` : `${_t("Sem placa NVIDIA detectada: use modelos pequenos ({rec}); no processador é mais lento.", { rec })}`;
    $("#ollSuggest").value = rec;
  }).catch(() => { $("#ollHw").textContent = _t("Escolha um modelo da lista."); });
  // baixar o modelo
  $("#ollGet").onclick = async () => {
    if (busy) return;
    const model = $("#ollSuggest").value;
    const st = await invoke("ollama_status").catch(() => ({ running: false }));
    if (!st.running) { setStatus(_t("O Ollama não está rodando. Siga os passos acima e clique em Verificar.")); return check(); }
    busy = true; $("#ollGet").disabled = true; $("#ollPullRow").hidden = false; $("#ollBar").style.width = "0%"; $("#ollPullTxt").textContent = `${_t("Baixando {model}…", { model })}`;
    try {
      await invoke("ollama_pull", { model });
      setStatus(`${_t("Modelo {model} instalado.", { model })}`);
      await loadModels("ollama");
      const sel = $('select[data-model="ollama"]'); if ([...sel.options].some(o => o.value === model)) { sel.value = model; sel.dispatchEvent(new Event("change")); }
      check();
    } catch (e) { $("#ollPullTxt").textContent = String(e); setStatus(_t("Erro: {e}", { e: tm(e) })); }
    busy = false; $("#ollGet").disabled = false; setTimeout(() => { if (!busy) $("#ollPullRow").hidden = true; }, 6000);
  };
  $("#ollCancel").onclick = () => invoke("ollama_pull_cancel").catch(() => {});
  check();
}
listen("ollama-pull", ({ payload: p }) => {
  const bar = $("#ollBar"), txt = $("#ollPullTxt"); if (!bar) return;
  if (p.total && p.completed != null) {
    const pct = Math.min(100, Math.round(p.completed / p.total * 100)); bar.style.width = pct + "%";
    txt.textContent = `${p.model}: ${pct}% (${(p.completed / 1e9).toFixed(1).replace(".", ",")} de ${(p.total / 1e9).toFixed(1).replace(".", ",")} GB)`;
  } else txt.textContent = `${p.model}: ${p.status || "preparando"}`;
});

function bindTranslate() {
  const $$ = s => view.querySelectorAll(s);
  const apply = () => {
    const eng = $('[data-k="translateEngine"]').value, prov = $('[data-k="aiProvider"]').value;
    $("#trDeepl").hidden = eng !== "deepl"; $("#trAi").hidden = eng !== "ai";
    $$(".provrow").forEach(r => r.hidden = r.dataset.prov !== prov);
  };
  $('[data-k="translateEngine"]').addEventListener("change", apply);
  $('[data-k="aiProvider"]').addEventListener("change", apply);
  apply();
  $$("[data-link]").forEach(b => b.onclick = () => invoke("open_external", { url: b.dataset.link }).catch(e => setStatus(_t("Erro: {e}", { e: tm(e) }))));
  // lista de modelos vinda da própria API
  const loadModels = async prov => {
    const sel = $(`select[data-model="${prov}"]`), btn = $(`[data-refresh="${prov}"]`);
    btn.disabled = true; btn.textContent = _t("Buscando…");
    try {
      const list = await invoke("ai_list_models", { provider: prov });
      if (!list.length) throw _t("a API não devolveu modelos");
      const cur = sel.value && list.includes(sel.value) ? sel.value : pickModel(prov, list);
      sel.innerHTML = list.map(m => `<option value="${esc(m)}" ${m === cur ? "selected" : ""}>${esc(m)}</option>`).join("");
      if (settings[sel.dataset.k] !== cur) { sel.value = cur; sel.dispatchEvent(new Event("change")); }
      setStatus(`${list.length} modelo${list.length === 1 ? "" : "s"} de ${capProv(prov)}.`);
    } catch (e) { setStatus(_t("Não consegui listar os modelos: {e}", { e: tm(e) })); }
    btn.disabled = false; btn.textContent = _t("Atualizar lista");
  };
  $$("[data-refresh]").forEach(b => b.onclick = () => loadModels(b.dataset.refresh));
  bindOllama(loadModels);
  // ao colar a chave (campo perde o foco) já busca a lista de modelos
  $$('input[data-k^="aiKey"]').forEach(inp => inp.addEventListener("change", () => { if (inp.value.trim()) setTimeout(() => loadModels(inp.closest(".provrow").dataset.prov), 300); }));
  $("#deeplCheck").onclick = async () => {
    const out = $("#deeplUsage"); out.textContent = _t("consultando…");
    try { const u = await invoke("deepl_usage"); out.textContent = `${_t("{v} de {v2} caracteres ({v3}%)", { v: Number(u.character_count).toLocaleString(locale()), v2: Number(u.character_limit).toLocaleString(locale()), v3: Math.round(u.character_count / u.character_limit * 100) })}`; }
    catch (e) { out.textContent = String(e); }
  };
  $("#trTest").onclick = async () => {
    const out = $("#trTestOut"); out.textContent = _t("traduzindo…");
    try { const tgt = settings.subtitleLang && settings.subtitleLang !== "off" ? settings.subtitleLang : "por"; const r = await invoke("translate_test", { target: tgt }); out.textContent = "✓ " + r[0]; out.style.color = "#6ee7b7"; }
    catch (e) { out.textContent = String(e); out.style.color = "#fca5a5"; }
  };
}
