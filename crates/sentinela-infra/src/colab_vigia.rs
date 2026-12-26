/*! Vigía anti-fuga de sesiones Colab Pro en `dev66` (K1).

[por que en `sentinela vigilar` y no solo un proceso hijo] Un `sleep` suelto muere si cae el
terminal o la conexión SSH. El cron `sentinela vigilar` ya corre cada minuto en `dev66`: si no
hay trabajos activos y la última actividad supera 45 min (o hay una sesión `taller-cpu` que ya
no se usa), apaga las sesiones del pool. SG-35/SG-47: solo cierra las sesiones gestionadas (`taller-cpu`..`taller-cpu-6`); las sesiones ajenas se registran. */

use std::path::Path;
use std::process::Command;

/// Inactividad máxima sin trabajos activos antes de apagar Colab Pro (45 min).
pub const INACTIVIDAD_MAX_S: u64 = 2700;
/// SG-170: `taller-gpu` es la sesión más cara; se apaga a los 15 min sin uso.
pub const INACTIVIDAD_GPU_S: u64 = 900;
/// SG-98: umbrales del vigia desde [colab_vigia] (config.toml via entorno), defectos historicos.
fn env_u64(nombre: &str, defecto: u64) -> u64 { std::env::var(nombre).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(defecto) }
pub fn inactividad_max_s() -> u64 { env_u64("SENTINELA_VIGIA_INACTIVIDAD_S", INACTIVIDAD_MAX_S) }
pub fn inactividad_secundaria_s() -> u64 { env_u64("SENTINELA_VIGIA_SECUNDARIA_S", 1200) }
pub fn auditoria_cada_s() -> u64 { env_u64("SENTINELA_VIGIA_AUDITORIA_S", AUDITORIA_CADA_S) }
/// Cada cuánto auditar directamente `colab sessions`/`usage` por si hubo sesiones huérfanas (10 min).
pub const AUDITORIA_CADA_S: u64 = 600;
const SESION: &str = "taller-cpu";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accion {
    Esperar,
    ApagarPorInactividad,
    AuditarSesiones,
}

/// Decisión pura sobre si toca esperar, apagar por inactividad o auditar sesiones remotas.
pub fn evaluar_inactividad(
    actividad_ts: Option<u64>,
    hay_trabajos: bool,
    ultima_auditoria_ts: Option<u64>,
    ahora_s: u64,
) -> Accion {
    if hay_trabajos {
        return Accion::Esperar;
    }
    if actividad_ts.is_some_and(|ts| ahora_s.saturating_sub(ts) >= inactividad_max_s()) {
        return Accion::ApagarPorInactividad;
    }
    if ultima_auditoria_ts.is_none_or(|u| ahora_s.saturating_sub(u) >= auditoria_cada_s()) {
        return Accion::AuditarSesiones;
    }
    Accion::Esperar
}

/// Vigila la sesión Colab de `dev66`: solo actúa si `colab` y su keyring están instalados.
pub fn vigilar(casa: &Path, log: &mut dyn FnMut(&str)) {
    let colab = casa.join(".local/bin/colab");
    let keyring = casa.join(".local/share/python_keyring/keyring_pass.cfg");
    if !colab.is_file() || !keyring.is_file() {
        return;
    }
    let dir = casa.join(".local/share/sentinela");
    let act_path = dir.join("colab-actividad.ts");
    let audit_path = dir.join("colab-auditoria.ts");
    let trabajos_dir = dir.join("colab-trabajos");

    let hay_trabajos = hay_marcas_activas(&trabajos_dir);
    let act_ts = leer_u64(&act_path);
    let audit_ts = leer_u64(&audit_path);
    let ahora_s = crate::ahora();

    match evaluar_inactividad(act_ts, hay_trabajos, audit_ts, ahora_s) {
        Accion::Esperar => {}
        Accion::ApagarPorInactividad => {
            if apagar_sesiones_taller(&colab) {
                // limpieza best-effort: si la marca ya no existe, no hay nada que borrar
                let _ = std::fs::remove_file(&act_path);
                log(&format!("colab: sesiones del pool apagadas tras {}s sin uso", inactividad_max_s()));
            }
        }
        Accion::AuditarSesiones => {
            // el directorio de estado es best-effort: si falla, el vigía sigue sin auditar
            let _ = std::fs::create_dir_all(&dir);
            // sello de auditoría best-effort: no bloquea el cierre de sesiones
            let _ = std::fs::write(&audit_path, ahora_s.to_string());
            auditar_huerfanas(&colab, &act_path, act_ts, ahora_s, log);
        }
    }
}

fn hay_marcas_activas(dir: &Path) -> bool {
    let Ok(entradas) = std::fs::read_dir(dir) else { return false };
    entradas.flatten().any(|e| {
        let p = e.path();
        if !p.is_file() { return false; }
        // Marca de PID viva (si murió sin `trap`, la marca vieja de >2h caduca).
        let fresca = e.metadata().and_then(|m| m.modified()).ok()
            .and_then(|t| t.elapsed().ok()).is_some_and(|d| d.as_secs() < 7200);
        // marca caducada: se borra sin bloquear el barrido
        if !fresca { let _ = std::fs::remove_file(&p); }
        fresca
    })
}

/// ¿Merece la pena listar sesiones para cerrar alguna? Sin uso reciente global, siempre; con
/// una sola asignada, solo si su propio umbral (45 min la principal, 20 min el resto) venció.
fn debe_auditar_cierre(asignadas: u64, sin_uso_reciente: bool, hay_a_cerrar: bool) -> bool {
    sin_uso_reciente || asignadas > 1 || hay_a_cerrar
}

fn auditar_huerfanas(
    colab: &Path,
    act_path: &Path,
    act_ts: Option<u64>,
    ahora_s: u64,
    log: &mut dyn FnMut(&str),
) {
    let Some(salida) = correr_colab(colab, &["usage"]) else { return };
    let asignadas = extraer_asignaciones(&salida).unwrap_or(0);
    if asignadas == 0 {
        // sin asignaciones no queda actividad que conservar
        let _ = std::fs::remove_file(act_path);
        return;
    }
    let sin_uso_reciente = act_ts.is_none_or(|ts| ahora_s.saturating_sub(ts) >= inactividad_max_s());
    let Some(lista) = correr_colab(colab, &["sessions"]) else { return };
    let nombres = extraer_nombres_sesiones(&lista);
    for nombre in extraer_nombres_invalidos(&lista) {
        log(&format!("colab vigía: sesión ajena con nombre desconocido '{nombre}' detectada; no se cierra"));
    }
    for nombre in &nombres {
        if !es_sesion_taller(nombre, &sesiones_taller()) {
            log(&format!("colab vigía: sesión ajena '{nombre}' detectada; no se cierra"));
        }
    }
    let dir_act = act_path.parent().map(Path::to_path_buf).unwrap_or_default();
    let a_cerrar = sesiones_a_cerrar(&nombres, &|n| sin_uso_reciente || sesion_inactiva(&dir_act, n, ahora_s));
    // Con una sola sesión asignada solo se sale si no hay nada que cerrar: si es la secundaria
    // (`taller-cpu-2`) y lleva >20 min inactiva, su umbral propio manda sobre el global (SG-55).
    if !debe_auditar_cierre(asignadas, sin_uso_reciente, !a_cerrar.is_empty()) { return; }
    for nombre in a_cerrar {
        if detener_sesion(colab, nombre) {
            log(&format!("colab vigía: cerrada sesión '{nombre}' (asignadas={asignadas}, sin uso reciente)"));
        }
    }
    // limpieza best-effort de la marca de actividad tras cerrar
    if sin_uso_reciente { let _ = std::fs::remove_file(act_path); }
}

/// SG-47: sesiones gestionadas por sentinela: `taller-cpu` y `taller-cpu-2`..`taller-cpu-6`.
/// SG-87: sesiones del taller desde la config viva (env `SENTINELA_COLAB_SESIONES`, que fija la
/// CLI desde `[[overflow.trabajadores]]`); sin env, el rango histórico taller-cpu..taller-cpu-6.
fn sesiones_taller() -> Vec<String> {
    let mut v: Vec<String> = std::env::var("SENTINELA_COLAB_SESIONES").map(|v| v.split(',').map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect()).unwrap_or_default();
    if v.is_empty() {
        v.push(SESION.to_owned());
        for n in 2..=6 { v.push(format!("taller-cpu-{n}")); }
    }
    // SG-170: `taller-gpu` siempre es gestionada, aunque la config solo liste CPU.
    if !v.iter().any(|s| s == "taller-gpu") { v.push("taller-gpu".to_owned()); }
    v
}

fn es_sesion_taller(nombre: &str, sesiones: &[String]) -> bool { sesiones.iter().any(|s| s == nombre) }

/// SG-47: tras inactividad apaga todas las sesiones gestionadas presentes; si no se pueden
/// listar, intenta al menos la sesión por defecto como antes.
fn apagar_sesiones_taller(colab: &Path) -> bool {
    if let Some(lista) = correr_colab(colab, &["sessions"]) {
        let nombres = extraer_nombres_sesiones(&lista);
        let mut alguna = false;
        for nombre in sesiones_a_cerrar(&nombres, &|_| true) {
            alguna |= detener_sesion(colab, nombre);
        }
        if alguna { return true; }
    }
    detener_sesion(colab, SESION) || detener_sesion(colab, "taller-gpu")
}

/// SG-35/SG-47: solo se cierran las sesiones gestionadas por sentinela cuando no hay uso
/// reciente; las sesiones ajenas (p. ej. `stems`) nunca se tocan.
fn sesiones_a_cerrar<'a>(nombres: &'a [String], inactiva: &dyn Fn(&str) -> bool) -> Vec<&'a str> {
    nombres.iter().filter(|n| es_sesion_taller(n, &sesiones_taller()) && inactiva(n)).map(String::as_str).collect()
}

/// SG-52 (plan Fase 1): umbral de inactividad por sesion: 45 min la principal, 20 min las demas.
/// SG-170: `taller-gpu` baja a 15 min (o el umbral secundario si la config es menor).
fn umbral_inactividad_sesion(nombre: &str) -> u64 { umbral_inactividad_sesion_con(nombre, inactividad_max_s(), inactividad_secundaria_s()) }

/// SG-98: version pura con los umbrales dados (45 min principal, 20 min el resto por defecto).
fn umbral_inactividad_sesion_con(nombre: &str, principal_s: u64, secundaria_s: u64) -> u64 {
    if nombre == SESION { principal_s }
    else if nombre == "taller-gpu" { INACTIVIDAD_GPU_S.min(secundaria_s) }
    else { secundaria_s }
}

fn sesion_inactiva(dir: &Path, nombre: &str, ahora: u64) -> bool {
    let base = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let cand = base.join(format!("colab-actividad-{nombre}.ts"));
    let ts = cand.canonicalize().ok().filter(|c| c.starts_with(&base)).and_then(|c| leer_u64(&c));
    ts.is_none_or(|t| ahora.saturating_sub(t) >= umbral_inactividad_sesion(nombre))
}

pub fn extraer_asignaciones(usage: &str) -> Option<u64> {
    for linea in usage.lines() {
        if let Some(resto) = linea.trim().strip_prefix("Active assignments:") {
            return resto.split_whitespace().next()?.parse::<u64>().ok();
        }
    }
    None
}

fn nombre_valido(nombre: &str) -> bool {
    !nombre.is_empty()
        && !nombre.eq_ignore_ascii_case("colab")
        && nombre.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn agregar_sesion(salida: &mut Vec<String>, nombre: &str) {
    if nombre_valido(nombre) && !salida.iter().any(|n| n == nombre) {
        salida.push(nombre.to_owned());
    }
}

fn extraer_nombres_sesiones(texto: &str) -> Vec<String> {
    let mut salida = Vec::new();
    for linea in texto.lines() {
        let t = linea.trim();
        // Formato del CLI actual: `[stems] gpu-t4... | Hardware: ...`; `[colab] ...` son avisos.
        if let Some(resto) = t.strip_prefix('[') {
            if let Some((nombre, _)) = resto.split_once(']') {
                agregar_sesion(&mut salida, nombre.trim());
            }
            continue;
        }
        let limpia = linea.replace(['│', '┃', '|'], " ");
        let Some(primero) = limpia.split_whitespace().next() else { continue };
        let baja = primero.to_ascii_lowercase();
        if matches!(baja.as_str(), "name" | "session" | "sesión" | "sesion" | "id") {
            continue;
        }
        agregar_sesion(&mut salida, primero);
    }
    salida
}

/// SG-41: nombres entre corchetes que no son válidos (p. ej. `[?]`); se avisan, no se cierran.
fn extraer_nombres_invalidos(texto: &str) -> Vec<String> {
    let mut salida = Vec::new();
    for linea in texto.lines() {
        let t = linea.trim();
        let Some(resto) = t.strip_prefix('[') else { continue };
        let Some((nombre, _)) = resto.split_once(']') else { continue };
        let nombre = nombre.trim();
        let invalido = !nombre.is_empty()
            && !nombre.eq_ignore_ascii_case("colab")
            && !nombre_valido(nombre)
            && !salida.iter().any(|n| n == nombre);
        if invalido {
            salida.push(nombre.to_owned());
        }
    }
    salida
}

fn detener_sesion(colab: &Path, sesion: &str) -> bool {
    Command::new(colab)
        .args(["stop", "-s", sesion])
        .env("PYTHON_KEYRING_BACKEND", "keyrings.alt.file.PlaintextKeyring")
        .output()
        .is_ok_and(|o| o.status.success())
}

fn correr_colab(colab: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new(colab)
        .args(args)
        .env("PYTHON_KEYRING_BACKEND", "keyrings.alt.file.PlaintextKeyring")
        .output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn leer_u64(ruta: &Path) -> Option<u64> {
    std::fs::read_to_string(ruta).ok()?.trim().parse::<u64>().ok()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn vigia_respeta_trabajos_y_corta_inactividad() {
        assert_eq!(evaluar_inactividad(Some(100), true, None, 5000), Accion::Esperar);
        assert_eq!(evaluar_inactividad(Some(1000), false, Some(1500), 1800), Accion::Esperar);
        assert_eq!(evaluar_inactividad(Some(1000), false, Some(1000), 1700), Accion::AuditarSesiones);
        assert_eq!(evaluar_inactividad(Some(1000), false, Some(3600), 1000 + INACTIVIDAD_MAX_S), Accion::ApagarPorInactividad);
        // SG-98: umbrales por sesion con valores de config.
        assert_eq!(umbral_inactividad_sesion_con("taller-cpu", 3000, 900), 3000);
        assert_eq!(umbral_inactividad_sesion_con("taller-cpu-2", 3000, 900), 900);
        assert_eq!(umbral_inactividad_sesion_con("taller-gpu", 3000, 900), 900);
        assert_eq!(umbral_inactividad_sesion_con("taller-gpu", 3000, 1200), INACTIVIDAD_GPU_S);
        assert_eq!(INACTIVIDAD_GPU_S, 900);
    }

    #[test]
    fn lee_asignaciones_y_sesiones() {
        let u = "Current balance: 570.62 compute units\nUsage rate: 0.26/hr\nActive assignments: 2 (taller-cpu)\n";
        assert_eq!(extraer_asignaciones(u), Some(2));
        let s = "[colab] Sessions:\n│ Name       │ Status │\n│────────────┼────────│\n│ taller-cpu │ READY  │\n│ extra      │ READY  │\n";
        assert_eq!(extraer_nombres_sesiones(s), vec!["taller-cpu", "extra"]);
    }

    #[test]
    fn auditar_con_una_sesion_solo_si_vencio_su_umbral() {
        assert!(!debe_auditar_cierre(1, false, false));
        assert!(debe_auditar_cierre(1, false, true));
        assert!(debe_auditar_cierre(1, true, false));
        assert!(debe_auditar_cierre(2, false, false));
    }

    #[test]
    fn reconoce_corchetes_y_solo_cierra_taller_cpu() {
        let s = "[colab] Pruned 1 stale local session(s).\n[stems] gpu-t4-s-usc1b1-fj31wusrqzt2 | Hardware: T4\n[taller-cpu] cpu-high-8 | Hardware: CPU\n[taller-cpu-2] m-hm-2 | Hardware: CPU\n[taller-cpu-6] m-hm-6 | Hardware: CPU\n[taller-cpu-7] m-hm-7 | Hardware: CPU\n[taller-cpu-x] m-hm-x | Hardware: CPU\n";
        let nombres = extraer_nombres_sesiones(s);
        assert_eq!(nombres, vec!["stems".to_owned(), "taller-cpu".to_owned(), "taller-cpu-2".to_owned(), "taller-cpu-6".to_owned(), "taller-cpu-7".to_owned(), "taller-cpu-x".to_owned()]);
        assert_eq!(sesiones_a_cerrar(&nombres, &|_| true), vec!["taller-cpu", "taller-cpu-2", "taller-cpu-6"]);
        assert!(sesiones_a_cerrar(&nombres, &|_| false).is_empty());
        assert!(sesiones_a_cerrar(&["stems".to_owned()], &|_| true).is_empty());
        assert!(es_sesion_taller("taller-cpu-3", &sesiones_taller()));
        assert!(es_sesion_taller("taller-gpu", &sesiones_taller()));
        assert!(!es_sesion_taller("taller-cpu-7", &sesiones_taller()));
        assert!(!es_sesion_taller("taller-cpu-x", &sesiones_taller()));
    }

    #[test]
    fn avisa_nombres_invalidos_como_interrogante_sin_cerrarlos() {
        let s = "[?] m-hm-euw4c0 | Hardware: CPU\n[taller-cpu] m-hm-use4b | Hardware: CPU\n[stems] gpu-t4 | Hardware: T4\n";
        let validos = extraer_nombres_sesiones(s);
        assert_eq!(validos, vec!["taller-cpu".to_owned(), "stems".to_owned()]);
        assert_eq!(extraer_nombres_invalidos(s), vec!["?".to_owned()]);
        assert_eq!(sesiones_a_cerrar(&validos, &|_| true), vec!["taller-cpu"]);
        assert!(sesiones_a_cerrar(&extraer_nombres_invalidos(s), &|_| true).is_empty());
    }
}
