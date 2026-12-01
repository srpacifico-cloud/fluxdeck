#!/usr/bin/env bash
# Gera o instalador .deb do FluxDeck (Ubuntu/Debian, amd64).
#   uso:  packaging/build-deb.sh            -> dist/fluxdeck_<versão>_amd64.deb
# O script compila em release, monta a árvore do pacote, calcula as dependências a partir do
# binário (bibliotecas diretas do ELF) e chama o dpkg-deb. Não precisa de root.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

NAME=fluxdeck
VERSION="$(grep -m1 '^version' src-tauri/Cargo.toml | sed -E 's/.*"([^"]+)".*/\1/')"
ARCH="$(dpkg --print-architecture)"
BIN="target/release/$NAME"
ICON="src-tauri/icons/icon.png"
STAGE="$ROOT/dist/stage/${NAME}_${VERSION}_${ARCH}"
OUT="$ROOT/dist/${NAME}_${VERSION}_${ARCH}.deb"

echo "==> compilando (release)…"
cargo build --release -p "$NAME"

echo "==> montando a árvore do pacote em $STAGE"
rm -rf "$ROOT/dist/stage"
install -d "$STAGE/DEBIAN" "$STAGE/usr/bin" "$STAGE/usr/share/applications" "$STAGE/usr/share/doc/$NAME"
install -m 0755 "$BIN" "$STAGE/usr/bin/$NAME"
strip --strip-unneeded "$STAGE/usr/bin/$NAME" 2>/dev/null || true

# ícones (a partir do icon.png de 512 px)
for s in 512 256 128 64 48 32; do
  d="$STAGE/usr/share/icons/hicolor/${s}x${s}/apps"; install -d "$d"
  if [ "$s" = 512 ]; then install -m 0644 "$ICON" "$d/$NAME.png"
  else ffmpeg -loglevel error -y -i "$ICON" -vf "scale=${s}:${s}:flags=lanczos" -frames:v 1 "$d/$NAME.png"; fi
done

cat > "$STAGE/usr/share/applications/$NAME.desktop" <<EOF
[Desktop Entry]
Type=Application
Name=FluxDeck
GenericName=Player de torrents
GenericName[en]=Torrent player
GenericName[es]=Reproductor de torrents
GenericName[fr]=Lecteur de torrents
GenericName[de]=Torrent-Player
GenericName[it]=Player di torrent
Comment=Assista filmes e séries por torrent sem esperar o download
Comment[en]=Watch movies and series by torrent without waiting for the download
Comment[es]=Mira películas y series por torrent sin esperar la descarga
Comment[fr]=Regardez films et séries par torrent sans attendre le téléchargement
Comment[de]=Filme und Serien per Torrent ansehen, ohne auf den Download zu warten
Comment[it]=Guarda film e serie via torrent senza aspettare il download
Exec=$NAME %U
Icon=$NAME
Terminal=false
Categories=AudioVideo;Video;Player;
Keywords=torrent;stremio;filmes;series;streaming;
MimeType=x-scheme-handler/magnet;x-scheme-handler/stremio;
StartupNotify=true
EOF

# dependências: bibliotecas diretas do binário -> pacotes do dpkg
declare -A pkgs
while read -r soname; do
  path="$(ldconfig -p | awk -v s="$soname" '$1==s {print $NF; exit}')"
  [ -n "$path" ] || continue
  p="$(dpkg -S "$path" 2>/dev/null | head -1 | cut -d: -f1 || true)"
  [ -n "$p" ] && pkgs["$p"]=1
done < <(LC_ALL=C readelf -d "$BIN" | sed -n 's/.*Shared library: \[\(.*\)\]/\1/p')
# carregadas em tempo de execução (dlopen), por isso não aparecem no ELF
for extra in libepoxy0 libayatana-appindicator3-1; do pkgs["$extra"]=1; done
DEPENDS="$(printf '%s\n' "${!pkgs[@]}" | sort | paste -sd, - | sed 's/,/, /g')"

# permissões padrão do Debian (a umask do usuário pode deixar o grupo com escrita)
find "$STAGE" -type d -exec chmod 0755 {} +
find "$STAGE" -type f ! -path "*/DEBIAN/*" ! -path "*/usr/bin/*" -exec chmod 0644 {} +

INSTALLED_KB="$(du -sk "$STAGE" | cut -f1)"
cat > "$STAGE/DEBIAN/control" <<EOF
Package: $NAME
Version: $VERSION
Section: video
Priority: optional
Architecture: $ARCH
Installed-Size: $INSTALLED_KB
Depends: $DEPENDS
Recommends: ffmpeg, mpv, libnotify-bin, yt-dlp
Suggests: unrar
Maintainer: FluxDeck <fluxdeck@localhost>
Homepage: https://localhost/fluxdeck
Description: Player de filmes e séries por torrent, com streaming imediato
 FluxDeck baixa torrents com o motor librqbit e já toca o vídeo enquanto baixa,
 num player embutido (libmpv) com legendas, faixas de áudio, retomar de onde parou
 e próximo episódio automático. Usa os addons do protocolo Stremio, sincroniza com
 o Trakt, transmite para Chromecast e DLNA e abre links magnet: e stremio://.
EOF

cat > "$STAGE/DEBIAN/postinst" <<'EOF'
#!/bin/sh
set -e
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q /usr/share/applications || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
exit 0
EOF
cat > "$STAGE/DEBIAN/postrm" <<'EOF'
#!/bin/sh
set -e
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database -q /usr/share/applications || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true
exit 0
EOF
chmod 0755 "$STAGE/DEBIAN/postinst" "$STAGE/DEBIAN/postrm"

cat > "$STAGE/usr/share/doc/$NAME/copyright" <<EOF
FluxDeck $VERSION
Distribuído com bibliotecas de código aberto (librqbit, Tauri, libmpv). Consulte as licenças de cada projeto.
EOF

chmod 0644 "$STAGE/usr/share/doc/$NAME/copyright"

echo "==> gerando $OUT"
mkdir -p "$ROOT/dist"
dpkg-deb --root-owner-group --build "$STAGE" "$OUT" >/dev/null
rm -rf "$ROOT/dist/stage"
echo "OK: $(du -h "$OUT" | cut -f1)  $OUT"
