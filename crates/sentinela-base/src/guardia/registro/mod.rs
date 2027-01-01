/*! V189: `sentinela guardia logs`, visor de `guardia-bloqueos.log` y `guardia-bypass.log`.

Los dos registros de auditoría ya los escriben `registrar_bloqueo` (SG-37: epoch, motivo y
sugerencia, sin el comando por privacidad) y `registrar_bypass` (epoch y comando del escape
humano). Este módulo los agrupa para que la persona vea qué reglas disparan más y cuántos
escapes hay sin abrir los archivos a mano. */

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Una entrada agrupada: texto, veces que aparece, última vez (epoch) y sugerencia vigente.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entrada {
    pub texto: String,
    pub sugerencia: String,
    pub veces: usize,
    pub ultima: u64,
}

/// Resumen de un registro de la guardia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resumen {
    pub ruta: PathBuf,
    pub total: usize,
    pub ultimas_24h: usize,
    pub entradas: Vec<Entrada>,
}

/// Los dos registros de la guardia.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Logs {
    pub bloqueos: Resumen,
    pub bypasses: Resumen,
}

/// Ventana de «últimas 24 h» del resumen.
pub const DIA: u64 = 24 * 60 * 60;

/// `guardia logs [--n N]`: agrupa por motivo los bloqueos y por comando los bypasses. `n` limita
/// las entradas devueltas por registro (0 = todas).
pub fn leer(n: usize) -> Logs {
    leer_en(&super::marca(), ahora(), n)
}

/// Como [`leer`] con la marca de la guardia y el reloj inyectados (pruebas sin tocar `~`).
pub fn leer_en(marca: &Path, ahora: u64, n: usize) -> Logs {
    Logs {
        bloqueos: resumir(&marca.with_file_name("guardia-bloqueos.log"), true, ahora, n),
        bypasses: resumir(&marca.with_file_name("guardia-bypass.log"), false, ahora, n),
    }
}

fn ahora() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Agrupa un registro por su segunda columna (`motivo` o `comando`); la tercera es la sugerencia
/// del evento más reciente. Las líneas sin epoch o sin texto se ignoran.
fn resumir(ruta: &Path, con_sugerencia: bool, ahora: u64, n: usize) -> Resumen {
    let texto = std::fs::read_to_string(ruta).unwrap_or_default();
    let mut total = 0usize;
    let mut ultimas_24h = 0usize;
    let mut mapa: BTreeMap<String, Entrada> = BTreeMap::new();
    for linea in texto.lines() {
        let mut partes = linea.split('\t');
        let Some(ep) = partes.next().and_then(|p| p.trim().parse::<u64>().ok()) else { continue; };
        let Some(clave) = partes.next().map(str::trim).filter(|c| !c.is_empty()) else { continue; };
        total += 1;
        if ahora.saturating_sub(ep) <= DIA { ultimas_24h += 1; }
        let sugerencia = if con_sugerencia { partes.next().map(|s| s.trim().to_owned()).unwrap_or_default() } else { String::new() };
        let e = mapa.entry(clave.to_owned()).or_insert_with(|| Entrada { texto: clave.to_owned(), sugerencia: String::new(), veces: 0, ultima: 0 });
        e.veces += 1;
        if ep >= e.ultima { e.ultima = ep; e.sugerencia = sugerencia; }
    }
    let mut entradas: Vec<Entrada> = mapa.into_values().collect();
    entradas.sort_by(|a, b| b.veces.cmp(&a.veces).then_with(|| a.texto.cmp(&b.texto)));
    if n > 0 && entradas.len() > n { entradas.truncate(n); }
    Resumen { ruta: ruta.to_path_buf(), total, ultimas_24h, entradas }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn agrupa_bloqueos_por_motivo_y_bypasses_por_comando() -> Result<(), String> {
        let dir = std::env::temp_dir().join(format!("sentinela-guardia-logs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let marca = dir.join("guardia.estado");
        let bloqueos = "100\tssh directo está bloqueado\tsentinela run -- ssh dev66 true\n200\tssh directo está bloqueado\tsentinela run -- ssh dev66 ls\n300\tGet-Content sin cota\tusa `sentinela leer <archivo> --tail N`\nmalformada\n";
        std::fs::write(dir.join("guardia-bloqueos.log"), bloqueos).map_err(|e| e.to_string())?;
        std::fs::write(dir.join("guardia-bypass.log"), "100\tgit status\n400\tgit status\n500\tls -la\n").map_err(|e| e.to_string())?;
        let l = leer_en(&marca, 500, 0);
        assert_eq!(l.bloqueos.total, 3, "la línea sin epoch no cuenta");
        assert_eq!(l.bloqueos.ultimas_24h, 3);
        assert_eq!(l.bloqueos.entradas[0].texto, "ssh directo está bloqueado");
        assert_eq!(l.bloqueos.entradas[0].veces, 2);
        assert_eq!(l.bloqueos.entradas[0].sugerencia, "sentinela run -- ssh dev66 ls", "la sugerencia es la del último evento");
        assert_eq!(l.bypasses.total, 3);
        assert_eq!(l.bypasses.entradas[0].texto, "git status");
        assert_eq!(l.bypasses.entradas[0].veces, 2);
        assert_eq!(leer_en(&marca, 500, 1).bloqueos.entradas.len(), 1, "n limita las entradas");
        assert_eq!(leer_en(&marca, 100 + DIA + 1, 0).bloqueos.ultimas_24h, 2, "fuera de 24 h no cuenta");
        assert_eq!(leer_en(&dir.join("sin").join("guardia.estado"), 500, 0).bloqueos.total, 0, "sin log no falla");
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
