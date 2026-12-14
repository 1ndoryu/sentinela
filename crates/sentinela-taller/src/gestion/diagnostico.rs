/*! `sentinela doctor` (salud del taller) y `sentinela problemas` (salud de un proyecto).

[por que dos niveles] `doctor` responde «¿puede el taller trabajar?» (config, ssh, cola, disco);
`problemas` responde «¿qué le falta a este proyecto para cumplir el protocolo?» (roadmap, git,
excepciones). Mezclarlos obligaría a mirar el taller para revisar un roadmap.

[por que el doctor sale con 2] Un `doctor` que no puede comprobar (sin ssh) no es lo mismo que un
taller con un fallo: `1` es «hay algo mal», `2` es «no pude mirar». */

use std::path::{Path, PathBuf};

use anyhow::{bail, Result};

/// Una comprobación con su resultado y el detalle que se imprime.
#[derive(Debug, Clone)]
pub struct Comprobacion {
    pub nombre: String,
    pub ok: bool,
    pub detalle: String,
}

/// Secciones permitidas en `roadmap.md` (protocolo §9).
// `Siguiente bloque` es el nombre del protocolo; el alias con `ejecutable` sale en roadmaps antiguos.
const SECCIONES: &[&str] = &["Contexto", "Siguiente bloque", "Siguiente bloque ejecutable", "Pendientes", "Bloqueos", "Planes activos"];

/// `sentinela doctor [--json]`: `0` todo bien, `1` algo falla, `2` no se pudo comprobar.
pub fn doctor(json: bool) -> i32 {
    let ajustes = match crate::config::ajustes() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("sentinela: BLOQUEADO(2): {e}");
            return 2;
        }
    };
    let mut lista = vec![comprobar_config()];
    match informe_remoto(&ajustes.host) {
        Ok(remotas) => lista.extend(remotas),
        Err(e) => {
            eprintln!("sentinela doctor: no se pudo comprobar {host}: {e}", host = ajustes.host);
            return 2;
        }
    }
    imprimir(&lista, json);
    if lista.iter().all(|c| c.ok) { 0 } else { 1 }
}

fn comprobar_config() -> Comprobacion {
    let ruta = crate::config::ruta_config();
    // En Windows no hay `0600` que comprobar: los `mut` sobran y el compilador lo dice.
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut detalle = ruta.display().to_string();
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut ok = ruta.is_file();
    #[cfg(unix)]
    if ok {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(&ruta) {
            let modo = meta.permissions().mode() & 0o777;
            ok = modo == 0o600;
            detalle = format!("{detalle} (0600: {modo:o})");
        }
    }
    Comprobacion { nombre: "config".into(), ok, detalle }
}

/// Un solo ssh que devuelve las cuatro comprobaciones del taller como líneas `clave=valor`.
fn informe_remoto(host: &str) -> Result<Vec<Comprobacion>> {
    let orden = "echo cmheavy=$(test -x /usr/local/bin/cm-heavy && echo ok || echo falta); \
                 echo taller=$(test -d ~/taller && echo ok || echo falta); \
                 echo target=$(test -d /var/tmp/glory-target && echo ok || echo falta); \
                 echo disco=$(df -BG --output=avail / | tail -1 | tr -dc 0-9)";
    let salida = std::process::Command::new("ssh")
        .args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=8", host, orden])
        .output()?;
    if !salida.status.success() {
        bail!("ssh devolvió {}", salida.status.code().unwrap_or(-1));
    }
    Ok(interpretar(&String::from_utf8_lossy(&salida.stdout)))
}

/// Traduce el informe `clave=valor` a comprobaciones. Pura y probada: el ssh no.
fn interpretar(texto: &str) -> Vec<Comprobacion> {
    let mut salida = Vec::new();
    for linea in texto.lines() {
        let Some((clave, valor)) = linea.trim().split_once('=') else { continue };
        let ok = match clave {
            "disco" => valor.parse::<u64>().is_ok_and(|gb| gb >= 15),
            _ => valor == "ok",
        };
        let detalle = if clave == "disco" { format!("{valor} GB libres (mínimo 15)") } else { valor.to_owned() };
        salida.push(Comprobacion { nombre: clave.to_owned(), ok, detalle });
    }
    salida
}

fn imprimir(lista: &[Comprobacion], json: bool) {
    if json {
        let filas: Vec<serde_json::Value> = lista.iter()
            .map(|c| serde_json::json!({ "comprobacion": c.nombre, "ok": c.ok, "detalle": c.detalle }))
            .collect();
        println!("{}", serde_json::to_string_pretty(&filas).unwrap_or_else(|_| "[]".to_owned()));
        return;
    }
    for c in lista {
        println!("{} {:<10} {}", if c.ok { "OK  " } else { "FALLA" }, c.nombre, c.detalle);
    }
    let fallos = lista.iter().filter(|c| !c.ok).count();
    println!("doctor: {} comprobaciones, {} fallos", lista.len(), fallos);
}

/// `sentinela problemas [--proyecto <id>] [--json]`: `0` limpio, `1` problemas, `2` no se pudo mirar.
pub fn problemas(proyecto: Option<&str>, json: bool, area: Option<&str>) -> i32 {
    let raiz = match raiz_de(proyecto, area) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("sentinela: {e}");
            return 2;
        }
    };
    let asuntos = revisar(&raiz);
    if json {
        println!("{}", serde_json::to_string_pretty(&asuntos).unwrap_or_else(|_| "[]".to_owned()));
    } else if asuntos.is_empty() {
        println!("OK ({} sin problemas)", raiz.display());
    } else {
        for (categoria, detalle) in &asuntos { println!("[{categoria}] {detalle}"); }
        println!("problemas: {} ({} hallazgos)", raiz.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), asuntos.len());
    }
    if asuntos.is_empty() { 0 } else { 1 }
}

fn raiz_de(proyecto: Option<&str>, area: Option<&str>) -> Result<PathBuf> {
    let actual = std::env::current_dir()?;
    let Some(id) = proyecto else { return Ok(raiz_git(&actual).unwrap_or(actual)) };
    let area = match area {
        Some(a) => PathBuf::from(a),
        None => subir_a_area(&actual)?,
    };
    let registro = crate::ficha::Registro::leer()?;
    let ficha = registro.por_id(id).ok_or_else(|| anyhow::anyhow!("{id} no está en [[registro.proyectos]] de config.toml"))?;
    if ficha.ruta.is_empty() { bail!("la ficha de {id} no declara ruta"); }
    Ok(crate::ruta::dentro(&area, &ficha.ruta))
}

fn subir_a_area(desde: &Path) -> Result<PathBuf> {
    let mut dir = desde.to_path_buf();
    loop {
        if crate::contexto::es_area(&dir) { return Ok(dir); }
        if !dir.pop() { bail!("no se encontró el área; pasa --area <carpeta>"); }
    }
}

fn raiz_git(desde: &Path) -> Option<PathBuf> {
    let salida = std::process::Command::new("git").arg("-C").arg(desde)
        .args(["rev-parse", "--show-toplevel"]).output().ok()?;
    if !salida.status.success() { return None; }
    let ruta = PathBuf::from(String::from_utf8_lossy(&salida.stdout).trim());
    ruta.is_dir().then_some(ruta)
}

/// Revisa el proyecto y devuelve `(categoría, detalle)` por cada problema.
pub fn revisar(raiz: &Path) -> Vec<(String, String)> {
    let mut salida = Vec::new();
    salida.extend(revisar_roadmap(raiz));
    if let Ok(sucio) = git(raiz, &["status", "--porcelain"]) {
        let n = sucio.lines().filter(|l| !l.trim().is_empty()).count();
        if n > 0 { salida.push(("git".into(), format!("{n} archivos sin comitear"))); }
    }
    if let Ok(ramas) = git(raiz, &["branch", "--no-merged", "main"]) {
        let sueltas: Vec<&str> = ramas.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
        if !sueltas.is_empty() { salida.push(("git".into(), format!("ramas sin integrar: {}", sueltas.join(", ")))); }
    }
    for aviso in sentinela_core::excepciones::Excepciones::cargar(raiz).avisos {
        salida.push(("excepciones".into(), aviso));
    }
    if raiz.join("target").is_dir() {
        salida.push(("rust".into(), "`target/` dentro del árbol: usa un target fuera o ignóralo".into()));
    }
    salida
}

/// Roadmap: secciones del protocolo, líneas pendientes bien formadas y tope de 400 líneas.
fn revisar_roadmap(raiz: &Path) -> Vec<(String, String)> {
    let ruta = raiz.join("roadmap.md");
    let Ok(texto) = std::fs::read_to_string(&ruta) else {
        return vec![("roadmap".into(), "falta roadmap.md".into())];
    };
    let mut salida = Vec::new();
    let lineas = texto.lines().count();
    if lineas > 400 { salida.push(("roadmap".into(), format!("{lineas} líneas (tope 400)"))); }
    for linea in texto.lines() {
        if let Some(titulo) = linea.strip_prefix("## ") {
            if !SECCIONES.contains(&titulo.trim()) {
                salida.push(("roadmap".into(), format!("sección fuera del protocolo: «{}»", titulo.trim())));
            }
        } else if linea.starts_with("- [ ]") && !pendiente_valida(linea) {
            salida.push(("roadmap".into(), format!("pendiente sin formato: {}", linea.trim())));
        }
    }
    salida
}

/// `` - [ ] `ID` — **Título.** `` es la única forma que ve el tablero.
fn pendiente_valida(linea: &str) -> bool {
    let resto = linea.trim_start_matches("- [ ]").trim_start();
    let Some(resto) = resto.strip_prefix('`') else { return false };
    let Some((id, resto)) = resto.split_once('`') else { return false };
    !id.is_empty() && resto.trim_start().starts_with('—')
}

fn git(raiz: &Path, args: &[&str]) -> Result<String> {
    let salida = std::process::Command::new("git").arg("-C").arg(raiz).args(args).output()?;
    if !salida.status.success() { bail!("git {:?} falló", args); }
    Ok(String::from_utf8_lossy(&salida.stdout).into_owned())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn caja(nombre: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sentinela-diag-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn el_informe_remoto_se_lee_y_el_disco_bajo_15_falla() {
        let lista = interpretar("cmheavy=ok\ntaller=ok\ntarget=falta\ndisco=12\n");
        assert_eq!(lista.len(), 4);
        assert!(lista.iter().find(|c| c.nombre == "cmheavy").is_some_and(|c| c.ok));
        assert!(lista.iter().find(|c| c.nombre == "target").is_some_and(|c| !c.ok));
        assert!(lista.iter().find(|c| c.nombre == "disco").is_some_and(|c| !c.ok), "12 GB no llega al suelo");
        let sano = interpretar("disco=25\n");
        assert!(sano.iter().all(|c| c.ok));
    }

    #[test]
    fn el_roadmap_fuera_de_protocolo_se_reporta() {
        let dir = caja("roadmap");
        std::fs::write(dir.join("roadmap.md"),
            "# x\n\n## Contexto\n\n## Historial\n\n- [ ] sin formato\n- [ ] `S1` — **Bien.**\n").ok();
        let problemas = revisar_roadmap(&dir);
        assert!(problemas.iter().any(|(_, d)| d.contains("Historial")), "{problemas:?}");
        assert!(problemas.iter().any(|(_, d)| d.contains("sin formato")), "{problemas:?}");
        assert!(!problemas.iter().any(|(_, d)| d.contains("**Bien.**")), "{problemas:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn la_seccion_siguiente_bloque_del_protocolo_es_valida() {
        let dir = caja("roadmap-protocolo");
        std::fs::write(dir.join("roadmap.md"),
            "# x\n\n## Contexto\n\n## Siguiente bloque\n\n- [ ] `S1` — **Algo.**\n\n## Pendientes\n\n## Bloqueos\n\n## Planes activos\n").ok();
        let problemas = revisar_roadmap(&dir);
        assert!(problemas.is_empty(), "{problemas:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sin_roadmap_se_reporta_y_es_problema() {
        let dir = caja("sin-roadmap");
        assert!(revisar_roadmap(&dir).iter().any(|(_, d)| d.contains("falta roadmap")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
