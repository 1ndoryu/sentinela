//! SG-40/SG-44/SG-46: bloqueo de scripts en `sentinela run` cuando invocan `cargo`/`rustc`
//! directo o trabajo CPU pesado (render/auditar/npm/vite/pytest) en la 66; debe pasar por
//! `sentinela cargo` (pool) o `sentinela run --colab`.

use super::{binario_base, contiene_token, segmentos_shell};
use sentinela_taller::guardia::desenvolver_prefijos;

const TRABAJO_PESADO: &[&str] = &["render", "auditar", "npm", "npm-cli", "npx", "pnpm", "yarn", "vite", "pytest"];
const MSG_CARGO: &str = "sentinela run: no ejecutes scripts con `cargo`/`rustc` directo en la 66; usa `sentinela cargo …` (pool colab-1..2) o `sentinela run --colab -- …`";
const MSG_PESADO: &str = "sentinela run: el script ejecuta trabajo CPU pesado en la 66; usa `sentinela run --colab -- bash <script>` o `sentinela cargo …`";
/// SG-82: fail-closed: sin el script en local no se puede verificar qué ejecuta en la 66.
const MSG_NO_LOCAL: &str = "sentinela run: el script no existe en local (junto al proyecto); no se puede verificar si invoca cargo o trabajo pesado: usa `sentinela run --colab -- …`";

/// ¿El token iniicial parece una ruta a un script ejecutable (p. ej. `./build.sh`)?
fn es_ruta_de_script(token: &str) -> bool {
    token.contains('/') || token.starts_with('.') || token.ends_with(".sh")
}

fn agregar_payload(texto: &str, prof: u8, rutas: &mut Vec<String>) {
    if prof >= 2 { return; }
    for segmento in segmentos_shell(texto) {
        let tokens: Vec<String> = segmento.split_whitespace().map(str::to_owned).collect();
        rutas.extend(scripts_del_comando(&tokens, prof + 1));
    }
}

/// SG-44: rutas de scripts en `bash`/`sh` (también con prefijos neutros/asignaciones,
/// dentro de `bash -c`/`-lc`, `source`/`.`, redirección `< fichero` y ejecución `./script`).
fn scripts_del_comando(comando: &[String], prof: u8) -> Vec<String> {
    let mut rutas = Vec::new();
    let tokens = desenvolver_prefijos(comando);
    let Some(primero) = tokens.first() else { return rutas };
    let nombre = binario_base(primero);
    if matches!(nombre.as_str(), "source" | ".") {
        if let Some(p) = tokens.get(1) {
            if !p.is_empty() { rutas.push(p.clone()); }
        }
        return rutas;
    }
    if !matches!(nombre.as_str(), "bash" | "sh") {
        if es_ruta_de_script(primero) { rutas.push(primero.clone()); }
        return rutas;
    }
    let mut i = 1;
    while i < tokens.len() {
        let t = &tokens[i];
        if t == "--" { i += 1; break; }
        if t.starts_with('-') || t.starts_with('+') {
            let baja = t.to_ascii_lowercase();
            if baja.contains('c') && !baja.starts_with("--") {
                if let Some(texto) = tokens.get(i + 1) { agregar_payload(texto, prof, &mut rutas); }
                return rutas;
            }
            let consume = (baja.ends_with('o') && !baja.starts_with("--"))
                || matches!(baja.as_str(), "--rcfile" | "--init-file");
            i += if consume { 2 } else { 1 };
            continue;
        }
        break;
    }
    if let Some(t) = tokens.get(i) {
        if let Some(p) = t.strip_prefix('<') {
            let destino = if p.is_empty() { tokens.get(i + 1).map(String::as_str).unwrap_or("") } else { p };
            if !destino.is_empty() { rutas.push(destino.to_owned()); }
        } else if !t.is_empty() {
            rutas.push(t.clone());
        }
    }
    rutas
}

fn lineas_utiles(texto: &str) -> impl Iterator<Item = &str> {
    texto.lines().filter_map(|linea| {
        let limpia = linea.split(" #").next().unwrap_or(linea).trim();
        (!limpia.is_empty() && !limpia.starts_with('#')).then_some(limpia)
    })
}

fn texto_invoca(texto: &str, tokens: &[&str]) -> bool {
    lineas_utiles(texto).any(|linea| {
        let baja = linea.to_ascii_lowercase();
        tokens.iter().any(|t| contiene_token(&baja, t))
    })
}

/// SG-40: ¿el script llama a `cargo`/`rustc` directamente? Ignora líneas de comentario.
fn texto_invoca_cargo(texto: &str) -> bool {
    texto_invoca(texto, &["cargo", "rustc"])
}

/// SG-46: ¿el script ejecuta trabajo CPU no-cargo que deba ir a `--colab`?
fn texto_trabajo_pesado(texto: &str) -> bool {
    texto_invoca(texto, TRABAJO_PESADO)
}

/// SG-40/SG-44/SG-46: un script con `cargo`/`rustc` directo o trabajo pesado no puede correr bajo
/// `sentinela run` en la 66: debe pasar por `sentinela cargo` (pool) o `--colab`.
#[cfg(test)]
fn bloqueo_script_en(cwd: &std::path::Path, comando: &[String]) -> Option<&'static str> {
    bloqueo_script_en_bases(&[cwd.to_path_buf()], comando)
}

/// SG-82: las rutas relativas se resuelven contra las carpetas del proyecto (cwd y `<area>/<id>`);
/// si el script no está en local se bloquea (fail-closed) en vez de ejecutarlo a ciegas en la 66.
fn bloqueo_script_en_bases(bases: &[std::path::PathBuf], comando: &[String]) -> Option<&'static str> {
    for ruta in scripts_del_comando(comando, 0) {
        let p = std::path::Path::new(&ruta);
        let candidato = if p.is_absolute() {
            p.canonicalize().ok()
        } else {
            bases.iter().filter_map(|base| base.join(p).canonicalize().ok()).next()
        };
        // SG-82: antes, sin candidato se seguía (fail-open) y un script solo-remoto corría sin revisar.
        let Some(candidato) = candidato else { return Some(MSG_NO_LOCAL) };
        let Ok(texto) = std::fs::read_to_string(candidato) else { return Some(MSG_NO_LOCAL) };
        if texto_invoca_cargo(&texto) { return Some(MSG_CARGO); }
        if texto_trabajo_pesado(&texto) { return Some(MSG_PESADO); }
    }
    None
}

pub(super) fn bloqueo_script(comando: &[String], proyecto: &Option<String>, area: &Option<String>) -> Option<&'static str> {
    let cwd = std::env::current_dir().unwrap_or_default();
    let mut bases = vec![cwd.clone()];
    if let Some(id) = proyecto {
        let base = area.as_ref().map(std::path::PathBuf::from).unwrap_or_else(|| cwd.clone());
        if let Ok(canon_base) = base.canonicalize() { if let Ok(canon_proy) = canon_base.join(id).canonicalize() { if canon_proy.starts_with(&canon_base) { bases.push(canon_proy); } } }
    }
    bloqueo_script_en_bases(&bases, comando)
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
        assert!(bloqueo_script_en(&dir, &vecs(&["env", "X=1", "bash", "build.sh"])).is_some());
        assert!(bloqueo_script_en(&dir, &vecs(&["timeout", "5", "bash", "build.sh"])).is_some());
        assert!(bloqueo_script_en(&dir, &vecs(&["./build.sh"])).is_some());
        assert!(bloqueo_script_en(&dir, &vecs(&["source", "build.sh"])).is_some());
        assert!(bloqueo_script_en(&dir, &vecs(&["bash", "-c", "source build.sh"])).is_some());
        assert!(bloqueo_script_en(&dir, &vecs(&["bash", "-c", "env X=1 bash build.sh"])).is_some());
        assert!(bloqueo_script_en(&dir, &vecs(&["bash", "-c", "bash < build.sh"])).is_some());
        assert!(bloqueo_script_en(&dir, &vecs(&["bash", "diag.sh"])).is_none());
        assert!(bloqueo_script_en(&dir, &vecs(&["env", "X=1", "bash", "diag.sh"])).is_none());
        assert!(bloqueo_script_en(&dir, &vecs(&["bash", "-c", "tail -5 x"])).is_none());
        assert_eq!(scripts_del_comando(&vecs(&["bash", "-euo", "pipefail", "build.sh"]), 0), vec!["build.sh".to_owned()]);
        assert!(texto_invoca_cargo("rustc --version"));
        assert!(!texto_invoca_cargo("# cargo test\necho listo"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn bloquea_scripts_de_cpu_pesada_sugiere_colab() {
        let dir = std::env::temp_dir().join(format!("sentinela-run-pesado-{}", std::process::id()));
        assert!(std::fs::create_dir_all(&dir).is_ok());
        let audio = dir.join("sweep.sh");
        assert!(std::fs::write(&audio, "#!/usr/bin/env bash\n\"$BIN\" render x.wav\n\"$BIN\" auditar x.wav\n").is_ok());
        let msg = bloqueo_script_en(&dir, &vecs(&["bash", "sweep.sh"]));
        assert!(msg.is_some_and(|m| m.contains("--colab")));
        assert!(bloqueo_script_en(&dir, &vecs(&["bash", "-c", "source sweep.sh"])).is_some_and(|m| m.contains("--colab")));
        let web = dir.join("web.sh");
        assert!(std::fs::write(&web, "#!/bin/sh\nnpm --prefix interfaz run build\n").is_ok());
        assert!(bloqueo_script_en(&dir, &vecs(&["bash", "web.sh"])).is_some());
        let nodo = dir.join("nodo.sh");
        assert!(std::fs::write(&nodo, "#!/bin/sh\nnode /usr/lib/node_modules/npm/bin/npm-cli.js ci\n").is_ok());
        assert!(bloqueo_script_en(&dir, &vecs(&["bash", "nodo.sh"])).is_some_and(|m| m.contains("--colab")));
        assert!(texto_trabajo_pesado("vite build"));
        assert!(!texto_trabajo_pesado("# render comentado\ntail -5 x"));
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn sg82_script_inexistente_en_local_bloquea_fail_closed() {
        let dir = std::env::temp_dir().join(format!("sentinela-run-sg82-{}", std::process::id()));
        assert!(std::fs::create_dir_all(&dir).is_ok());
        let m = bloqueo_script_en(&dir, &vecs(&["bash", "solo-remoto.sh"]));
        assert!(m.is_some_and(|x| x.contains("--colab")), "sin script local no se ejecuta a ciegas: {m:?}");
        assert!(bloqueo_script_en(&dir, &vecs(&["bash", "-c", "bash solo-remoto.sh"])).is_some());
        let proy = dir.join("mi-proy");
        assert!(std::fs::create_dir_all(&proy).is_ok());
        assert!(std::fs::write(proy.join("build.sh"), "#!/bin/sh\ncargo build\n").is_ok());
        assert!(bloqueo_script_en_bases(&[dir.clone(), proy.clone()], &vecs(&["bash", "build.sh"])).is_some(), "resuelve contra la carpeta del proyecto");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
