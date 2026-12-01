# FluxDeck

Player de filmes e séries por torrent, com streaming imediato: ele baixa com o motor
[`librqbit`](https://github.com/ikatson/rqbit) e já toca o vídeo enquanto baixa, num player embutido (libmpv).
Interface em português, inspirada no Stremio, escrita em **Rust + Tauri 2** com uma UI web leve (sem framework).

## Recursos
- **Download rápido**: sem teto artificial de velocidade (o Stremio limita em ~2,5 MB/s), DHT, uTP e até 500 peers.
- **Player embutido** (libmpv por baixo da interface): barra de controle flutuante, legendas (faixas do arquivo + OpenSubtitles),
  troca de áudio, velocidade, tela cheia, retomar de onde parou e próximo episódio automático.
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

## Rodar e compilar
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
| `ui/` | interface web (`index.html`, `app.js`, `player.js`, `app.css`) |
| `packaging/` | script que monta o `.deb` |
| `assets/` | logo-fonte |

## Dados do usuário
Configurações e tokens ficam em `~/.config/fluxdeck/` (permissão 0600). Biblioteca e addons ficam no armazenamento do
webview. As chaves do Trakt nunca vão para a pasta de sincronização.

## Observações
- `ui/addons.json` é a lista inicial de addons importada do Stremio do autor; edite ou substitua conforme o seu uso.
- O app é uma ferramenta de streaming genérica: o conteúdo vem dos addons que **você** instala. Use apenas conteúdo que
  você tem direito de acessar.
- Ainda sem licença definida.
Projeto pessoal em desenvolvimento.
