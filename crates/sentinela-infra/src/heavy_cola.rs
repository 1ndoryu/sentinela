/*! Foto de la cola de compilacion (SG-15): titular, esperas vivas con su techo y expiraciones recientes. Vive fuera de heavy.rs desde SG-23 para que el modulo del candado no pase de 450 lineas efectivas. */

use std::path::Path;

use crate::{candado, cola};

/// Segundos que lleva vivo un PID, desde /proc (el desde del buzon es texto, no calculable).
pub(crate) fn elapsed_pid(pid: u32) -> Option<u64> {
    let uptime: f64 = std::fs::read_to_string("/proc/uptime").ok()?.split_whitespace().next()?.parse().ok()?;
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let resto = stat.rsplit(')').next()?;
    let arranque_ticks: u64 = resto.split_whitespace().nth(19)?.parse().ok()?;
    let arranque = arranque_ticks as f64 / 100.0;
    Some((uptime - arranque).max(0.0) as u64)
}

fn fmt_duracion(s: u64) -> String {
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, (s % 3600) / 60, s % 60) }
    else { format!("{}:{:02}", s / 60, s % 60) }
}

fn expiradas_recientes(log: &Path) -> usize {
    let Ok(texto) = std::fs::read_to_string(log) else { return 0 };
    texto.lines().rev().take(300).filter(|l| l.contains("estado=tiempo_agotado")).count()
}

/// SG-15: foto rapida de la cola (titular, esperas vivas con su techo y expiraciones recientes).
pub fn foto_cola(config: &crate::heavy::Config) -> String {
    let mut salida = Vec::new();
    match candado::leer_dueno_completo(&config.candado) {
        Some(d) if candado::vive(d.pid) => {
            let lleva = candado::edad_dueno(&config.candado).map(|s| format!(", lleva {}", fmt_duracion(s))).unwrap_or_default();
            salida.push(format!("titular: PID {} (proyecto: {}, cmd: {}) desde {}{}", d.pid, d.proyecto, d.cmd, d.desde, lleva));
        }
        _ => salida.push("titular: nadie (candado libre)".to_owned()),
    }
    let vivos: Vec<cola::Turno> = cola::leer_cola(&config.candado).into_iter().filter(|t| candado::vive(t.pid)).collect();
    if vivos.is_empty() {
        salida.push("cola: sin esperas".to_owned());
    } else {
        salida.push(format!("cola ({} esperando):", vivos.len()));
        for (i, t) in vivos.iter().enumerate() {
            let esperado = elapsed_pid(t.pid).unwrap_or(0);
            let techo_restante = config.espera_max.as_secs().saturating_sub(esperado);
            salida.push(format!("  {}. PID {} desde {}, esperado {}, techo en {}", i + 1, t.pid, t.desde, fmt_duracion(esperado), fmt_duracion(techo_restante)));
        }
    }
    salida.push(format!("expiradas recientes (ultimas 300 lineas del registro): {}", expiradas_recientes(&config.log_esperas)));
    // SG-101: la foto sugiere el siguiente paso en vez de invitar a sondear en bucle.
    salida.push("siguiente paso: sigue con trabajo no pesado y vuelve a mirar con 'sentinela cola' al terminarlo (sin bucle Start-Sleep + cola)".to_owned());
    salida.join("\n")
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::time::{Duration, SystemTime};

    #[test]
    fn foto_cola_mide_al_titular_desde_el_buzon_no_desde_el_pid() {
        let dir = std::env::temp_dir().join(format!("sentinela-cola-{}", std::process::id()));
        assert!(std::fs::create_dir_all(&dir).is_ok());
        let buzon = dir.join("cm-heavy.lock.owner");
        let pid = std::process::id();
        assert!(std::fs::write(&buzon, format!("pid={pid}\tproyecto=demo\tcmd=sleep 1\tdesde=2026-12-22 23:00:00")).is_ok());
        let archivo = std::fs::OpenOptions::new().write(true).open(&buzon);
        assert!(archivo.is_ok());
        let hace = SystemTime::now() - Duration::from_secs(125);
        if let Ok(archivo) = archivo { assert!(archivo.set_times(std::fs::FileTimes::new().set_modified(hace)).is_ok()); }
        let config = crate::heavy::Config {
            candado: dir.join("cm-heavy.lock"),
            log_esperas: dir.join("esperas.log"),
            espera: Duration::from_secs(900),
            espera_max: Duration::from_secs(14400),
            ..crate::heavy::Config::default()
        };
        let foto = foto_cola(&config);
        assert!(foto.contains("titular: PID"), "{foto}");
        assert!(foto.contains("lleva 2:05"), "{foto}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
