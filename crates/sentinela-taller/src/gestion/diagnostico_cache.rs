//! V8: caché corta de las comprobaciones remotas de `doctor`.

use std::path::PathBuf;

use super::diagnostico::Comprobacion;

const CACHE_DOCTOR_S: i64 = 60;

#[derive(serde::Serialize, serde::Deserialize)]
struct CacheDoctor {
    ts: i64,
    comprobaciones: Vec<Comprobacion>,
}

fn ahora_s() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn ruta_cache_doctor() -> PathBuf {
    crate::estado::dir_estado().join("doctor-remoto.json")
}

fn cache_vigente(ts: i64, ahora: i64) -> bool {
    (0..=CACHE_DOCTOR_S).contains(&(ahora - ts))
}

pub(super) fn leer_cache_doctor() -> Option<Vec<Comprobacion>> {
    let texto = std::fs::read_to_string(ruta_cache_doctor()).ok()?;
    let cache: CacheDoctor = serde_json::from_str(&texto).ok()?;
    if !cache_vigente(cache.ts, ahora_s()) { return None; }
    Some(cache.comprobaciones)
}

pub(super) fn guardar_cache_doctor(comprobaciones: &[Comprobacion]) {
    let ruta = ruta_cache_doctor();
    if let Some(padre) = ruta.parent() {
        if let Err(e) = std::fs::create_dir_all(padre) {
            eprintln!("sentinela doctor: no se pudo crear {}: {e}", padre.display());
            return;
        }
    }
    let cache = CacheDoctor { ts: ahora_s(), comprobaciones: comprobaciones.to_vec() };
    match serde_json::to_string(&cache) {
        Ok(texto) => {
            if let Err(e) = std::fs::write(&ruta, texto) {
                eprintln!("sentinela doctor: no se pudo escribir {}: {e}", ruta.display());
            }
        }
        Err(e) => eprintln!("sentinela doctor: no se pudo serializar la caché: {e}"),
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn v8_cache_doctor_vigencia() {
        assert!(cache_vigente(100, 100));
        assert!(cache_vigente(100, 160));
        assert!(!cache_vigente(100, 161));
        assert!(!cache_vigente(100, 99));
    }
}
