//! Revisión de roadmap y planes activos (lo que `diagnostico.rs` delega para no crecer).

use std::path::{Path, PathBuf};

use crate::salud::protocolo_area::{CARPETA_COMPLETADOS, CARPETA_PLANES, ROADMAP, SECCIONES_ROADMAP, SECCION_PENDIENTES, SECCION_SIGUIENTE};

/// Tope del roadmap por caracteres (V87): el conteo por líneas dejaba pasar bitácoras enormes.
pub const ROADMAP_MAX_CARACTERES: usize = 14_000;

/// Roadmap: secciones del protocolo, líneas pendientes bien formadas y tope de 14.000 caracteres.
pub fn revisar_roadmap(raiz: &Path) -> Vec<(String, String)> {
    let ruta = raiz.join(ROADMAP);
    let Ok(texto) = std::fs::read_to_string(&ruta) else {
        return vec![("roadmap".into(), format!("falta {ROADMAP}"))];
    };
    let mut salida = Vec::new();
    let caracteres = texto.chars().count();
    if caracteres > ROADMAP_MAX_CARACTERES { salida.push(("roadmap".into(), format!("{caracteres} caracteres (tope {ROADMAP_MAX_CARACTERES}); compacta eliminando redundancias sin quitar lo importante"))); }
    let mut seccion = String::new();
    for linea in texto.lines() {
        if let Some(titulo) = linea.strip_prefix("## ") {
            seccion = titulo.trim().to_owned();
            if !SECCIONES_ROADMAP.contains(&seccion.as_str()) {
                salida.push(("roadmap".into(), format!("sección fuera del protocolo: «{seccion}»")));
            }
        } else if linea.starts_with("- [ ]") && !pendiente_valida(linea) {
            salida.push(("roadmap".into(), format!("pendiente sin formato: {}", linea.trim())));
        } else if matches!(seccion.as_str(), SECCION_PENDIENTES | SECCION_SIGUIENTE) && tarea_cerrada(linea) {
            salida.push(("roadmap".into(), format!("tarea cerrada `[x]` dejada en {ROADMAP}: muévela a {CARPETA_COMPLETADOS}/")));
        }
    }
    salida
}

/// SG-210a: `- [x]`/`- [X]` al inicio de la línea: una tarea cerrada que debe salir del roadmap.
fn tarea_cerrada(linea: &str) -> bool {
    let t = linea.trim_start();
    t.starts_with("- [x]") || t.starts_with("- [X]")
}

/// `` - [ ] `ID` — **Título.** `` es la única forma que ve el tablero.
fn pendiente_valida(linea: &str) -> bool {
    let resto = linea.trim_start_matches("- [ ]").trim_start();
    let Some(resto) = resto.strip_prefix('`') else { return false };
    let Some((id, resto)) = resto.split_once('`') else { return false };
    !id.is_empty() && resto.trim_start().starts_with('—')
}


/// Planes activos (SG-13): checklist, enlace en el roadmap, cierre archivado y antigüedad.
/// Sin esto, un plan sin checklist o abandonado no salía en ningún informe y el paso del
/// tiempo lo volvía invisible. Solo se reporta; el cierre decide si bloquea (solo lo tocado).
pub fn revisar_planes(raiz: &Path) -> Vec<(String, String)> {
    let dir = crate::ruta::dentro(raiz, CARPETA_PLANES);
    let Ok(entradas) = std::fs::read_dir(&dir) else { return Vec::new(); };
    let roadmap = std::fs::read_to_string(raiz.join(ROADMAP)).unwrap_or_default();
    let hoy = dias_hoy();
    let mut archivos: Vec<PathBuf> = entradas.flatten().map(|e| e.path())
        .filter(|p| p.extension().map(|x| x == "md").unwrap_or(false) && p.is_file()).collect();
    archivos.sort();
    let mut salida = Vec::new();
    for ruta in archivos {
        let nombre = ruta.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let rel = format!("{CARPETA_PLANES}/{nombre}");
        let texto = std::fs::read_to_string(&ruta).unwrap_or_default();
        let (mut marcados, mut abiertos) = (0usize, 0usize);
        for linea in texto.lines() {
            let t = linea.trim_start();
            if t.starts_with("- [ ]") { marcados += 1; abiertos += 1; }
            else if t.starts_with("- [x]") || t.starts_with("- [X]") { marcados += 1; }
        }
        if marcados == 0 {
            salida.push(("planes".into(), format!("plan sin checklist: {rel}")));
        } else if abiertos == 0 {
            salida.push(("planes".into(), format!("plan terminado sin archivar: {rel} (muévelo a {CARPETA_PLANES}/completados/)")));
        }
        if !roadmap.contains(&nombre) {
            salida.push(("planes".into(), format!("plan sin enlazar en el roadmap: {rel}")));
        }
        let mtime = std::fs::metadata(&ruta).ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| (d.as_secs() / 86_400) as i64);
        if let Some(dias) = dias_sin_actualizar(&nombre, &texto, mtime, hoy) {
            if dias > 7 {
                salida.push(("planes".into(), format!("plan sin actualizar hace {dias} días: {rel} (revisar, actualizar estado y fecha, completar y archivar, o eliminar)")));
            }
        }
    }
    salida
}

/// Días desde la última revisión de un plan: cabecera Actualizado, fecha del nombre o mtime.
/// Se toma el máximo: actualizar el archivo (estado nuevo) rejuvenece el plan aunque el
/// nombre lleve la fecha de creación.
pub fn dias_sin_actualizar(nombre: &str, texto: &str, mtime: Option<i64>, hoy: i64) -> Option<i64> {
    let mut candidatas: Vec<i64> = Vec::new();
    if let Some(d) = fecha_de_nombre(nombre) { candidatas.push(d); }
    if let Some(d) = fecha_de_cabecera(texto) { candidatas.push(d); }
    if let Some(d) = mtime { candidatas.push(d); }
    candidatas.iter().max().map(|ultima| hoy - ultima)
}

pub fn dias_hoy() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map(|d| (d.as_secs() / 86_400) as i64).unwrap_or(0)
}

/// Fecha AAAA-MM-DD de un nombre plan-tema-AAAA-MM-DD.md; valida ida y vuelta a civil.
pub fn fecha_de_nombre(nombre: &str) -> Option<i64> {
    let base = nombre.strip_suffix(".md")?;
    let mut partes = base.rsplit('-');
    let d: u32 = partes.next()?.parse().ok()?;
    let m: u32 = partes.next()?.parse().ok()?;
    let a: i64 = partes.next()?.parse().ok()?;
    parsear_fecha(a, m, d)
}

fn fecha_de_cabecera(texto: &str) -> Option<i64> {
    for linea in texto.lines() {
        if let Some(resto) = linea.trim_start().strip_prefix("Actualizado:") {
            let token = resto.split_whitespace().next()?;
            let mut p = token.split('-');
            return parsear_fecha(p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?.parse().ok()?);
        }
    }
    None
}

pub fn parsear_fecha(a: i64, m: u32, d: u32) -> Option<i64> {
    if !(1970..=2100).contains(&a) || !(1..=12).contains(&m) || !(1..=31).contains(&d) { return None; }
    let dias = dias_desde_civil(a, m, d);
    if civil(dias) == (a, m, d) { Some(dias) } else { None }
}

/// Días desde 1970-01-01 (algoritmo de Howard Hinnant).
pub fn dias_desde_civil(a: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { a - 1 } else { a };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if m > 2 { (m - 3) as i64 } else { (m + 9) as i64 };
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil(dias: i64) -> (i64, u32, u32) {
    let z = dias + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

