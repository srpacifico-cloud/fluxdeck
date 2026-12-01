# Paridade com o Stremio

Levantamento feito sobre o Stremio 1.3.0 (flatpak), com o REA no `server.js` (servidor 4.22.6), leitura do
perfil local (`localstorage.sqlite3`, sem a chave de login) e `strings` no shell nativo.
A análise do shell com o Ghidra estourou o tempo limite duas vezes, então o shell foi mapeado só por strings.

## Como o Stremio é montado
- **Shell** (`stremio`): Rust + GTK4/libadwaita + WebKitGTK + libmpv. Tem bandeja (ksni), Discord Rich Presence,
  MPRIS, bloqueio de tela durante a reprodução (portal `inhibit`), estado da janela, tema KDE, `mpv.conf` configurável.
- **Servidor** (`server.js`, Node): motor `torrent-stream` (fork). Limites padrão: 35–55 conexões, ~2,5 MB/s
  (`btDownloadSpeedSoftLimit`), buffer de 15 MB, cache de 2 GB.
- **Interface**: app web remoto (stremio-web) com dados no `localStorage` (perfil, biblioteca, addons, streams, notificações).

## Tabela

| Recurso do Stremio | Neste app |
|---|---|
| Download de torrent com streaming HTTP | ✅ `librqbit`, sem teto de velocidade (~60 MiB/s medidos) |
| Player dentro do app (libmpv por baixo da interface) | ✅ barra de progresso, volume, legendas, áudio, velocidade, tela cheia, atalhos, próximo episódio |
| Seletor de legendas (faixas + OpenSubtitles + atraso/tamanho/posição) e de áudio (+ atraso) | ✅ |
| mpv externo como alternativa | ✅ opção em Configurações |
| Início com "Continuar assistindo" | ✅ |
| Descobrir com filtros (tipo, catálogo, gênero) e paginação | ✅ |
| Busca em todos os addons + histórico | ✅ |
| Detalhe: sinopse, elenco, direção, nota, gêneros, trailer | ✅ trailer via mpv + yt-dlp |
| Séries: temporadas, episódios, marcar visto | ✅ |
| Biblioteca (filtro por tipo, ordenação, remover) | ✅ |
| Clicar no episódio abre a lista de streams (painel) | ✅ |
| Tela de espera enquanto o vídeo carrega (arte do título, anel, peers/velocidade, cancelar) | ✅ some no primeiro quadro |
| Retomar de onde parou | ✅ via IPC do mpv |
| Maratonar (próximo episódio) | ✅ avança para o próximo episódio ao terminar |
| Calendário de lançamentos | ✅ séries da biblioteca |
| Gerenciador de addons (instalar por URL, remover) | ✅ + importação dos 20 addons do Stremio |
| Streams de vários addons, abas por addon, ordem por seeds | ✅ |
| Legendas (OpenSubtitles) por idioma | ✅ passadas ao mpv |
| Idioma de áudio/legenda, tamanho, cor, negrito | ✅ |
| Estatísticas de download (velocidade, peers, %) | ✅ barra durante a reprodução |
| Configurações do servidor (peers, pasta, apagar após assistir) | ✅ (peers e pasta valem após reiniciar) |
| Limpar cache | ✅ |
| Bandeja do sistema | ✅ |
| Lembrar posição/tamanho da janela | ✅ |
| Abrir magnet pela linha de comando | ✅ `fluxdeck "magnet:..."` |
| Exportar/importar dados | ✅ |
| Bloqueio de tela durante a reprodução | ✅ o mpv já faz por padrão |
| Esconder spoilers | ✅ borra miniaturas e esconde títulos e sinopse do que você ainda não viu |
| Notificações de novos episódios | ✅ sino no topo + notificação do sistema (checa ao abrir e a cada 3 h) |
| MPRIS (teclas de mídia, widget do sistema) | ✅ testado via D-Bus: pausar, tocar, pular |
| Abrir arquivo local, arrastar e soltar, .zip/.7z (testes automáticos) e .rar (precisa de `unrar`/`7z`) | ✅ |
| Links `magnet:` e `stremio://` (detalhe, abas, instalar addon) + instância única | ✅ registrar como app padrão é um botão em Configurações |
| Cabeçalhos de stream dos addons (Referer, User-Agent) — substitui o `/proxy` | ✅ passados ao mpv; não testado com um addon real |
| Conta Stremio (login e nuvem do Stremio) | ❌ de propósito: use Trakt + pasta sincronizada |
| Trakt (login por código/PKCE, scrobble, importar histórico/lista/retomadas, enviar histórico) | ✅ conectado e testado pelo usuário; importar/enviar testados só com dados simulados |
| Sincronizar entre computadores por pasta (Syncthing/Nextcloud/Dropbox) | ✅ união com remoções; testado com arquivo simulado |
| Chromecast (`/casting`) | ✅ testado num Chromecast real: tocar, pausar, continuar, pular, parar |
| DLNA / UPnP (`/dlna`) | ⚠️ implementado (SSDP + AVTransport), **sem aparelho para testar** |
| Transcodificação para cast (`/hlsv2`) | ✅ ffmpeg gera MP4 fragmentado (h264+aac), sem pular no meio |
| Dropdown de idiomas de áudio e legenda | ✅ 28 idiomas |
| Tradução automática de legendas (Google, DeepL, Claude, Gemini, GPT, DeepSeek e Ollama local) | ✅ vai além do Stremio; testada com servidor simulado de cada API e ao vivo com o Google |
| Pasta de cache escolhível | ✅ vale no próximo vídeo |
| NZB / FTP | ❌ |
| Discord Rich Presence | ➖ fora do escopo (decisão do usuário) |
| Gamepad | ❌ |
| Atualização automática | ➖ não se aplica: o app não tem canal de distribuição |
| Interface em vários idiomas | ❌ (só português) |

## O que foi testado
- UI no navegador com um stub do Tauri: início, descobrir, busca, detalhe de série, seleção de episódio,
  60 streams do Torrentio, 3 legendas, chamadas `prepare_stream` e `play`, progresso, fim de episódio,
  próximo episódio e apagar torrent.
- Motor de torrent e leitura pelo mpv, em testes separados.
- **Não testado**: cliques na janela real do Tauri, bandeja, estado da janela e o mpv aberto pelo botão.
