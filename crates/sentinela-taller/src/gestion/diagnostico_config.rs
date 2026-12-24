//! SG-77: validador de configuraciones (FALLA/AVISO) de fichas y árboles de proyecto.
//! Vive fuera de `diagnostico.rs` para que ese archivo no crezca sin límite (regla archivo-enorme).

use std::path::{Path, PathBuf};

use super::diagnostico::Comprobacion;

/// SG-77: FALLAS de configuración de todas las fichas (los avisos no tumban el doctor).
pub(crate) fn comprobar_fichas() -> Comprobacion {
    let Ok(registro) = crate::ficha::Registro::leer() else { return Comprobacion { nombre: "fichas".into(), ok: true, detalle: "sin registro legible".into() } };
    let area = crate::contexto::area_por_defecto().unwrap_or_default();
    let (mut fallos, mut avisos) = (0usize, 0usize);
    for f in registro.proyectos.iter().filter(|f| f.estado.as_deref().is_none_or(|e| e == "activo")) {
        let raiz = raiz_ficha(&area, f);
        for (cat, _) in hallazgos_config(Some(f), &raiz, &ignores_de(&f.id)) { if cat.ends_with("FALLA") { fallos += 1 } else { avisos += 1 } }
    }
    Comprobacion { nombre: "fichas".into(), ok: fallos == 0, detalle: format!("{} fichas: {fallos} fallos de config, {avisos} avisos (detalle: sentinela problemas)", registro.proyectos.len()) }
}

/// SG-77: `R:` montado sin RAM para usarlo es un aviso, no un fallo del taller.
pub(crate) fn comprobar_ram_local() -> Comprobacion {
    let aviso = |d: String| Comprobacion { nombre: "ram-r".into(), ok: true, detalle: d };
    let Ok(ajustes) = crate::config::ajustes() else { return aviso("sin config para mirar R:".into()) };
    let Ok(taller) = crate::taller::leer(&ajustes) else { return aviso("sin taller para mirar R:".into()) };
    if !crate::ram::sesion_activa(&taller.local_ram) { return aviso("R: no montado (sin sesión RAM local)".into()); }
    match crate::ram::ram_libre_gb() {
        Some(gb) if gb >= 4.0 => aviso(format!("R: montado, {gb} GB libres")),
        Some(gb) => aviso(format!("aviso: R: montado con solo {gb} GB libres (<4 GB no compila en RAM; desmonta o libera memoria)")),
        None => aviso("R: montado (RAM no medida)".into()),
    }
}

fn raiz_ficha(area: &Path, f: &crate::ficha::Ficha) -> PathBuf {
    let seguro = |seg: &str| !seg.is_empty() && !seg.contains(['/', '\\']) && seg != "..";
    let de_ruta = if f.ruta.is_empty() { None } else { area.join(&f.ruta).canonicalize().ok().filter(|c| c.starts_with(area.canonicalize().unwrap_or_else(|_| area.to_path_buf()))) };
    de_ruta.unwrap_or_else(|| if seguro(&f.id) { area.join(&f.id) } else { area.to_path_buf() })
}

pub(crate) fn ignores_de(id: &str) -> Vec<String> {
    let Ok(a) = crate::config::ajustes() else { return Vec::new() };
    crate::taller::leer(&a).map(|t| t.ignores(id)).unwrap_or_default()
}

pub(crate) fn ficha_de(raiz: &Path) -> Option<crate::ficha::Ficha> {
    let registro = crate::ficha::Registro::leer().ok()?;
    let area = crate::contexto::area_por_defecto().ok()?;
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

pub(crate) fn hallazgos_config(ficha: Option<&crate::ficha::Ficha>, raiz: &Path, ignores: &[String]) -> Vec<(String, String)> {
    let mut salida: Vec<(String, String)> = Vec::new();
    if let Some(f) = ficha {
        let es_dev = f.modo == Some(crate::ficha::Modo::Dev);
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
        if crate::cargo::sqlx_usa_postgres(&cargo) && !raiz.join(".sqlx").is_dir() { empuja(&mut salida, false, "usa sqlx postgres sin .sqlx/ (excluido del overflow); corre `cargo sqlx prepare`".into()); }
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
