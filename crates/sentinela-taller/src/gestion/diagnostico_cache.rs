//! V8: caché corta de las comprobaciones remotas de `doctor`.
//! V183: caché aparte para `huerfanos` (umbrales de 2 h y 12 h: 10 min de caché no engañan).
//! V190: caché corta (60 s) para los checks locales lentos (`tuneles` lanza un PowerShell y
//! `guardianes` un `git config --global` en cada `doctor`).

use std::path::{Path, PathBuf};

use super::diagnostico::Comprobacion;

const CACHE_DOCTOR_S: i64 = 60;
/// V183: `resumen_todos` lanza ~80 `git` en 21 proyectos y domina el `doctor` en caché (~10 s).
const CACHE_HUERFANOS_S: i64 = 600;
/// V190: `comprobar_tuneles` (PowerShell `ssh_vivos`, ~0,6–1 s) y `comprobar_guardianes`
/// (`git config --global`, ~0,3–0,5 s) corren en cada `doctor` aunque el resto venga de caché;
/// se reutilizan 60 s (mismo TTL que la caché remota) y `--vivo` los recalcula.
const CACHE_LENTOS_S: i64 = 60;

#[derive(serde::Serialize, serde::Deserialize)]
struct CacheDoctor {
    ts: i64,
    comprobaciones: Vec<Comprobacion>,
}

#[derive(serde::Serialize, serde::Deserialize)]
struct CacheComprobacion {
    ts: i64,
    comprobacion: Comprobacion,
}

fn ahora_s() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn ruta_cache_doctor() -> PathBuf {
    crate::estado::dir_estado().join("doctor-remoto.json")
}

fn ruta_cache_huerfanos() -> PathBuf {
    crate::estado::dir_estado().join("doctor-huerfanos.json")
}

fn ruta_cache_tuneles() -> PathBuf {
    crate::estado::dir_estado().join("doctor-tuneles.json")
}

fn ruta_cache_guardianes() -> PathBuf {
    crate::estado::dir_estado().join("doctor-guardianes.json")
}

fn cache_vigente(ts: i64, ahora: i64) -> bool {
    cache_vigente_con(ts, ahora, CACHE_DOCTOR_S)
}

fn cache_vigente_con(ts: i64, ahora: i64, ttl_s: i64) -> bool {
    (0..=ttl_s).contains(&(ahora - ts))
}

fn leer_json<T: serde::de::DeserializeOwned>(ruta: &Path) -> Option<T> {
    let texto = std::fs::read_to_string(ruta).ok()?;
    serde_json::from_str(&texto).ok()
}

fn guardar_json<T: serde::Serialize>(ruta: &Path, valor: &T, que: &str) {
    if let Some(padre) = ruta.parent() {
        if let Err(e) = std::fs::create_dir_all(padre) {
            eprintln!("sentinela doctor: no se pudo crear {}: {e}", padre.display());
            return;
        }
    }
    match serde_json::to_string(valor) {
        Ok(texto) => {
            if let Err(e) = std::fs::write(ruta, texto) {
                eprintln!("sentinela doctor: no se pudo escribir {}: {e}", ruta.display());
            }
        }
        Err(e) => eprintln!("sentinela doctor: no se pudo serializar {que}: {e}"),
    }
}

pub(super) fn leer_cache_doctor() -> Option<Vec<Comprobacion>> {
    let cache: CacheDoctor = leer_json(&ruta_cache_doctor())?;
    if !cache_vigente(cache.ts, ahora_s()) { return None; }
    Some(cache.comprobaciones)
}

pub(super) fn guardar_cache_doctor(comprobaciones: &[Comprobacion]) {
    guardar_json(&ruta_cache_doctor(), &CacheDoctor { ts: ahora_s(), comprobaciones: comprobaciones.to_vec() }, "la caché remota");
}

/// V183: `None` si no hay caché de huérfanos o pasó de 10 min.
pub(super) fn leer_cache_huerfanos() -> Option<Comprobacion> {
    leer_comprobacion_en(&ruta_cache_huerfanos(), ahora_s(), CACHE_HUERFANOS_S)
}

pub(super) fn guardar_cache_huerfanos(comprobacion: &Comprobacion) {
    guardar_json(&ruta_cache_huerfanos(), &CacheComprobacion { ts: ahora_s(), comprobacion: comprobacion.clone() }, "la caché de huérfanos");
}

/// V190: `None` si no hay caché de túneles o pasó de 60 s.
pub(super) fn leer_cache_tuneles() -> Option<Comprobacion> {
    leer_comprobacion_en(&ruta_cache_tuneles(), ahora_s(), CACHE_LENTOS_S)
}

pub(super) fn guardar_cache_tuneles(comprobacion: &Comprobacion) {
    guardar_json(&ruta_cache_tuneles(), &CacheComprobacion { ts: ahora_s(), comprobacion: comprobacion.clone() }, "la caché de túneles");
}

fn leer_comprobacion_en(ruta: &Path, ahora: i64, ttl_s: i64) -> Option<Comprobacion> {
    let cache: CacheComprobacion = leer_json(ruta)?;
    cache_vigente_con(cache.ts, ahora, ttl_s).then_some(cache.comprobacion)
}

/// V190: `None` si no hay caché de guardianes o pasó de 60 s.
pub(super) fn leer_cache_guardianes() -> Option<Comprobacion> {
    leer_comprobacion_en(&ruta_cache_guardianes(), ahora_s(), CACHE_LENTOS_S)
}

pub(super) fn guardar_cache_guardianes(comprobacion: &Comprobacion) {
    guardar_json(&ruta_cache_guardianes(), &CacheComprobacion { ts: ahora_s(), comprobacion: comprobacion.clone() }, "la caché de guardianes");
}

/// V190: `comprobar_tuneles` con la caché de 60 s delante; `--vivo` la salta y la renueva.
pub(super) fn comprobar_tuneles_con_cache(host: &str, vivo: bool) -> Comprobacion {
    if !vivo {
        if let Some(cache) = leer_cache_tuneles() { return cache; }
    }
    let comprobacion = super::diagnostico_config::comprobar_tuneles(host);
    guardar_cache_tuneles(&comprobacion);
    comprobacion
}

/// V190: `comprobar_guardianes` con la caché de 60 s delante; `--vivo` la salta y la renueva.
pub(super) fn comprobar_guardianes_con_cache(vivo: bool) -> Comprobacion {
    if !vivo {
        if let Some(cache) = leer_cache_guardianes() { return cache; }
    }
    let comprobacion = super::diagnostico_guardianes::comprobar_guardianes();
    guardar_cache_guardianes(&comprobacion);
    comprobacion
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

    #[test]
    fn v183_cache_huerfanos_vigencia_y_lectura() {
        assert!(cache_vigente_con(100, 700, CACHE_HUERFANOS_S));
        assert!(!cache_vigente_con(100, 701, CACHE_HUERFANOS_S));
        assert!(!cache_vigente_con(100, 99, CACHE_HUERFANOS_S));
        let ruta = std::env::temp_dir().join(format!("sentinela-v183-huerfanos-{}.json", std::process::id()));
        let c = Comprobacion { nombre: "huerfanos".into(), ok: true, detalle: "aviso: 1 hallazgos".into() };
        let texto = serde_json::to_string(&CacheComprobacion { ts: 100, comprobacion: c }).unwrap_or_default();
        assert!(std::fs::write(&ruta, texto).is_ok());
        let leida = leer_comprobacion_en(&ruta, 700, CACHE_HUERFANOS_S);
        assert!(leida.is_some(), "la caché vigente debe leerse");
        if let Some(x) = leida {
            assert_eq!((x.nombre.as_str(), x.ok, x.detalle.as_str()), ("huerfanos", true, "aviso: 1 hallazgos"));
        }
        assert!(leer_comprobacion_en(&ruta, 701, CACHE_HUERFANOS_S).is_none(), "pasados 600 s la caché vence");
        // La limpieza no cambia la aserción anterior.
        let _ = std::fs::remove_file(&ruta);
    }

    #[test]
    fn v190_cache_tuneles_vigencia() {
        assert!(cache_vigente_con(100, 160, CACHE_LENTOS_S));
        assert!(!cache_vigente_con(100, 161, CACHE_LENTOS_S));
        let ruta = std::env::temp_dir().join(format!("sentinela-v190-tuneles-{}.json", std::process::id()));
        let c = Comprobacion { nombre: "tuneles".into(), ok: true, detalle: "5 túneles vivos".into() };
        let texto = serde_json::to_string(&CacheComprobacion { ts: 100, comprobacion: c }).unwrap_or_default();
        assert!(std::fs::write(&ruta, texto).is_ok());
        assert!(leer_comprobacion_en(&ruta, 160, CACHE_LENTOS_S).is_some(), "vigente a los 60 s");
        assert!(leer_comprobacion_en(&ruta, 161, CACHE_LENTOS_S).is_none(), "pasados 60 s vence");
        let _ = std::fs::remove_file(&ruta);
    }
}
