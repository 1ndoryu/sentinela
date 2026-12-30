//! `sentinela problemas`: salud de un proyecto (roadmap, git, excepciones, config y Cargo.lock).

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{bail, Result};

use crate::area::{area_por_defecto, es_area};
use crate::ficha::{Ficha, Modo, Registro};
use crate::ruta;
use crate::salud::planes::{revisar_planes, revisar_roadmap};
use crate::salud::protocolo_area::{CARPETA_AGENTE, CARPETA_AGENTE_BARRA, CARPETA_DOCUMENTACION, CARPETA_PLANES, PREFIJO_BITACORA, ROADMAP};
use crate::salud::wip;
use crate::taller;

/// Tope de los `.md` (planes y documentación) por caracteres (V87); el roadmap tiene el suyo.
pub const MD_MAX_CARACTERES: usize = 18_000;


/// SG-127 (informativo): duplicados pesados en Cargo.lock y falta de [lints.clippy].
/// Categoria `cargo-lock`: se lista en `problemas` sin contar como hallazgo bloqueante.
fn revisar_cargo_lock(raiz: &Path) -> Vec<(String, String)> {
    let mut salida = Vec::new();
    if let Ok(lock) = std::fs::read_to_string(raiz.join("Cargo.lock")) {
        for detalle in duplicados_pesados(&lock) { salida.push(("cargo-lock".into(), detalle)); }
    }
    if let Ok(manifiesto) = std::fs::read_to_string(raiz.join("Cargo.toml")) {
        if !manifiesto.contains("unwrap_used") && !manifiesto.contains("expect_used") {
            salida.push(("cargo-lock".into(),
                "sin [lints.clippy] con unwrap_used/expect_used: los panic no se vetan al compilar".into()));
        }
    }
    salida
}

/// Nombres pesados con mas de una version en el lock (duplicar el grafo cuesta minutos).
pub fn duplicados_pesados(lock: &str) -> Vec<String> {
    const PESADOS: &[&str] = &["syn", "windows-sys", "reqwest", "toml", "getrandom"];
    let mut paquetes: Vec<(String, String)> = Vec::new();
    let mut nombre: Option<String> = None;
    for linea in lock.lines() {
        let texto = linea.trim();
        if texto == "[[package]]" { nombre = None; continue; }
        if let Some(v) = texto.strip_prefix("name = ") {
            nombre = Some(v.trim_matches('"').to_owned());
        } else if let Some(v) = texto.strip_prefix("version = ") {
            if let Some(n) = &nombre { paquetes.push((n.clone(), v.trim_matches('"').to_owned())); }
        }
    }
    let mut salida = Vec::new();
    for pesado in PESADOS {
        let mut versiones: Vec<&str> = paquetes.iter()
            .filter(|(n, _)| n == pesado).map(|(_, v)| v.as_str()).collect();
        versiones.sort();
        versiones.dedup();
        if versiones.len() > 1 {
            salida.push(format!("{pesado} x{} versiones en Cargo.lock ({}): unifica para reducir el grafo",
                versiones.len(), versiones.join(", ")));
        }
    }
    salida
}

/// Hallazgo de WIP/rama/worktree huérfano en el barrido `--todos`.
#[derive(Debug, Clone, serde::Serialize)]
pub struct HallazgoHuerfano {
    pub categoria: String,
    pub detalle: String,
}

/// Proyecto con al menos un hallazgo huérfano en `--todos`.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ProyectoHuerfano {
    pub proyecto: String,
    pub ruta: String,
    pub hallazgos: Vec<HallazgoHuerfano>,
}

/// SG-127/SG-180/SG-210c/SG-214: categorías que se listan en `problemas` como informativas (no
/// bloquean): Cargo.lock, docs/roadmap sucios, avisos de push y el recordatorio `bucle-monocultivo`.
pub fn es_informativo(categoria: &str) -> bool {
    matches!(categoria, "cargo-lock" | "git-docs" | "git-push-aviso" | "git-sin-remoto" | "bucle-monocultivo")
}

/// `sentinela problemas [--proyecto <id>] [--json] [--todos]`: `0` limpio, `1` problemas, `2` no se pudo mirar.
pub fn problemas(proyecto: Option<&str>, json: bool, area: Option<&str>, todos: bool) -> i32 {
    if todos {
        if proyecto.is_some() {
            eprintln!("sentinela: --todos no se combina con --proyecto");
            return 2;
        }
        return problemas_todos(area, json);
    }
    if let (None, Some(a)) = (proyecto, area) {
        return crate::salud::protocolo_area::problemas_area(Path::new(a), json);
    }
    let raiz = match raiz_de(proyecto, area) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("sentinela: {e}");
            return 2;
        }
    };
    let asuntos = revisar(&raiz);
    let bloqueantes: Vec<&(String, String)> = asuntos.iter().filter(|(c, _)| !es_informativo(c)).collect();
    let informativos: Vec<&(String, String)> = asuntos.iter().filter(|(c, _)| es_informativo(c)).collect();
    if json {
        println!("{}", serde_json::to_string_pretty(&asuntos).unwrap_or_else(|_| "[]".to_owned()));
    } else if bloqueantes.is_empty() && informativos.is_empty() {
        println!("OK ({} sin problemas)", raiz.display());
    } else {
        for (categoria, detalle) in &bloqueantes { println!("[{categoria}] {detalle}"); }
        for (categoria, detalle) in &informativos { println!("[{categoria}] {detalle}"); }
        let nombre = raiz.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if bloqueantes.is_empty() {
            println!("OK ({nombre} sin problemas bloqueantes; {} informativos)", informativos.len());
        } else {
            println!("problemas: {nombre} ({} hallazgos)", bloqueantes.len());
        }
    }
    if bloqueantes.is_empty() { 0 } else { 1 }
}

/// `sentinela problemas --todos [--area <carpeta>] [--json]`: barrido local de huérfanos.
pub fn problemas_todos(area: Option<&str>, json: bool) -> i32 {
    let area = match area {
        Some(a) => PathBuf::from(a),
        None => area_por_defecto().unwrap_or_else(|_| {
            let actual = std::env::current_dir().unwrap_or_default();
            raiz_git(&actual).unwrap_or(actual)
        }),
    };
    if !area.is_dir() {
        eprintln!("sentinela: área no encontrada: {}", area.display());
        return 2;
    }
    let raices = raices_de_proyectos(&area);
    let proyectos = resumen_todos(&raices, SystemTime::now());
    if json {
        let valor = serde_json::json!({
            "area": area.display().to_string(),
            "revisados": raices.len(),
            "con_huerfanos": proyectos.len(),
            "proyectos": proyectos,
        });
        println!("{}", serde_json::to_string_pretty(&valor).unwrap_or_else(|_| "{}".to_owned()));
    } else if proyectos.is_empty() {
        println!("OK ({} proyectos sin WIP >= 2 h ni ramas/worktrees >= 12 h)", raices.len());
    } else {
        for p in &proyectos {
            for h in &p.hallazgos {
                println!("[{}] {}: {}", h.categoria, p.proyecto, h.detalle);
            }
        }
        println!("huerfanos: {} de {} proyectos (adopta/termina o archiva con git bundle)", proyectos.len(), raices.len());
    }
    if proyectos.is_empty() { 0 } else { 1 }
}

/// Raíces de proyectos del área: el propio árbol si es repo y sus subcarpetas con `.git`.
pub fn raices_de_area(area: &Path) -> Vec<(String, PathBuf)> {
    let mut raices: Vec<(String, PathBuf)> = Vec::new();
    let mut vistos: Vec<PathBuf> = Vec::new();
    let mut agregar = |id: String, ruta: PathBuf| {
        let canon = ruta.canonicalize().unwrap_or_else(|_| ruta.clone());
        if vistos.iter().any(|v| v == &canon) { return; }
        vistos.push(canon);
        raices.push((id, ruta));
    };
    if es_repo_git(area) {
        let id = area.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "area".to_owned());
        agregar(id, area.to_path_buf());
    }
    if let Ok(entradas) = std::fs::read_dir(area) {
        for entrada in entradas.flatten() {
            let ruta = entrada.path();
            if !ruta.is_dir() { continue; }
            let nombre = entrada.file_name().to_string_lossy().into_owned();
            if matches!(nombre.as_str(), ".git" | "target" | "node_modules") || nombre.starts_with('.') { continue; }
            if es_repo_git(&ruta) { agregar(nombre, ruta); }
        }
    }
    raices
}

fn es_repo_git(dir: &Path) -> bool { dir.join(".git").exists() }

/// Proyectos a revisar en `--todos`: registro activo (si hay config) + área local, sin duplicados.
pub fn raices_de_proyectos(area: &Path) -> Vec<(String, PathBuf)> {
    let mut raices = raices_de_area(area);
    if let Ok(registro) = Registro::leer() {
        for f in registro.proyectos {
            if matches!(f.estado.as_deref(), Some("ignorado" | "legacy")) || f.sin_escanear { continue; }
            let ruta = if f.ruta.is_empty() { ruta::dentro(area, &f.id) } else { ruta::dentro(area, &f.ruta) };
            if !ruta.is_dir() { continue; }
            let canon = ruta.canonicalize().unwrap_or_else(|_| ruta.clone());
            if raices.iter().any(|(_, r)| r.canonicalize().unwrap_or_else(|_| r.clone()) == canon) { continue; }
            raices.push((f.id, ruta));
        }
    }
    raices.sort_by(|a, b| a.0.cmp(&b.0));
    raices
}

/// Resumen de huérfanos por proyecto para `--todos` (puro: recibe raíces y reloj).
pub fn resumen_todos(raices: &[(String, PathBuf)], ahora: SystemTime) -> Vec<ProyectoHuerfano> {
    // V145: cada proyecto corre sus `git` en su hilo; en serie el barrido pasa de 4 s en OneDrive.
    let por_proyecto = |(id, raiz): &(String, PathBuf)| {
        let hallazgos = revisar_git_huerfanos(raiz, ahora, true);
        (!hallazgos.is_empty()).then(|| ProyectoHuerfano {
            proyecto: id.clone(), ruta: raiz.display().to_string(),
            hallazgos: hallazgos.into_iter().map(|(categoria, detalle)| HallazgoHuerfano { categoria, detalle }).collect(),
        })
    };
    std::thread::scope(|s| {
        let hechos: Vec<_> = raices.iter().map(|r| s.spawn(|| por_proyecto(r))).collect();
        hechos.into_iter().filter_map(|h| h.join().ok().flatten()).collect()
    })
}

/// Hallazgo de WIP de código parado (`>= 2 h` desde el último toque).
fn hallazgo_wip_huerfano(edad: Option<u64>) -> Option<(String, String)> {
    let seg = edad.filter(|s| *s >= wip::UMBRAL_WIP_SEGUNDOS)?;
    Some(("git".into(), format!("WIP de código >= 2 h (último toque hace {}): listo para adoptar/terminar o rescate/", wip::formato_edad(seg))))
}

/// Hallazgos de WIP/ramas/worktrees; `solo_huerfanos` omite el WIP activo y las ramas activas.
fn revisar_git_huerfanos(raiz: &Path, ahora: SystemTime, solo_huerfanos: bool) -> Vec<(String, String)> {
    let mut salida = Vec::new();
    if let Ok(sucio) = git(raiz, &["status", "--porcelain"]) {
        let (docs, codigo) = wip::separar(&sucio);
        if !solo_huerfanos && !docs.is_empty() {
            salida.push(("git-docs".into(),
                format!("{} archivos de docs/roadmap sin comitear (no bloquea el cierre)", docs.len())));
        }
        if !codigo.is_empty() {
            let edad = wip::edad_ultimo_toque_segundos(raiz, &codigo);
            if solo_huerfanos {
                if let Some(h) = hallazgo_wip_huerfano(edad) { salida.push(h); }
            } else {
                let sufijo = hallazgo_wip_huerfano(edad).map(|(_, d)| format!("; {d}")).unwrap_or_default();
                salida.push(("git".into(), format!("{} archivos de código sin comitear (WIP real){sufijo}", codigo.len())));
            }
        }
    }
    if let Some(base) = wip::rama_base(raiz) {
        let ramas = wip::ramas_sin_integrar(raiz, &base, ahora);
        let activas: Vec<&wip::RamaSinIntegrar> = ramas.iter().filter(|r| !r.huerfana()).collect();
        let huerfanas: Vec<&wip::RamaSinIntegrar> = ramas.iter().filter(|r| r.huerfana()).collect();
        if !solo_huerfanos && !activas.is_empty() {
            let detalle = activas.iter().map(|r| format!("{} ({})", r.nombre, wip::formato_edad(r.edad_segundos))).collect::<Vec<_>>().join(", ");
            salida.push(("git".into(), format!("ramas sin integrar en {base} (activas < 12 h): {detalle}")));
        }
        if !huerfanas.is_empty() {
            let detalle = huerfanas.iter().map(|r| format!("{} ({})", r.nombre, wip::formato_edad(r.edad_segundos))).collect::<Vec<_>>().join(", ");
            salida.push(("git".into(), format!("ramas huérfanas sin integrar en {base} (>= 12 h: integrar o archivar con git bundle y borrar): {detalle}")));
        }
    }
    let worktrees = wip::worktrees_huerfanos(raiz, ahora);
    if !worktrees.is_empty() {
        let detalle = worktrees.iter().map(|w| {
            let rama = w.rama.as_deref().map(|r| format!(" [{r}]")).unwrap_or_default();
            format!("{}{} ({})", w.ruta, rama, wip::formato_edad(w.edad_segundos))
        }).collect::<Vec<_>>().join(", ");
        salida.push(("git".into(), format!("worktrees huérfanos (>= 12 h: integrar o archivar con git bundle y borrar): {detalle}")));
    }
    salida
}

/// Hallazgos huérfanos de un proyecto (WIP >= 2 h, rama/worktree >= 12 h).
pub fn revisar_huerfanos(raiz: &Path) -> Vec<(String, String)> {
    revisar_git_huerfanos(raiz, SystemTime::now(), true)
}

fn raiz_de(proyecto: Option<&str>, area: Option<&str>) -> Result<PathBuf> {
    let actual = std::env::current_dir()?;
    let Some(id) = proyecto else { return Ok(raiz_git(&actual).unwrap_or(actual)) };
    if let Ok(registro) = Registro::leer() {
        if let Some(ficha) = registro.por_id(id) {
            if ficha.ruta.is_empty() { bail!("la ficha de {id} no declara ruta"); }
            let area = match area {
                Some(a) => PathBuf::from(a),
                None => subir_a_area(&actual)?,
            };
            return Ok(ruta::dentro(&area, &ficha.ruta));
        }
    }
    let area_path = area.map(PathBuf::from);
    if let Some(ruta) = raiz_local(&actual, id, area_path.as_deref()) { return Ok(ruta); }
    bail!("{id} no está en [[registro.proyectos]] de config.toml y no se encontró la carpeta local")
}

/// P2: sin config de taller, `problemas --proyecto <id>` busca la carpeta local por nombre.
pub fn raiz_local(actual: &Path, id: &str, area: Option<&Path>) -> Option<PathBuf> {
    if let Some(a) = area { let c = ruta::dentro(a, id); if c.is_dir() { return Some(c); } }
    if actual.file_name().is_some_and(|n| n.to_string_lossy() == id) { return Some(raiz_git(actual).unwrap_or_else(|| actual.to_path_buf())); }
    if let Ok(a) = subir_a_area(actual) { let c = ruta::dentro(&a, id); if c.is_dir() { return Some(c); } }
    None
}

fn subir_a_area(desde: &Path) -> Result<PathBuf> {
    let mut dir = desde.to_path_buf();
    loop {
        if es_area(&dir) { return Ok(dir); }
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
    salida.extend(revisar_planes(raiz));
    salida.extend(crate::salud::bucle::revisar_bucle_pendientes(raiz));
    salida.extend(crate::salud::bucle::revisar_bucle_hito(raiz));
    salida.extend(crate::salud::bucle::revisar_bucle_monocultivo(raiz));
    salida.extend(revisar_docs(raiz));
    salida.extend(revisar_docs_protocolo(raiz));
    salida.extend(revisar_carpeta_agente(raiz));
    salida.extend(revisar_git_huerfanos(raiz, SystemTime::now(), false));
    salida.extend(crate::salud::sync::revisar_sync_remoto(raiz));
    for aviso in sentinela_core::excepciones::Excepciones::cargar(raiz).avisos {
        salida.push(("excepciones".into(), aviso));
    }
    if raiz.join("target").is_dir() {
        salida.push(("rust".into(), "`target/` dentro del árbol: usa un target fuera o ignóralo".into()));
    }
    { let f = ficha_de(raiz); let id = f.as_ref().map(|x| x.id.clone()).unwrap_or_default(); salida.extend(hallazgos_config(f.as_ref(), raiz, &ignores_de(&id))); }
    salida.extend(revisar_cargo_lock(raiz));
    salida
}

pub fn revisar_docs(raiz: &Path) -> Vec<(String, String)> {
    let excepciones = sentinela_core::excepciones::Excepciones::cargar(raiz);
    let mut archivos = Vec::new();
    recoger_md(raiz, 0, &mut archivos);
    archivos.sort();
    let mut salida = Vec::new();
    for ruta in archivos {
        let rel = ruta.strip_prefix(raiz).unwrap_or(&ruta).to_string_lossy().replace('\\', "/");
        if rel == ROADMAP { continue; }
        if let Some(h) = md_largo(raiz, &ruta, &excepciones) { salida.push(h); }
    }
    salida
}

/// `md-largo` de un archivo: `None` si cabe, está exento o no se puede leer.
fn md_largo(raiz: &Path, ruta: &Path, excepciones: &sentinela_core::excepciones::Excepciones) -> Option<(String, String)> {
    let rel = ruta.strip_prefix(raiz).unwrap_or(ruta).to_string_lossy().replace('\\', "/");
    let texto = std::fs::read_to_string(ruta).ok()?;
    let caracteres = texto.chars().count();
    if caracteres <= MD_MAX_CARACTERES { return None; }
    let hallazgo = sentinela_core::hallazgo::Hallazgo::nuevo("md-largo", &rel, 1, "");
    if excepciones.cubre(&hallazgo) { return None; }
    Some(("md-largo".into(), format!("{rel}: {caracteres} caracteres (tope {MD_MAX_CARACTERES}); compacta eliminando redundancias sin quitar lo importante o registra una supresión motivada")))
}

/// SG-210a: documentos vivos del protocolo que `recoger_md` no ve (`Agente/` ignorado): la
/// bitácora y los planes activos se miden siempre en disco, sin escanear auditorías viejas.
pub fn revisar_docs_protocolo(raiz: &Path) -> Vec<(String, String)> {
    let excepciones = sentinela_core::excepciones::Excepciones::cargar(raiz);
    let mut archivos = Vec::new();
    for (dir, prefijo) in [(crate::ruta::dentro(raiz, CARPETA_DOCUMENTACION), PREFIJO_BITACORA), (crate::ruta::dentro(raiz, CARPETA_PLANES), "")] {
        let Ok(entradas) = std::fs::read_dir(dir) else { continue };
        for e in entradas.flatten() {
            let p = e.path();
            let nombre = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if p.is_file() && nombre.ends_with(".md") && nombre.starts_with(prefijo) { archivos.push(p); }
        }
    }
    archivos.sort();
    archivos.iter().filter_map(|r| md_largo(raiz, r, &excepciones)).collect()
}

/// SG-193/SG-210a: `Agente/` y `roadmap.md` rastreados en git son documentación local del
/// protocolo que no se publica. Solo dispara con archivos rastreados: ignorado no está en `ls-files`.
pub fn revisar_carpeta_agente(raiz: &Path) -> Vec<(String, String)> {
    let Ok(salida) = git(raiz, &["ls-files", CARPETA_AGENTE, ROADMAP]) else { return Vec::new() };
    let excepciones = sentinela_core::excepciones::Excepciones::cargar(raiz);
    let (mut agente, mut roadmap) = (0usize, false);
    for linea in salida.lines() {
        let l = linea.trim();
        if l == ROADMAP { roadmap = true; } else if l.strip_prefix(CARPETA_AGENTE).is_some_and(|r| r.is_empty() || r.starts_with('/')) { agente += 1; }
    }
    let mut salida = Vec::new();
    if agente > 0 && !excepciones.cubre(&sentinela_core::hallazgo::Hallazgo::nuevo("carpeta-agente", CARPETA_AGENTE_BARRA, 1, "")) {
        salida.push(("carpeta-agente".into(), format!("{CARPETA_AGENTE_BARRA}: {agente} archivos rastreados; saca `{CARPETA_AGENTE_BARRA}` del repo (`git rm -r --cached {CARPETA_AGENTE}`) y déjalo local e ignorado, o registra una excepción motivada si el repo es privado")));
    }
    if roadmap && !excepciones.cubre(&sentinela_core::hallazgo::Hallazgo::nuevo("carpeta-agente", ROADMAP, 1, "")) {
        salida.push(("carpeta-agente".into(), format!("{ROADMAP}: rastreado en el repo; sácalo (`git rm --cached {ROADMAP}`), déjalo local e ignorado, o registra una excepción motivada si el repo es privado")));
    }
    salida
}

fn recoger_md(dir: &Path, nivel: u32, salida: &mut Vec<PathBuf>) {
    if nivel > 10 { return; }
    let Ok(entradas) = std::fs::read_dir(dir) else { return; };
    for entrada in entradas.flatten() {
        let ruta = entrada.path();
        if ruta.is_dir() {
            let nombre = ruta.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if matches!(nombre.as_str(), ".git" | "node_modules" | "target" | "dist" | "glory-target" | "completados" | CARPETA_AGENTE) || nombre.starts_with("backup") {
                continue;
            }
            recoger_md(&ruta, nivel + 1, salida);
        } else if ruta.extension().map(|x| x == "md").unwrap_or(false) {
            salida.push(ruta);
        }
    }
}

fn git(raiz: &Path, args: &[&str]) -> Result<String> {
    let salida = std::process::Command::new("git").arg("-C").arg(raiz).args(args).output()?;
    if !salida.status.success() { bail!("git {:?} falló", args); }
    Ok(String::from_utf8_lossy(&salida.stdout).into_owned())
}

pub fn raiz_ficha(area: &Path, f: &Ficha) -> PathBuf {
    let seguro = |seg: &str| !seg.is_empty() && !seg.contains(['/', '\\']) && seg != "..";
    let de_ruta = if f.ruta.is_empty() { None } else { area.join(&f.ruta).canonicalize().ok().filter(|c| c.starts_with(area.canonicalize().unwrap_or_else(|_| area.to_path_buf()))) };
    de_ruta.unwrap_or_else(|| if seguro(&f.id) { area.join(&f.id) } else { area.to_path_buf() })
}

pub fn ignores_de(id: &str) -> Vec<String> {
    let Ok(a) = crate::config::ajustes() else { return Vec::new() };
    taller::leer(&a).map(|t| t.ignores(id)).unwrap_or_default()
}

pub fn ficha_de(raiz: &Path) -> Option<Ficha> {
    let registro = Registro::leer().ok()?;
    let area = area_por_defecto().ok()?;
    let buscada = raiz.canonicalize().unwrap_or_else(|_| raiz.to_path_buf());
    registro.proyectos.into_iter().find(|f| {
        let mia = raiz_ficha(&area, f);
        mia.canonicalize().unwrap_or(mia) == buscada || f.id == raiz.file_name().map(|n| n.to_string_lossy()).unwrap_or_default()
    })
}

/// SG-77: malas configuraciones de una ficha (y de su árbol), separando FALLA de AVISO.
/// FALLA = rompe el protocolo o el taller (permanente en dev, [build] inútil, puertos fuera de 31xx);
/// AVISO = optimización (sin [profile.dev], carpeta grande sin excluir, sqlx sin .sqlx/).
fn empuja(salida: &mut Vec<(String, String)>, es_falla: bool, d: String) {
    salida.push((if es_falla { "config-FALLA".into() } else { "config-AVISO".into() }, d));
}

pub fn hallazgos_config(ficha: Option<&Ficha>, raiz: &Path, ignores: &[String]) -> Vec<(String, String)> {
    let mut salida: Vec<(String, String)> = Vec::new();
    if let Some(f) = ficha {
        let es_dev = f.modo == Some(Modo::Dev);
        if (f.permanente || f.supervisar) && es_dev { empuja(&mut salida, true, "permanente/supervisar en modo dev: la supervisión permanente es para modo build".into()); }
        if es_dev && f.build.is_some() { empuja(&mut salida, true, "modo dev con bloque [build]: el bloque se ignora en dev (quítale el modo o el bloque)".into()); }
        let mut puertos: Vec<u16> = f.puertos.clone();
        if let Some(b) = &f.build { puertos.extend(b.puertos.iter().copied()); }
        let fuera: Vec<u16> = puertos.into_iter().filter(|p| *p != 0 && !(3100..=3199).contains(p)).collect();
        // SG-93 (decisión 2026-12-23): los puertos heredados fuera de 31xx son AVISO, no FALLA: son los puertos reales de servicios en marcha y se migran al usar cada proyecto, no en barrido. Los FALLA quedan para las contradicciones (permanente en dev, [build] en dev).
        if !fuera.is_empty() { empuja(&mut salida, false, format!("puertos fuera del rango del taller (31xx): {} (heredado: migrar a 31xx al usar el proyecto, SG-93)", fuera.iter().map(u16::to_string).collect::<Vec<_>>().join(", "))); }
    }
    if let Ok(cargo) = std::fs::read_to_string(raiz.join("Cargo.toml")) {
        // SG-97: el AVISO de .sqlx/ solo aplica a sqlx con postgres; un sqlx solo sqlite (cap-rust) compila en el pool sin el.
        if sqlx_usa_postgres(&cargo) && !raiz.join(".sqlx").is_dir() { empuja(&mut salida, false, "usa sqlx postgres sin .sqlx/ (excluido del overflow); corre `cargo sqlx prepare`".into()); }
        if !cargo.contains("[profile.dev]") { empuja(&mut salida, false, "sin [profile.dev]: añade debug=\"line-tables-only\" y opt-level=1 para el paquete (flota caliente)".into()); }
    }
    for (nombre, mb) in carpetas_grandes(raiz, ignores) { empuja(&mut salida, false, format!("{nombre} ocupa {mb} MB sin excluir (sync.ignorar o .gitignore; engorda el overflow)")); }
    salida
}

/// Carpetas de primer nivel > 20 MB que no están excluidas de la sincronización (SG-77).
fn carpetas_grandes(raiz: &Path, ignores: &[String]) -> Vec<(String, u64)> {
    const UMBRAL: u64 = 20 * 1024 * 1024;
    let limpia = |s: &str| s.trim().trim_matches('/').to_owned();
    let mut salida = Vec::new();
    let Ok(entradas) = std::fs::read_dir(raiz) else { return salida };
    for entrada in entradas.flatten() {
        let nombre = entrada.file_name().to_string_lossy().into_owned();
        if matches!(nombre.as_str(), ".git" | "target" | "node_modules") { continue; }
        if ignores.iter().any(|i| limpia(i) == nombre) { continue; }
        let ruta = entrada.path();
        if !ruta.is_dir() { continue; }
        let bytes = tamano_dir(&ruta, 0);
        if bytes > UMBRAL { salida.push((nombre, bytes / (1024 * 1024))); }
    }
    salida
}

fn tamano_dir(ruta: &Path, prof: u32) -> u64 {
    if prof > 6 { return 0; }
    let Ok(entradas) = std::fs::read_dir(ruta) else { return 0 };
    let mut total = 0u64;
    for entrada in entradas.flatten() {
        let nombre = entrada.file_name().to_string_lossy().into_owned();
        if matches!(nombre.as_str(), ".git" | "target" | "node_modules") { continue; }
        let ruta = entrada.path();
        total += if ruta.is_dir() { tamano_dir(&ruta, prof + 1) } else { std::fs::metadata(&ruta).map(|m| m.len()).unwrap_or(0) };
    }
    total
}

/// SG-88: ¿declara el `sqlx` de este `Cargo.toml` la feature `postgres`? Se sigue la
/// declaración línea a línea (tabla inline o `[dependencies.sqlx]`): desde la línea que
/// nombra `sqlx` hasta su cierre (`}` o `]`), buscando `"postgres"`.
pub fn sqlx_usa_postgres(cargo_toml: &str) -> bool {
    // SG-97: la cabecera de tabla ([dependencies.sqlx]) abre la seccion sin cerrarla en la
    // misma linea; la forma inline (sqlx = { ... }) se cierra con la llave.
    let mut en_sqlx = false;
    for linea in cargo_toml.lines() {
        let t = linea.trim();
        if t.starts_with('[') { en_sqlx = t.contains("sqlx"); continue; }
        if t.contains("sqlx") { en_sqlx = true; }
        if en_sqlx && t.contains("\"postgres\"") { return true; }
        if en_sqlx && t.contains('}') { en_sqlx = false; }
    }
    false
}

