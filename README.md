# FluxDeck

Player de filmes e séries por torrent, com streaming imediato: ele baixa com o motor
[`librqbit`](https://github.com/ikatson/rqbit) e já toca o vídeo enquanto baixa, num player embutido (libmpv).
Interface em português, inspirada no Stremio, escrita em **Rust + Tauri 2** com uma UI web leve (sem framework).

## Recursos
- **Download rápido**: sem teto artificial de velocidade (o Stremio limita em ~2,5 MB/s), DHT, uTP e até 500 peers.
- **Player embutido** (libmpv por baixo da interface): barra de controle flutuante, legendas (faixas do arquivo + OpenSubtitles),
  troca de áudio, velocidade, tela cheia, retomar de onde parou e próximo episódio automático.
- **Tradução de legendas** quando não há no seu idioma: Google (sem chave), DeepL, uma API de IA (Claude, Gemini, GPT, DeepSeek) ou o **Ollama** rodando no seu computador, sem enviar nada para a internet. Com cache.
- **Addons no protocolo Stremio**: catálogos, metadados, streams e legendas. Instale por URL (`manifest.json` ou `stremio://`).
- **Telas**: Início (banner em destaque e "Continuar assistindo"), Descobrir, Biblioteca, Calendário, Addons e Configurações.
- **Integrações**: Trakt (login por código/PKCE, scrobble e importação), sincronização por pasta (Syncthing/Nextcloud/Dropbox),
  Chromecast e DLNA, notificações de episódios novos, MPRIS (teclas de mídia), arquivos locais e `.zip`/`.7z`/`.rar`,
  links `magnet:` e `stremio://`.

O que o app tem e o que ainda falta em relação ao Stremio está em [PARIDADE-STREMIO.md](PARIDADE-STREMIO.md).

## Requisitos (Ubuntu/Debian)
```bash
sudo apt install -y build-essential pkg-config libwebkit2gtk-4.1-dev libjavascriptcoregtk-4.1-dev \
  libsoup-3.0-dev libayatana-appindicator3-dev librsvg2-dev libmpv-dev libepoxy-dev mpv ffmpeg
```
Também é preciso o [Rust](https://rustup.rs) estável. Opcionais: `yt-dlp` (trailers), `libnotify-bin` (avisos), `unrar` (arquivos `.rar`).

## Requisitos (Windows 10/11)
- [Rust](https://rustup.rs) estável com as *Build Tools* do Visual Studio (carga "Desenvolvimento para desktop com C++") e o WebView2 (já vem no Windows 11).
- **`libmpv-2.dll`** (player embutido, desenha dentro da janela como no Linux): baixe o `mpv-dev-x86_64-*.7z` de [mpv-winbuild-cmake](https://github.com/shinchiro/mpv-winbuild-cmake/releases) e copie a `libmpv-2.dll` para `src-tauri/resources/` (fora do git, 120 MB). O instalador a leva junto. Sem ela, o app abre o vídeo no **mpv** externo (`winget install shinchiro.mpv`).
- Opcionais: `ffmpeg`/`ffprobe` (Chromecast com transcodificação), `7z` ou `unrar` (arquivos `.rar`), `yt-dlp` (trailers).
```powershell
cargo run --release -p fluxdeck      # abre o app
```
Configurações e tokens ficam em `%APPDATA%\fluxdeck`; o cache de legendas em `%LOCALAPPDATA%\fluxdeck`. "Definir como app padrão" registra `magnet:` e `stremio:` no usuário atual (HKCU).

## Rodar e compilar (Linux)
```bash
cargo run --release -p fluxdeck      # abre o app
packaging/build-deb.sh               # gera dist/fluxdeck_<versão>_amd64.deb (instalador)
sudo apt install ./dist/fluxdeck_*_amd64.deb
```

## Estrutura
| Pasta | O que tem |
|---|---|
| `core/` | motor de torrent (`librqbit`) e servidor HTTP local de streaming |
| `src-tauri/` | app Tauri: player (libmpv + GTK), Trakt, cast, sincronização, MPRIS |
| `ui/` | interface web: `index.html`, `app.css`, `player.js` e `js/` (uma tela ou recurso por arquivo, carregados na ordem do `index.html`) |
| `src-tauri/src/commands/` | comandos que a interface chama (`invoke`), um arquivo por assunto |
| `src-tauri/src/translate/` | tradução de legendas: SRT, motores, cache, Ollama |
| `packaging/` | script que monta o `.deb` |
| `assets/` | logo-fonte |

## Dados do usuário
Configurações e tokens ficam em `~/.config/fluxdeck/` (permissão 0600). Biblioteca e addons ficam no armazenamento do webview e têm uma cópia em `store.json` (restaurada sozinha se o webview for limpo).
As chaves do Trakt nunca vão para a pasta de sincronização.

## Observações
- `ui/addons.json` é a lista inicial de addons importada do Stremio do autor; edite ou substitua conforme o seu uso.
- O app é uma ferramenta de streaming genérica: o conteúdo vem dos addons que **você** instala. Use apenas conteúdo que
  você tem direito de acessar.
- Ainda sem licença definida.
Projeto pessoal em desenvolvimento.

## Idiomas da interface

Português (Brasil), English, Español, Français, Deutsch e Italiano. Em Configurações → Idioma há o seletor (ou "Automático", que segue o sistema). Para acrescentar um idioma: edite `tools/tr*.txt` (uma coluna a mais), ajuste `CODES` em `tools/build_i18n.py` e `LANG_LIST` em `ui/i18n.js`, e rode `python3 tools/build_i18n.py`, que gera `ui/i18n/<código>.js` e confere placeholders e tags.
