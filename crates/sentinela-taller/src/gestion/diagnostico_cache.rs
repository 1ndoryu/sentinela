//! V8: caché corta de las comprobaciones remotas de `doctor`.
//! V183: caché aparte para `huerfanos` (umbrales de 2 h y 12 h: 10 min de caché no engañan).
//! V190: caché corta (60 s) para los checks locales lentos de `doctor` (`tuneles` lanza un
//! PowerShell, `guardianes` un `git config --global`, `fichas` recorre 22 proyectos en OneDrive
//! y `mutagen_sesiones` lanza mutagen): en carga sumaban ~0,9 s aunque el resto viniera de caché.
//! V195: los TTL de 60 s casi no acertaban en uso interactivo; la caché remota y la de checks
//! lentos pasan a 10 min (como huérfanos) y escribir el estado del túnel invalida `tuneles`.

use std::path::{Path, PathBuf};

use super::diagnostico::Comprobacion;

/// V195: con 60 s la caché remota (~4,8 s de ssh) casi no acertaba en uso interactivo; se
/// reutiliza 10 min, como los huérfanos, y `--vivo` la salta. Lo que cambia con `up`/`stop`
/// (`tuneles`) invalida su propia caché al escribir el estado.
const CACHE_DOCTOR_S: i64 = 600;
/// V183: `resumen_todos` lanza ~80 `git` en 21 proyectos y domina el `doctor` en caché (~10 s).
const CACHE_HUERFANOS_S: i64 = 600;
/// V190: los checks locales lentos corren en cada `doctor` aunque el resto venga de caché:
/// `tuneles` (PowerShell `ssh_vivos`, ~0,6–1 s), `guardianes` (`git config --global`, ~0,1–0,5 s),
/// `fichas` (recorre 22 proyectos en OneDrive, ~0,3–0,4 s) y `mutagen_sesiones` (~80 ms). Se
/// reutilizan 10 min (V195: antes 60 s, que no acertaban en uso interactivo); `--vivo` los
/// recalcula y `escribir_tunel` invalida la de `tuneles`.
const CACHE_LENTOS_S: i64 = 600;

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

/// V195: con 10 min de caché, un `up`/`stop`/rearme reciente quedaría tapado por el veredicto
/// viejo; escribir o borrar el estado del túnel la invalida para que el `doctor` siguiente mida.
pub(crate) fn invalidar_cache_tuneles() {
    invalidar(&ruta_cache_tuneles());
}

fn invalidar(ruta: &Path) {
    if let Err(e) = std::fs::remove_file(ruta) {
        if e.kind() != std::io::ErrorKind::NotFound {
            eprintln!("sentinela doctor: no se pudo invalidar {}: {e}", ruta.display());
        }
    }
}

fn ruta_cache_guardianes() -> PathBuf {
    crate::estado::dir_estado().join("doctor-guardianes.json")
}

fn ruta_cache_fichas() -> PathBuf {
    crate::estado::dir_estado().join("doctor-fichas.json")
}

fn ruta_cache_mutagen() -> PathBuf {
    crate::estado::dir_estado().join("doctor-mutagen.json")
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

fn leer_comprobacion_en(ruta: &Path, ahora: i64, ttl_s: i64) -> Option<Comprobacion> {
    let cache: CacheComprobacion = leer_json(ruta)?;
    cache_vigente_con(cache.ts, ahora, ttl_s).then_some(cache.comprobacion)
}

/// V190: envuelve un check local con la caché de 10 min (V195); `--vivo` la salta y la renueva.
fn con_cache(ruta: PathBuf, que: &str, vivo: bool, comprobar: impl FnOnce() -> Comprobacion) -> Comprobacion {
    if !vivo {
        if let Some(cache) = leer_comprobacion_en(&ruta, ahora_s(), CACHE_LENTOS_S) { return cache; }
    }
    let comprobacion = comprobar();
    guardar_json(&ruta, &CacheComprobacion { ts: ahora_s(), comprobacion: comprobacion.clone() }, que);
    comprobacion
}

/// V190: `comprobar_tuneles` con la caché de 10 min delante (V195 la invalida al escribir el túnel).
pub(super) fn comprobar_tuneles_con_cache(host: &str, vivo: bool) -> Comprobacion {
    con_cache(ruta_cache_tuneles(), "la caché de túneles", vivo, || super::diagnostico_config::comprobar_tuneles(host))
}

/// V190: `comprobar_guardianes` con la caché de 10 min delante.
pub(super) fn comprobar_guardianes_con_cache(vivo: bool) -> Comprobacion {
    con_cache(ruta_cache_guardianes(), "la caché de guardianes", vivo, super::diagnostico_guardianes::comprobar_guardianes)
}

/// V190: `comprobar_fichas` (recorre 22 proyectos en OneDrive) con la caché de 10 min delante.
pub(super) fn comprobar_fichas_con_cache(vivo: bool) -> Comprobacion {
    con_cache(ruta_cache_fichas(), "la caché de fichas", vivo, super::diagnostico_config::comprobar_fichas)
}

/// V190: `comprobar_mutagen_sesiones` (lanza mutagen) con la caché de 10 min delante.
pub(super) fn comprobar_mutagen_con_cache(vivo: bool) -> Comprobacion {
    con_cache(ruta_cache_mutagen(), "la caché de mutagen", vivo, super::diagnostico_config::comprobar_mutagen_sesiones)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn v8_cache_doctor_vigencia() {
        // V195: la caché remota pasa de 60 s a 600 s.
        assert!(cache_vigente(100, 100));
        assert!(cache_vigente(100, 700));
        assert!(!cache_vigente(100, 701));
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
        // V195: el TTL de los checks lentos pasa de 60 s a 600 s.
        assert!(cache_vigente_con(100, 700, CACHE_LENTOS_S));
        assert!(!cache_vigente_con(100, 701, CACHE_LENTOS_S));
        let ruta = std::env::temp_dir().join(format!("sentinela-v190-tuneles-{}.json", std::process::id()));
        let c = Comprobacion { nombre: "tuneles".into(), ok: true, detalle: "5 túneles vivos".into() };
        let texto = serde_json::to_string(&CacheComprobacion { ts: 100, comprobacion: c }).unwrap_or_default();
        assert!(std::fs::write(&ruta, texto).is_ok());
        assert!(leer_comprobacion_en(&ruta, 700, CACHE_LENTOS_S).is_some(), "vigente a los 600 s");
        assert!(leer_comprobacion_en(&ruta, 701, CACHE_LENTOS_S).is_none(), "pasados 600 s vence");
        let _ = std::fs::remove_file(&ruta);
    }

    #[test]
    fn v195_invalidar_borra_la_cache() {
        let ruta = std::env::temp_dir().join(format!("sentinela-v195-invalidar-{}.json", std::process::id()));
        assert!(std::fs::write(&ruta, "{}").is_ok());
        invalidar(&ruta);
        assert!(!ruta.exists(), "invalidar borra la caché de túneles");
        invalidar(&ruta); // sin archivo no falla ni se queja
    }
}
