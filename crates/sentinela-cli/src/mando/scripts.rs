//! SG-40/SG-44/SG-46: bloqueo de scripts en `sentinela run` cuando invocan `cargo`/`rustc`
//! directo o trabajo CPU pesado (render/auditar/npm/vite/pytest) en la 66; debe pasar por
//! `sentinela cargo` (pool) o `sentinela run --colab`.

use super::{binario_base, contiene_token, segmentos_shell};
use sentinela_base::guardia::desenvolver_prefijos;

const TRABAJO_PESADO: &[&str] = &["render", "auditar", "npm", "npm-cli", "npx", "pnpm", "yarn", "vite", "pytest"];
const MSG_CARGO: &str = "sentinela run: no ejecutes scripts con `cargo`/`rustc` directo en la 66; usa `sentinela cargo …` (pool colab-1..2) o `sentinela run --colab -- …`";
const MSG_PESADO: &str = "sentinela run: el script ejecuta trabajo CPU pesado en la 66; usa `sentinela run --colab -- bash <script>` o `sentinela cargo …`";
/// SG-82: fail-closed: sin el script en local no se puede verificar qué ejecuta en la 66.
/// SG-116: un script que vuelca base64/binario a stdout sin redirigir crea la linea gigante del caso 2026-12-23.
const MSG_SALIDA: &str = "sentinela run: el script vuelca base64 o un binario a stdout sin redirigir (linea gigante que cuelga al agente); escribe a archivo (`base64 <fichero> > <fichero>.b64`) o usa `sentinela run --out <archivo>`";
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

const BINARIOS_VOLCADOS: &[&str] = &[".wav", ".mp3", ".flac", ".ogg", ".mp4", ".png", ".jpg", ".jpeg", ".gif", ".zip", ".tar", ".gz", ".bin", ".exe", ".dll", ".so", ".o", ".a"];

/// SG-116: alguna linea vuelca base64 de fichero (sin -d ni redireccion) o cat de binario a stdout.
/// Es el patron del raw de 2 MB del 2026-12-23 (script con base64 -w0 de un wav).
fn texto_vuelca_binario(texto: &str) -> bool {
    lineas_utiles(texto).any(|linea| {
        let tokens: Vec<&str> = linea.split_whitespace().collect();
        if tokens.is_empty() || linea.contains('>') { return false; }
        let decodifica = tokens.iter().any(|t| *t == "-d" || *t == "--decode" || (t.starts_with('-') && !t.starts_with("--") && t[1..].chars().any(|c| c == 'd')));
        let es_base64 = tokens.iter().any(|t| binario_base(t) == "base64");
        let cat_binario = tokens.first().is_some_and(|p| binario_base(p) == "cat")
            && tokens[1..].iter().any(|t| BINARIOS_VOLCADOS.iter().any(|e| t.trim_matches('"').to_ascii_lowercase().ends_with(e)));
        (es_base64 && !decodifica) || cat_binario
    })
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
        if texto_vuelca_binario(&texto) { return Some(MSG_SALIDA); }
    }
    None
}

fn bases_script(proyecto: &Option<String>, area: &Option<String>) -> Vec<std::path::PathBuf> {
    let cwd = std::env::current_dir().unwrap_or_default();
    let mut bases = vec![cwd.clone()];
    if let Some(id) = proyecto {
        let base = area.as_ref().map(std::path::PathBuf::from).unwrap_or_else(|| cwd.clone());
        if let Ok(canon_base) = base.canonicalize() { if let Ok(canon_proy) = canon_base.join(id).canonicalize() { if canon_proy.starts_with(&canon_base) { bases.push(canon_proy); } } }
    }
    bases
}

pub(super) fn bloqueo_script(comando: &[String], proyecto: &Option<String>, area: &Option<String>) -> Option<&'static str> {
    bloqueo_script_en_bases(&bases_script(proyecto, area), comando)
}

/// SG-116: en --colab no aplican cargo/pesado, pero el volcado a stdout tampoco debe correr
/// (salvo que el llamante pida --out, que manda la salida a fichero sin imprimirla).
pub(super) fn bloqueo_salida_script(comando: &[String], proyecto: &Option<String>, area: &Option<String>) -> Option<&'static str> {
    bloqueo_salida_en_bases(&bases_script(proyecto, area), comando)
}

/// SG-170: lectura pura en `--colab`/`--colab-gpu`; en GPU ni `/content` justifica la GPU.
pub(super) fn bloqueo_lectura_pura_colab(comando: &[String], texto: &str, colab_gpu: bool) -> Option<String> {
    if !crate::lectura::es_lectura_pura(comando) { return None; }
    let usa_content = texto.contains("/content");
    if !colab_gpu && usa_content { return None; }
    let sugerencia = if usa_content {
        format!("sentinela run --colab -- {texto} (lectura pura: usa CPU Colab, no GPU)")
    } else {
        format!("sentinela run -- {texto} (lectura pura en la 66 sin cm-heavy ni cuota Colab)")
    };
    Some(format!("sentinela run --colab: `{texto}` es lectura pura; usa `{sugerencia}`"))
}

/// SG-211: primer base con `rel` como archivo real (p. ej. `scripts/build-interfaz.mjs`).
fn base_con_archivo(bases: &[std::path::PathBuf], rel: &str) -> Option<std::path::PathBuf> {
    bases.iter().filter_map(|b| b.join(rel).canonicalize().ok()).find(|p| p.is_file())
}

/// SG-211: tokens de un segmento sin comillas (`FOO=1`, `env`, `timeout 5` los quita desenvolver).
fn tokens_de(segmento: &str) -> Vec<String> {
    segmento.split_whitespace().map(|t| t.trim_matches(|c| c == '"' || c == '\'').to_owned()).collect()
}

/// SG-211: ¿el segmento es un `tsc`/`vite`/`npm run build` manual? `tsc --noEmit` es typecheck.
fn segmento_build_manual(segmento: &str) -> bool {
    let tokens = tokens_de(segmento);
    let resto = desenvolver_prefijos(&tokens);
    let Some(primero) = resto.first() else { return false };
    let nombre = binario_base(primero);
    if nombre == "tsc" { return !resto.iter().any(|t| t == "--noEmit"); }
    if nombre == "vite" { return true; }
    if matches!(nombre.as_str(), "npx" | "pnpx" | "bunx") {
        return resto[1..].iter().find(|t| !t.starts_with('-')).is_some_and(|t| {
            let b = binario_base(t);
            b == "vite" || (b == "tsc" && !resto.iter().any(|x| x == "--noEmit"))
        });
    }
    if matches!(nombre.as_str(), "npm" | "pnpm" | "yarn" | "bun") {
        if resto.windows(2).any(|w| w[0] == "run" && (w[1] == "build" || w[1].starts_with("build:"))) { return true; }
        return resto[1..].iter().find(|t| !t.starts_with('-')).is_some_and(|t| matches!(t.as_str(), "build" | "build:web" | "build:interfaz"));
    }
    false
}

/// SG-211: ¿el texto del script lanza `tsc`/`vite`/`npm run build` a mano?
fn texto_build_manual(texto: &str) -> bool {
    lineas_utiles(texto).any(|linea| segmentos_shell(linea).iter().any(|s| segmento_build_manual(s)))
}

/// SG-211: texto de un script del comando resuelto contra las bases del proyecto.
fn leer_script(ruta: &str, bases: &[std::path::PathBuf]) -> Option<String> {
    let p = std::path::Path::new(ruta);
    let candidato = if p.is_absolute() {
        p.canonicalize().ok()
    } else {
        bases.iter().filter_map(|base| base.join(p).canonicalize().ok()).next()
    }?;
    std::fs::read_to_string(candidato).ok()
}

/// SG-211: `tsc`/`vite`/`npm run build` a mano con `scripts/build-interfaz.mjs` en el proyecto;
/// salvo que el comando o el script usen `build-interfaz.mjs` o `build-windows.mjs`.
fn bloqueo_build_manual_en_bases(bases: &[std::path::PathBuf], comando: &[String]) -> Option<String> {
    let raiz = base_con_archivo(bases, "scripts/build-interfaz.mjs")?;
    let directo = segmentos_shell(&comando.join(" ")).iter().any(|s| segmento_build_manual(s));
    let en_script = scripts_del_comando(comando, 0).iter().any(|ruta| {
        leer_script(ruta, bases).is_some_and(|texto| {
            !texto_invoca(&texto, &["build-interfaz.mjs", "build-windows.mjs"]) && texto_build_manual(&texto)
        })
    });
    (directo || en_script).then(|| format!(
        "guardia: no lances `tsc`/`vite`/`npm run build` a mano con `scripts/build-interfaz.mjs` en el proyecto ({}); usa `node scripts/build-interfaz.mjs` (o `node scripts/build-windows.mjs` para Windows)",
        raiz.display()
    ))
}

/// SG-211: `cargo xwin` a mano con `scripts/build-windows.mjs` en el proyecto.
fn bloqueo_xwin_manual_en_bases(bases: &[std::path::PathBuf], comando: &[String]) -> Option<String> {
    let raiz = base_con_archivo(bases, "scripts/build-windows.mjs")?;
    let xwin = segmentos_shell(&comando.join(" ")).iter().any(|segmento| {
        let tokens = tokens_de(segmento);
        let resto = desenvolver_prefijos(&tokens);
        let nombre = resto.first().map(|t| binario_base(t)).unwrap_or_default();
        (nombre == "cargo" && resto.get(1).map(String::as_str) == Some("xwin"))
            || nombre == "cargo-xwin"
            || (matches!(nombre.as_str(), "bash" | "sh")
                && resto.windows(2).any(|w| binario_base(&w[0]) == "cargo" && w[1] == "xwin"))
    });
    xwin.then(|| format!(
        "guardia: `cargo xwin` a mano con `scripts/build-windows.mjs` en el proyecto ({}); usa `node scripts/build-windows.mjs`",
        raiz.display()
    ))
}

/// SG-211: `_tmp_*.sh` con `cargo build`/`cargo test` en `--colab`: usa `sentinela cargo`.
fn bloqueo_tmp_cargo_en_bases(bases: &[std::path::PathBuf], comando: &[String]) -> Option<String> {
    for ruta in scripts_del_comando(comando, 0) {
        let nombre = binario_base(&ruta);
        if !(nombre.starts_with("_tmp_") && nombre.ends_with(".sh")) { continue; }
        let Some(texto) = leer_script(&ruta, bases) else { continue };
        if texto_invoca(&texto, &["cargo build", "cargo test"]) {
            return Some(format!("sentinela run --colab: no uses `{nombre}` con `cargo build`/`cargo test`; usa `sentinela cargo …` (pool) o `sentinela cargo --en-head …`"));
        }
    }
    None
}

/// SG-211: bloqueos de builds manuales (interfaz y Windows) en `sentinela run`.
pub(super) fn bloqueo_builds_manual(comando: &[String], proyecto: &Option<String>, area: &Option<String>) -> Option<String> {
    let bases = bases_script(proyecto, area);
    bloqueo_build_manual_en_bases(&bases, comando).or_else(|| bloqueo_xwin_manual_en_bases(&bases, comando))
}

/// SG-211: `sentinela cargo xwin …` se redirige a `scripts/build-windows.mjs` si existe.
pub(super) fn bloqueo_xwin_cargo(args: &[String], proyecto: &Option<String>, area: &Option<String>) -> Option<String> {
    let (_, _, resto) = sentinela_taller::paquete::cargo::partir_completa(args);
    let (_, _, proyecto_flag, cargo_args, _, _) = sentinela_taller::paquete::cargo::partir_flags(&resto).ok()?;
    let mut comando = vec!["cargo".to_owned()];
    comando.extend(cargo_args);
    let id = proyecto.clone().or(proyecto_flag);
    bloqueo_xwin_manual_en_bases(&bases_script(&id, area), &comando)
}

/// SG-202 P2: bloqueos de comando en `--colab` (salida base64, node envuelto, lectura pura).
pub(super) fn bloqueos_colab(comando: &[String], sin_out: bool, proyecto: &Option<String>, area: &Option<String>, colab_gpu: bool) -> Option<String> {
    // SG-211: builds manuales de interfaz/Windows y `_tmp_*.sh` con cargo no corren en la sesion Colab.
    if let Some(msg) = bloqueo_builds_manual(comando, proyecto, area) { return Some(msg); }
    if let Some(msg) = bloqueo_tmp_cargo_en_bases(&bases_script(proyecto, area), comando) { return Some(msg); }
    // SG-116: en --colab un script local que vuelca base64/binario a stdout se bloquea (salvo --out).
    if sin_out {
        if let Some(msg) = bloqueo_salida_script(comando, proyecto, area) {
            return Some(msg.to_string());
        }
    }
    if let Some(canon) = sentinela_base::guardia::bloqueo_node_envuelto(comando) {
        return Some(format!("sentinela run --colab: no envuelvas npm/vite con `node …`; usa `sentinela run --colab -- {canon}`"));
    }
    // SG-58: una lectura pura sobre la réplica no justifica Colab (225 s y 6 MB por un `ls`);
    // la 66 la responde sin `cm-heavy`, salvo que apunte a `/content`, que solo existe allí.
    // SG-170: en GPU una lectura pura tampoco se justifica aunque use `/content`; va a CPU Colab.
    if sin_out {
        let texto = comando.join(" ");
        if let Some(msg) = bloqueo_lectura_pura_colab(comando, &texto, colab_gpu) {
            return Some(msg);
        }
    }
    None
}

/// SG-203: en `--colab` un script con `cargo` directo no se bloquea (corre en Colab, no en la 66),
/// pero no hereda `--profile release-rapido` ni el aviso de `--release`; se avisa sin bloquear.
pub(super) fn aviso_script_cargo_colab(comando: &[String], proyecto: &Option<String>, area: &Option<String>) -> Option<String> {
    for ruta in scripts_del_comando(comando, 0) {
        let p = std::path::Path::new(&ruta);
        let candidato = if p.is_absolute() {
            p.canonicalize().ok()
        } else {
            bases_script(proyecto, area).iter().filter_map(|base| base.join(p).canonicalize().ok()).next()
        };
        let Some(candidato) = candidato else { continue };
        let Ok(texto) = std::fs::read_to_string(candidato) else { continue };
        if texto_invoca_cargo(&texto) {
            return Some("sentinela run --colab: el script invoca `cargo` directo; comparte /content/target/<proyecto> con `sentinela cargo`, pero no hereda `--profile release-rapido`: para builds usa `sentinela cargo …` o añade `--profile release-rapido` al script".to_owned());
        }
    }
    None
}

#[cfg(test)]
fn bloqueo_salida_en(cwd: &std::path::Path, comando: &[String]) -> Option<&'static str> {
    bloqueo_salida_en_bases(&[cwd.to_path_buf()], comando)
}

fn bloqueo_salida_en_bases(bases: &[std::path::PathBuf], comando: &[String]) -> Option<&'static str> {
    for ruta in scripts_del_comando(comando, 0) {
        let p = std::path::Path::new(&ruta);
        let candidato = if p.is_absolute() {
            p.canonicalize().ok()
        } else {
            bases.iter().filter_map(|base| base.join(p).canonicalize().ok()).next()
        };
        let Some(candidato) = candidato else { return Some(MSG_NO_LOCAL) };
        let Ok(texto) = std::fs::read_to_string(candidato) else { return Some(MSG_NO_LOCAL) };
        if texto_vuelca_binario(&texto) { return Some(MSG_SALIDA); }
    }
    None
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

    #[test]
    fn sg116_script_que_vuelca_base64_o_binario_bloquea() {
        let dir = std::env::temp_dir().join(format!("sentinela-run-sg116-{}", std::process::id()));
        assert!(std::fs::create_dir_all(&dir).is_ok());
        let malo = dir.join("malo.sh");
        assert!(std::fs::write(&malo, "#!/usr/bin/env bash\nbase64 -w0 \"$OUT/09.wav\"\n").is_ok());
        let bueno = dir.join("bueno.sh");
        assert!(std::fs::write(&bueno, "#!/usr/bin/env bash\nbase64 -w0 in.wav > out.b64\n").is_ok());
        let dec = dir.join("dec.sh");
        assert!(std::fs::write(&dec, "#!/usr/bin/env bash\nbase64 -d in.b64\n").is_ok());
        let cat = dir.join("cat.sh");
        assert!(std::fs::write(&cat, "#!/usr/bin/env bash\ncat audio.wav\n").is_ok());
        let catok = dir.join("catok.sh");
        assert!(std::fs::write(&catok, "#!/usr/bin/env bash\ncat audio.wav > copia.wav\n").is_ok());
        assert!(bloqueo_salida_en(&dir, &vecs(&["bash", "malo.sh"])).is_some_and(|m| m.contains("--out")));
        assert!(bloqueo_script_en(&dir, &vecs(&["bash", "malo.sh"])).is_some());
        assert!(bloqueo_salida_en(&dir, &vecs(&["bash", "bueno.sh"])).is_none());
        assert!(bloqueo_salida_en(&dir, &vecs(&["bash", "dec.sh"])).is_none());
        assert!(bloqueo_salida_en(&dir, &vecs(&["bash", "cat.sh"])).is_some());
        assert!(bloqueo_salida_en(&dir, &vecs(&["bash", "catok.sh"])).is_none());
        assert!(bloqueo_salida_en(&dir, &vecs(&["bash", "-c", "echo hola"])).is_none());
        assert!(texto_vuelca_binario("base64 -w0 \"x.wav\""));
        assert!(!texto_vuelca_binario("base64 -w0 x.wav > x.b64"));
        assert!(!texto_vuelca_binario("base64 --decode x.b64"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sg203_script_con_cargo_en_colab_no_se_bloquea_pero_avisa() {
        let dir = std::env::temp_dir().join(format!("sentinela-run-sg203-{}", std::process::id()));
        let proy = dir.join("mi-proy");
        assert!(std::fs::create_dir_all(&proy).is_ok());
        assert!(std::fs::write(proy.join("build.sh"), "#!/usr/bin/env bash\ncargo build --release\n").is_ok());
        let cmd = vecs(&["bash", "build.sh"]);
        let proyecto = Some("mi-proy".to_owned());
        let area = Some(dir.display().to_string());
        // En la 66 el script con cargo directo se bloquea y se redirige a `sentinela cargo`/`--colab`.
        assert!(bloqueo_script(&cmd, &proyecto, &area).is_some_and(|m| m.contains("sentinela cargo")));
        // En --colab corre en la sesión Colab: no se bloquea, pero se avisa de que no hereda el perfil rápido.
        assert!(bloqueos_colab(&cmd, true, &proyecto, &area, false).is_none());
        let aviso = aviso_script_cargo_colab(&cmd, &proyecto, &area);
        assert!(aviso.as_deref().is_some_and(|m| m.contains("release-rapido")), "{aviso:?}");
        assert!(aviso_script_cargo_colab(&vecs(&["bash", "-c", "echo hola"]), &proyecto, &area).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn sg211_bloquea_builds_manuales_si_existen_los_scripts() {
        let dir = std::env::temp_dir().join(format!("sentinela-sg211-build-{}", std::process::id()));
        let scripts = dir.join("scripts");
        assert!(std::fs::create_dir_all(&scripts).is_ok());
        let cmd = |xs: &[&str]| vecs(xs);
        // Sin `scripts/build-interfaz.mjs` ni `build-windows.mjs` nada se bloquea.
        assert!(bloqueo_build_manual_en_bases(std::slice::from_ref(&dir), &cmd(&["npm", "run", "build"])).is_none());
        assert!(bloqueo_xwin_manual_en_bases(std::slice::from_ref(&dir), &cmd(&["cargo", "xwin", "check"])).is_none());
        assert!(std::fs::write(scripts.join("build-interfaz.mjs"), "// build\n").is_ok());
        assert!(std::fs::write(scripts.join("build-windows.mjs"), "// windows\n").is_ok());
        // Directos: `tsc`/`vite`/`npm run build` manuales.
        for caso in [
            vec!["npm", "run", "build"], vec!["pnpm", "run", "build:web"], vec!["yarn", "build"],
            vec!["npx", "vite", "build"], vec!["tsc", "-p", "."], vec!["bash", "-c", "cd web && vite build"],
            vec!["env", "X=1", "npm", "--prefix", "web", "run", "build"],
        ] {
            assert!(bloqueo_build_manual_en_bases(std::slice::from_ref(&dir), &cmd(&caso)).is_some(), "{caso:?}");
        }
        // El typecheck ligero y los scripts del proyecto no se bloquean.
        for caso in [
            vec!["tsc", "--noEmit"], vec!["npx", "tsc", "--noEmit"], vec!["npm", "run", "typecheck"],
            vec!["node", "scripts/build-interfaz.mjs"], vec!["node", "scripts/build-windows.mjs"], vec!["ls"],
        ] {
            assert!(bloqueo_build_manual_en_bases(std::slice::from_ref(&dir), &cmd(&caso)).is_none(), "{caso:?}");
        }
        // Un script que llama a `vite` directo se bloquea; el que pasa por build-windows.mjs no.
        assert!(std::fs::write(dir.join("directo.sh"), "#!/bin/sh\nnpx vite build\n").is_ok());
        assert!(std::fs::write(dir.join("por_script.sh"), "#!/bin/sh\nnode scripts/build-windows.mjs\n").is_ok());
        assert!(bloqueo_build_manual_en_bases(std::slice::from_ref(&dir), &cmd(&["bash", "directo.sh"])).is_some());
        assert!(bloqueo_build_manual_en_bases(std::slice::from_ref(&dir), &cmd(&["bash", "por_script.sh"])).is_none());
        // `cargo xwin` manual se redirige a build-windows.mjs (directo o dentro de bash -c).
        assert!(bloqueo_xwin_manual_en_bases(std::slice::from_ref(&dir), &cmd(&["cargo", "xwin", "check", "-p", "x"])).is_some());
        assert!(bloqueo_xwin_manual_en_bases(std::slice::from_ref(&dir), &cmd(&["bash", "-c", "cargo xwin build"])).is_some());
        assert!(bloqueo_xwin_manual_en_bases(std::slice::from_ref(&dir), &cmd(&["cargo", "test"])).is_none());
        assert!(bloqueo_xwin_manual_en_bases(std::slice::from_ref(&dir), &cmd(&["node", "scripts/build-windows.mjs"])).is_none());
        // `_tmp_*.sh` con cargo build/test en --colab: vetado; el que no usa cargo pasa.
        assert!(std::fs::write(dir.join("_tmp_build.sh"), "#!/bin/sh\ncargo build --release\n").is_ok());
        assert!(std::fs::write(dir.join("_tmp_ok.sh"), "#!/bin/sh\necho listo\n").is_ok());
        assert!(bloqueo_tmp_cargo_en_bases(std::slice::from_ref(&dir), &cmd(&["bash", "_tmp_build.sh"])).is_some_and(|m| m.contains("sentinela cargo")));
        assert!(bloqueo_tmp_cargo_en_bases(std::slice::from_ref(&dir), &cmd(&["bash", "_tmp_ok.sh"])).is_none());
        assert!(bloqueo_tmp_cargo_en_bases(std::slice::from_ref(&dir), &cmd(&["bash", "directo.sh"])).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sg211_cargo_xwin_y_colab_usan_los_scripts_del_proyecto() {
        let dir = std::env::temp_dir().join(format!("sentinela-sg211-cargo-{}", std::process::id()));
        let proy = dir.join("mi-proy");
        let scripts = proy.join("scripts");
        assert!(std::fs::create_dir_all(&scripts).is_ok());
        assert!(std::fs::write(scripts.join("build-windows.mjs"), "// windows\n").is_ok());
        let area = Some(dir.display().to_string());
        let proyecto = Some("mi-proy".to_owned());
        let xwin = vecs(&["xwin", "check", "-p", "x"]);
        assert!(bloqueo_xwin_cargo(&xwin, &proyecto, &area).is_some_and(|m| m.contains("build-windows.mjs")));
        assert!(bloqueo_xwin_cargo(&vecs(&["--env=A=1", "xwin", "build"]), &proyecto, &area).is_some());
        assert!(bloqueo_xwin_cargo(&vecs(&["test", "-p", "x"]), &proyecto, &area).is_none());
        assert!(bloqueo_xwin_cargo(&xwin, &Some("otro".to_owned()), &area).is_none());
        // En --colab, `cargo xwin` a mano se bloquea con el mismo mensaje.
        let cmd = vecs(&["cargo", "xwin", "check"]);
        assert!(bloqueos_colab(&cmd, true, &proyecto, &area, false).is_some_and(|m| m.contains("build-windows.mjs")));
        // `_tmp_*.sh` con cargo test en --colab se veta.
        assert!(std::fs::write(proy.join("_tmp_prueba.sh"), "#!/bin/sh\ncargo test\n").is_ok());
        assert!(bloqueos_colab(&vecs(&["bash", "_tmp_prueba.sh"]), true, &proyecto, &area, false).is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
