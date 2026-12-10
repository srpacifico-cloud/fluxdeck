//! Arquivos locais: vídeo direto, ou dentro de .zip / .7z / .rar (rar via unrar/7z/bsdtar, se instalado).
use std::{
    path::{Path, PathBuf},
    process::Command,
};

pub const VIDEO: &[&str] = &["mkv", "mp4", "avi", "webm", "mov", "m4v", "ts", "wmv", "flv", "mpg", "mpeg", "m2ts"];
pub const ARCHIVE: &[&str] = &["zip", "7z", "rar"];
pub const SUBS: &[&str] = &["srt", "ass", "ssa", "vtt", "sub"];

fn ext(p: &Path) -> String {
    p.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase()
}
pub fn is_video(p: &Path) -> bool { VIDEO.contains(&ext(p).as_str()) }
pub fn is_archive(p: &Path) -> bool { ARCHIVE.contains(&ext(p).as_str()) }
pub fn is_sub(p: &Path) -> bool { SUBS.contains(&ext(p).as_str()) }

pub struct Resolved {
    pub path: String,
    pub title: String,
    pub from_archive: bool,
}

fn largest_video(dir: &Path) -> Option<PathBuf> {
    let mut best: Option<(u64, PathBuf)> = None;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).ok()?.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if is_video(&p) {
                let len = e.metadata().map(|m| m.len()).unwrap_or(0);
                if best.as_ref().map(|b| len > b.0).unwrap_or(true) {
                    best = Some((len, p));
                }
            }
        }
    }
    best.map(|b| b.1)
}

/// Teto do que sai de um arquivo compactado (protege o disco de "zip bomb"): 60 GiB.
const MAX_EXTRACT_BYTES: u64 = 60 * 1024 * 1024 * 1024;

fn dir_bytes(dir: &Path) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            match e.metadata() {
                Ok(m) if m.is_dir() => stack.push(e.path()),
                Ok(m) => total = total.saturating_add(m.len()),
                _ => {}
            }
        }
    }
    total
}

fn extract_zip(src: &Path, dest: &Path) -> Result<(), String> {
    let mut total: u64 = 0;
    let f = std::fs::File::open(src).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
    for i in 0..z.len() {
        let mut entry = z.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = entry.enclosed_name() else { continue }; // bloqueia caminhos com ".."
        total = total.saturating_add(entry.size());
        if total > MAX_EXTRACT_BYTES {
            return Err("arquivo compactado grande demais".into());
        }
        let out = dest.join(rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
        } else {
            if let Some(d) = out.parent() {
                std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
            }
            let mut w = std::fs::File::create(&out).map_err(|e| e.to_string())?;
            // o tamanho declarado pode mentir: corta a cópia no que ainda cabe no teto
            let left = MAX_EXTRACT_BYTES.saturating_sub(total.saturating_sub(entry.size()));
            std::io::copy(&mut std::io::Read::take(&mut entry, left + 1), &mut w).map_err(|e| e.to_string())?;
            if w.metadata().map(|m| m.len()).unwrap_or(0) > left {
                return Err("arquivo compactado grande demais".into());
            }
        }
    }
    Ok(())
}

fn extract_external(src: &Path, dest: &Path) -> Result<(), String> {
    let tools: [(&str, Vec<String>); 4] = [
        ("unrar", vec!["x".into(), "-o+".into(), "-y".into(), src.display().to_string(), format!("{}/", dest.display())]),
        ("7z", vec!["x".into(), "-y".into(), format!("-o{}", dest.display()), src.display().to_string()]),
        ("7zz", vec!["x".into(), "-y".into(), format!("-o{}", dest.display()), src.display().to_string()]),
        ("bsdtar", vec!["-xf".into(), src.display().to_string(), "-C".into(), dest.display().to_string()]),
    ];
    for (bin, args) in tools {
        let mut cmd = Command::new(bin);
        cmd.args(&args);
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut cmd, 0x0800_0000);
        if let Ok(st) = cmd.output() {
            if st.status.success() {
                return Ok(());
            }
        }
    }
    if cfg!(windows) {
        return Err("Para abrir arquivos .rar instale o 7-Zip (e coloque o 7z.exe no PATH) ou o UnRAR".into());
    }
    Err("Para abrir arquivos .rar instale uma ferramenta: sudo apt install unrar  (ou p7zip-full / libarchive-tools)".into())
}

pub fn resolve(path: &Path, work: &Path) -> Result<Resolved, String> {
    if !path.is_file() {
        return Err(format!("arquivo não encontrado: {}", path.display()));
    }
    let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("vídeo").to_string();
    if is_video(path) {
        return Ok(Resolved { path: path.display().to_string(), title: name, from_archive: false });
    }
    if !is_archive(path) {
        return Err("formato não suportado (use vídeo, .zip, .7z ou .rar)".into());
    }
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    let stamp = meta.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
    let dest = work.join("extracted").join(format!("{name}-{}-{stamp}", meta.len()));
    if largest_video(&dest).is_none() {
        std::fs::create_dir_all(&dest).map_err(|e| e.to_string())?;
        match ext(path).as_str() {
            "zip" => extract_zip(path, &dest)?,
            "7z" => sevenz_rust2::decompress_file(path, &dest).map_err(|e| format!("7z: {e}"))?,
            _ => extract_external(path, &dest)?,
        }
        // zip confere o teto durante a cópia; 7z e rar saem de bibliotecas/ferramentas externas, então confere depois
        if dir_bytes(&dest) > MAX_EXTRACT_BYTES {
            let _ = std::fs::remove_dir_all(&dest);
            return Err("arquivo compactado grande demais".into());
        }
    }
    let v = largest_video(&dest).ok_or("nenhum vídeo dentro do arquivo compactado")?;
    let title = v.file_stem().and_then(|s| s.to_str()).unwrap_or(&name).to_string();
    Ok(Resolved { path: v.display().to_string(), title, from_archive: true })
}

/* ---- registrar como app padrão para magnet: e stremio:// (só quando o usuário pede) ---- */
#[cfg(windows)]
mod handlers {
    use std::process::Command;

    const SCHEMES: [(&str, &str); 2] = [("magnet", "URL:Magnet Link"), ("stremio", "URL:Stremio Protocol")];

    fn reg(args: &[&str]) -> Result<std::process::Output, String> {
        use std::os::windows::process::CommandExt;
        Command::new("reg").args(args).creation_flags(0x0800_0000).output().map_err(|e| e.to_string())
    }

    pub fn registered() -> bool {
        let exe = std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default();
        SCHEMES.iter().all(|(s, _)| {
            reg(&["query", &format!(r"HKCU\Software\Classes\{s}\shell\open\command"), "/ve"])
                .map(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).contains(&exe))
                .unwrap_or(false)
        })
    }

    pub fn register() -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let cmd = format!("\"{}\" \"%1\"", exe.display());
        for (s, desc) in SCHEMES {
            let base = format!(r"HKCU\Software\Classes\{s}");
            let steps: [Vec<String>; 3] = [
                vec!["add".into(), base.clone(), "/ve".into(), "/d".into(), desc.into(), "/f".into()],
                vec!["add".into(), base.clone(), "/v".into(), "URL Protocol".into(), "/d".into(), "".into(), "/f".into()],
                vec!["add".into(), format!(r"{base}\shell\open\command"), "/ve".into(), "/d".into(), cmd.clone(), "/f".into()],
            ];
            for a in steps {
                let refs: Vec<&str> = a.iter().map(|x| x.as_str()).collect();
                let r = reg(&refs)?;
                if !r.status.success() {
                    return Err(format!("reg falhou: {}", String::from_utf8_lossy(&r.stderr)));
                }
            }
        }
        Ok(())
    }

    pub fn unregister() -> Result<(), String> {
        for (s, _) in SCHEMES {
            let _ = reg(&["delete", &format!(r"HKCU\Software\Classes\{s}"), "/f"]);
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod handlers {
    use std::{path::PathBuf, process::Command};

    fn desktop_path() -> Option<PathBuf> {
        let base = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))?;
        Some(base.join("applications").join("fluxdeck.desktop"))
    }

    pub fn registered() -> bool {
        desktop_path().map(|p| p.exists()).unwrap_or(false)
    }

    fn legacy_desktop_path() -> Option<PathBuf> {
        desktop_path().map(|p| p.with_file_name("torrent-player.desktop"))
    }

    pub fn register() -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let p = desktop_path().ok_or("não achei a pasta de aplicativos do usuário")?;
        std::fs::create_dir_all(p.parent().unwrap()).map_err(|e| e.to_string())?;
        let entry = format!(
            "[Desktop Entry]\nType=Application\nName=FluxDeck\nComment=Assista torrents sem esperar o download\nExec=\"{}\" %u\nTerminal=false\nCategories=AudioVideo;Video;Player;\nMimeType=x-scheme-handler/magnet;x-scheme-handler/stremio;\n",
            exe.display()
        );
        std::fs::write(&p, entry).map_err(|e| e.to_string())?;
        let _ = Command::new("update-desktop-database").arg(p.parent().unwrap()).output();
        let r = Command::new("xdg-mime").args(["default", "fluxdeck.desktop", "x-scheme-handler/magnet", "x-scheme-handler/stremio"]).output().map_err(|e| e.to_string())?;
        if !r.status.success() {
            return Err(format!("xdg-mime falhou: {}", String::from_utf8_lossy(&r.stderr)));
        }
        Ok(())
    }

    pub fn unregister() -> Result<(), String> {
        if let Some(old) = legacy_desktop_path() {
            let _ = std::fs::remove_file(old); // registro da versão com o nome antigo, se existir
        }
        if let Some(p) = desktop_path() {
            if p.exists() {
                std::fs::remove_file(&p).map_err(|e| e.to_string())?;
                let _ = Command::new("update-desktop-database").arg(p.parent().unwrap()).output();
            }
        }
        Ok(())
    }
}

pub fn handlers_registered() -> bool {
    handlers::registered()
}

pub fn register_handlers() -> Result<(), String> {
    handlers::register()
}

pub fn unregister_handlers() -> Result<(), String> {
    handlers::unregister()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("tp-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn zip_picks_largest_video_and_blocks_traversal() {
        let d = tmp("zip");
        let z = d.join("filme.zip");
        {
            let mut w = zip::ZipWriter::new(std::fs::File::create(&z).unwrap());
            let o = zip::write::SimpleFileOptions::default();
            w.start_file("pequeno.mp4", o).unwrap();
            w.write_all(&[0u8; 100]).unwrap();
            w.start_file("pasta/grande.mkv", o).unwrap();
            w.write_all(&[1u8; 5000]).unwrap();
            w.start_file("../fuga.mkv", o).unwrap();
            w.write_all(&[2u8; 9000]).unwrap();
            w.finish().unwrap();
        }
        let r = resolve(&z, &d.join("work")).unwrap();
        assert!(r.from_archive && r.path.ends_with("grande.mkv"), "escolheu {}", r.path);
        assert!(!d.join("fuga.mkv").exists() && !d.join("work").join("fuga.mkv").exists(), "caminho com .. foi extraído");
        // segunda chamada reaproveita o que já foi extraído
        assert_eq!(resolve(&z, &d.join("work")).unwrap().path, r.path);
    }

    #[test]
    fn sevenz_roundtrip() {
        let d = tmp("7z");
        let src = d.join("src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("ep.mkv"), vec![7u8; 4000]).unwrap();
        let z = d.join("ep.7z");
        sevenz_rust2::compress_to_path(&src, &z).unwrap();
        let r = resolve(&z, &d.join("work")).unwrap();
        assert!(r.path.ends_with("ep.mkv"));
    }

    #[test]
    fn direct_video_and_rejects_others() {
        let d = tmp("v");
        let v = d.join("a.mp4");
        std::fs::write(&v, b"x").unwrap();
        assert!(!resolve(&v, &d).unwrap().from_archive);
        let t = d.join("a.txt");
        std::fs::write(&t, b"x").unwrap();
        assert!(resolve(&t, &d).is_err());
        assert!(is_sub(Path::new("x.SRT")) && is_archive(Path::new("a.RAR")));
    }
}
