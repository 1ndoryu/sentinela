//! SG-40: bloqueo de scripts (`bash foo.sh`) que invocan `cargo`/`rustc` directo dentro de
//! `sentinela run` en la 66; el trabajo debe pasar por `sentinela cargo` (pool) o `--colab`.

use super::{binario_base, contiene_token, segmentos_shell};

/// SG-40: rutas de scripts ejecutados con `bash`/`sh` (`bash script.sh`, `sh -e script.sh`),
/// también dentro de un `bash -c`/`-lc`.
fn scripts_del_comando(comando: &[String], prof: u8) -> Vec<String> {
    let mut rutas = Vec::new();
    let Some(primero) = comando.first() else { return rutas };
    if !matches!(binario_base(primero).as_str(), "bash" | "sh") { return rutas; }
    let mut i = 1;
    let mut payload = None;
    while i < comando.len() {
        let t = &comando[i];
        if t == "--" { i += 1; break; }
        if t.starts_with('-') || t.starts_with('+') {
            let baja = t.to_ascii_lowercase();
            if baja.contains('c') && !baja.starts_with("--") {
                payload = comando.get(i + 1).cloned();
                break;
            }
            let consume = (baja.ends_with('o') && !baja.starts_with("--"))
                || matches!(baja.as_str(), "--rcfile" | "--init-file");
            i += if consume { 2 } else { 1 };
            continue;
        }
        break;
    }
    if let Some(texto) = payload {
        if prof < 2 {
            for segmento in segmentos_shell(&texto) {
                let tokens: Vec<String> = segmento.split_whitespace().map(str::to_owned).collect();
                rutas.extend(scripts_del_comando(&tokens, prof + 1));
            }
        }
        return rutas;
    }
    if let Some(t) = comando.get(i) {
        if !t.is_empty() { rutas.push(t.clone()); }
    }
    rutas
}

/// SG-40: ¿el script llama a `cargo`/`rustc` directamente? Ignora líneas de comentario.
fn texto_invoca_cargo(texto: &str) -> bool {
    texto.lines().any(|linea| {
        let limpia = linea.split(" #").next().unwrap_or(linea).trim();
        if limpia.is_empty() || limpia.starts_with('#') { return false; }
        let baja = limpia.to_ascii_lowercase();
        contiene_token(&baja, "cargo") || contiene_token(&baja, "rustc")
    })
}

/// SG-40: un script (`bash foo.sh`) que invoca `cargo`/`rustc` directo no puede correr bajo
/// `sentinela run` en la 66: debe pasar por `sentinela cargo` (pool) o `--colab`.
fn bloqueo_script_en(cwd: &std::path::Path, comando: &[String]) -> Option<&'static str> {
    for ruta in scripts_del_comando(comando, 0) {
        let p = std::path::Path::new(&ruta);
        let candidato = if p.is_absolute() {
            p.canonicalize().ok()
        } else {
            let Ok(base) = cwd.canonicalize() else { continue };
            let unido = base.join(p);
            unido.canonicalize().ok().filter(|canon| canon.starts_with(&base))
        };
        let Some(candidato) = candidato else { continue };
        let Ok(texto) = std::fs::read_to_string(candidato) else { continue };
        if texto_invoca_cargo(&texto) {
            return Some("sentinela run: no ejecutes scripts con `cargo`/`rustc` directo en la 66; usa `sentinela cargo …` (va a colab-1) o `sentinela run --colab -- …`");
        }
    }
    None
}

pub(super) fn bloqueo_script(comando: &[String]) -> Option<&'static str> {
    let cwd = std::env::current_dir().unwrap_or_default();
    bloqueo_script_en(&cwd, comando)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn vecs(s: &[&str]) -> Vec<String> { s.iter().map(|x| (*x).to_owned()).collect() }

    #[test]
    fn bloquea_scripts_con_cargo_en_run() {
        let dir = std::env::temp_dir().join(format!("sentinela-run-script-{}", std::process::id()));
        assert!(std::fs::create_dir_all(&dir).is_ok());
        let build = dir.join("build.sh");
        assert!(std::fs::write(&build, "#!/usr/bin/env bash\n( cargo test --profile release-rapido rd_e3 -- --ignored ) | tee x | tail\n").is_ok());
        let diag = dir.join("diag.sh");
        assert!(std::fs::write(&diag, "#!/bin/sh\n# no cargo aqui\ntail -5 x\n").is_ok());
        assert!(bloqueo_script_en(&dir, &vecs(&["bash", "build.sh"])).is_some());
        assert!(bloqueo_script_en(&dir, &vecs(&["sh", "-e", "build.sh"])).is_some());
        assert!(bloqueo_script_en(&dir, &vecs(&["bash", "-lc", "bash build.sh"])).is_some());
        assert!(bloqueo_script_en(&dir, &vecs(&["bash", "diag.sh"])).is_none());
        assert!(bloqueo_script_en(&dir, &vecs(&["bash", "-c", "tail -5 x"])).is_none());
        assert_eq!(scripts_del_comando(&vecs(&["bash", "-euo", "pipefail", "build.sh"]), 0), vec!["build.sh".to_owned()]);
        assert!(texto_invoca_cargo("rustc --version"));
        assert!(!texto_invoca_cargo("# cargo test\necho listo"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
