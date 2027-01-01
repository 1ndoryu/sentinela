//! Tabla de vueltas de la bitácora (SG-210b/SG-215): filas cerradas, ejes y ventana.

use crate::salud::protocolo_area::ConfigBucle;

use super::VENTANA;

/// Fila cerrada de la tabla `## 5. Registro de vueltas`.
pub(super) struct FilaCerrada<'a> {
    pub(super) linea: &'a str,
    pub(super) eje: String,
    pub(super) es_vuelta: bool,
    pub(super) es_hito: bool,
}

/// Filas cerradas (`Cerrada`/`Cerrado`) de la tabla de vueltas. La columna del eje se busca en la
/// cabecera Markdown (`Eje` o `Foco`); la decisión es la de la cabecera o la penúltima celda.
/// Una fila con menos celdas que la cabecera (p. ej. un hito sin columna `Medida`) usa su última
/// celda como decisión, y la salida siempre queda en orden cronológico (AREA-16, 2027-01-01).
pub(super) fn filas_cerradas<'a>(texto: &'a str, cfg: &ConfigBucle) -> Vec<FilaCerrada<'a>> {
    let mut dentro = false;
    let mut col_eje = 4usize;
    let mut col_decision: Option<usize> = None;
    let mut salida = Vec::new();
    for linea in texto.lines() {
        if let Some(t) = linea.strip_prefix("## ") {
            dentro = t.contains(&cfg.seccion);
            continue;
        }
        if !dentro || !linea.trim_start().starts_with('|') { continue; }
        let celdas: Vec<&str> = linea.split('|').collect();
        if celdas.len() < 4 { continue; }
        if linea.to_lowercase().contains(&cfg.columna_vuelta) {
            if let Some(i) = celdas.iter().position(|c| es_cabecera(c, &cfg.columna_eje)) {
                col_eje = i;
                col_decision = celdas.iter().position(|c| es_cabecera(c, &cfg.columna_decision));
                continue;
            }
        }
        let primera = celdas.get(1).map(|c| c.trim()).unwrap_or("");
        let es_vuelta = primera.starts_with(&format!("`{}", cfg.prefijo_vuelta));
        let es_hito = primera.starts_with(&format!("`{}", cfg.prefijo_hito));
        if !es_vuelta && !es_hito { continue; }
        let decision = match col_decision {
            Some(i) if i + 1 < celdas.len() => celdas[i].trim(),
            _ => celdas.iter().rev().nth(1).map(|c| c.trim()).unwrap_or(""),
        };
        let decision_min = decision.to_ascii_lowercase();
        if !decision_min.contains("cerrada") && !decision_min.contains("cerrado") { continue; }
        let foco = celdas.get(col_eje).map(|c| c.trim()).unwrap_or("");
        let es_hito = es_hito || foco.to_lowercase().contains(&cfg.marca_hito);
        salida.push(FilaCerrada { linea, eje: eje_de(foco, cfg), es_vuelta, es_hito });
    }
    if es_descendente(&salida) { salida.reverse(); }
    salida
}

/// Número de la vuelta/hito de la primera celda (`V90`, `V0`..`V86`, `H186`), si lo hay.
fn numero_de(fila: &FilaCerrada) -> Option<u32> {
    let celda = fila.linea.split('|').nth(1)?;
    let digitos: String = celda.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).collect();
    digitos.parse().ok()
}

/// AREA-16 (2027-01-01): algunas bitácoras listan las vueltas de más nueva a más vieja; si la
/// primera fila numera más alto que la última se invierte, para que el módulo trabaje siempre en
/// orden cronológico (`ventana.last()` = última vuelta).
fn es_descendente(filas: &[FilaCerrada]) -> bool {
    let primero = filas.iter().find_map(numero_de);
    let ultimo = filas.iter().rev().find_map(numero_de);
    matches!((primero, ultimo), (Some(a), Some(b)) if a > b)
}

fn es_cabecera(celda: &str, marcas: &[String]) -> bool {
    let texto = celda.trim().to_lowercase();
    marcas.iter().any(|m| texto.contains(m.as_str()))
}

/// Eje normalizado: lo que va antes del primer `:` del Foco, en minúsculas.
fn eje_de(foco: &str, cfg: &ConfigBucle) -> String {
    let eje = foco.split(cfg.separador_eje.as_str()).next().unwrap_or(foco).trim().trim_matches('`').trim().to_lowercase();
    if eje.is_empty() { "desconocido".into() } else { eje }
}

/// Filas de la ventana actual: desde el último Hito/Preparación (exclusive) hasta el final, sin
/// pasar de 8.
pub(super) fn ventana_de_ejes<'a>(filas: &'a [FilaCerrada<'a>], cfg: &ConfigBucle) -> Vec<&'a FilaCerrada<'a>> {
    let mut desde = 0;
    for (i, fila) in filas.iter().enumerate() {
        if fila.es_hito || fila.eje.starts_with(cfg.marca_preparacion.as_str()) { desde = i + 1; }
    }
    let mut ventana: Vec<&FilaCerrada> = filas[desde..].iter()
        .filter(|f| !f.es_hito && !f.eje.starts_with(cfg.marca_preparacion.as_str()))
        .collect();
    if ventana.len() > VENTANA { ventana = ventana.split_off(ventana.len() - VENTANA); }
    ventana
}

/// Últimas `n` vueltas cerradas (filas `V`) de la tabla `## 5. Registro de vueltas`.
pub(super) fn ultimas_vueltas<'a>(texto: &'a str, n: usize, cfg: &ConfigBucle) -> Vec<&'a str> {
    let filas: Vec<FilaCerrada> = filas_cerradas(texto, cfg).into_iter().filter(|f| f.es_vuelta).collect();
    let desde = filas.len().saturating_sub(n);
    filas[desde..].iter().map(|f| f.linea).collect()
}

