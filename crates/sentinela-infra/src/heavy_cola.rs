/*! Foto de la cola de compilacion (SG-15): titular, esperas vivas con su techo y expiraciones recientes. Vive fuera de heavy.rs desde SG-23 para que el modulo del candado no pase de 450 lineas efectivas. V199: tambien libera el candado (`sentinela cola --liberar <pid>`). */

use std::path::Path;
use std::time::{Duration, Instant};

use crate::candado::{self, Nombre, Resultado};
use crate::cola;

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

/// V199: `sentinela cola --liberar <pid>`: libera el candado matando al titular y su arbol.
///
/// [por que existe] Si el cliente o el ssh de `sentinela run` se corta, el `heavy` remoto sigue
/// reteniendo `cm-heavy` (y su scope compilando) sin forma soportada de liberarlo: AREA-16 lo
/// resolvio matando el hijo a mano. Aqui la liberacion es acotada: solo con el PID que `sentinela
/// cola` muestra como titular, solo si el candado sigue tomado y solo si ese PID es de la cola.
///
/// [por que se mata el arbol entero] El `flock` vive en el `File` de `sentinela heavy` (Rust abre
/// con CLOEXEC) y muere con el, pero el scope de `systemd-run` sobrevive como huerfano y seguiria
/// compilando sin candado; por eso se matan primero los descendientes y luego el titular.
pub fn liberar_titular(config: &crate::heavy::Config, pid: u32) -> i32 {
    if !cfg!(target_os = "linux") {
        eprintln!("sentinela cola: --liberar solo tiene sentido en el taller (Linux)");
        return 2;
    }
    let ruta = &config.candado;
    let Some(dueno) = candado::leer_dueno_completo(ruta) else {
        eprintln!("sentinela cola: el buzon de {} no tiene titular; no se libera nada", ruta.display());
        return 2;
    };
    if dueno.pid != pid {
        eprintln!("sentinela cola: el titular es PID {} (no {pid}); no se libera nada", dueno.pid);
        return 2;
    }
    if !vivo(pid) {
        println!("titular: PID {pid} ya no vive; candado libre");
        return 0;
    }
    // Un buzon viejo puede apuntar a un PID reutilizado: solo se mata si el candado sigue tomado.
    match candado::pedir(Nombre::Heavy, ruta, Duration::ZERO) {
        Resultado::Tomado(c) => {
            c.soltar();
            println!("titular: PID {pid} no tiene el candado (buzon viejo); candado libre");
            return 0;
        }
        Resultado::SinArchivo(e) => { eprintln!("sentinela cola: no se pudo abrir {}: {e}", ruta.display()); return 2; }
        Resultado::Ocupado { .. } => {}
    }
    let cmd = cmdline_de(pid);
    if !es_titular(&cmd) {
        eprintln!("sentinela cola: el PID {pid} no es de la cola ({cmd}); no se libera nada");
        return 2;
    }
    let arbol = arbol_de(pid);
    for p in arbol.iter().skip(1).rev() { let _ = senalar(*p, "-TERM"); } // hijos primero: si cae el titular, el arbol se reparenta
    let _ = senalar(pid, "-TERM"); // matar es best-effort: si ya cayo, kill devuelve error y se ignora
    let mut vivos = esperar_muertes(&arbol, Duration::from_secs(2));
    if !vivos.is_empty() {
        for p in &vivos { let _ = senalar(*p, "-KILL"); } // los que ignoran TERM caen con KILL; best-effort igual
        vivos = esperar_muertes(&vivos, Duration::from_millis(800));
    }
    let hijos = arbol.len().saturating_sub(1);
    match candado::pedir(Nombre::Heavy, ruta, Duration::ZERO) {
        Resultado::Tomado(c) => {
            c.soltar();
            println!("liberado: PID {pid} (+{hijos} del arbol); candado libre");
            0
        }
        Resultado::Ocupado { dueno } => {
            let quien = dueno.map_or_else(|| "desconocido".to_owned(), |p| format!("PID {p}"));
            eprintln!("sentinela cola: el candado sigue ocupado ({quien}) tras liberar PID {pid}");
            1
        }
        Resultado::SinArchivo(e) => { eprintln!("sentinela cola: no se pudo abrir {}: {e}", ruta.display()); 2 }
    }
}

/// PIDs del arbol de `raiz` (raiz primero) a partir de una tabla `(pid, ppid)`.
fn arbol_desde(raiz: u32, tabla: &[(u32, u32)]) -> Vec<u32> {
    let mut salida = vec![raiz];
    let mut i = 0;
    while i < salida.len() {
        let padre = salida[i];
        for (pid, ppid) in tabla {
            if *ppid == padre && !salida.contains(pid) { salida.push(*pid); }
        }
        i += 1;
    }
    salida
}

/// `(ppid, estado)` de `/proc/<pid>/stat`; `None` si el proceso ya no esta.
fn leer_stat(pid: u32) -> Option<(u32, String)> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let resto = stat.rsplit_once(')')?.1;
    let mut campos = resto.split_whitespace();
    let estado = campos.next()?.to_owned();
    let ppid = campos.next()?.parse().ok()?;
    Some((ppid, estado))
}

/// Vivo de verdad: un zombi ya termino (sigue en `/proc` hasta que lo recogen).
fn vivo(pid: u32) -> bool {
    leer_stat(pid).is_some_and(|(_, estado)| estado != "Z")
}

/// Arbol de procesos vivos de `raiz`, leido de `/proc`.
fn arbol_de(raiz: u32) -> Vec<u32> {
    let Ok(entradas) = std::fs::read_dir("/proc") else { return vec![raiz] };
    let tabla: Vec<(u32, u32)> = entradas.flatten()
        .filter_map(|e| e.file_name().to_str()?.parse::<u32>().ok())
        .filter_map(|pid| leer_stat(pid).map(|(ppid, _)| (pid, ppid)))
        .collect();
    arbol_desde(raiz, &tabla)
}

/// Linea de ordenes del proceso (`/proc/<pid>/cmdline`, con espacios).
fn cmdline_de(pid: u32) -> String {
    let Ok(bytes) = std::fs::read(format!("/proc/{pid}/cmdline")) else { return String::new() };
    let partes: Vec<String> = bytes.split(|b| *b == 0).filter(|t| !t.is_empty()).map(|t| String::from_utf8_lossy(t).into_owned()).collect();
    partes.join(" ")
}

/// ¿La linea de ordenes es de la cola? `sentinela heavy ...`, `cm-heavy ...` o `bash .../cm-heavy`.
fn es_titular(cmdline: &str) -> bool {
    let mut it = cmdline.split_whitespace();
    let Some(primero) = it.next() else { return false };
    let base = primero.rsplit(['/', '\\']).next().unwrap_or(primero);
    let resto: Vec<&str> = it.collect();
    match base {
        "cm-heavy" => true,
        "sentinela" => resto.first() == Some(&"heavy"),
        "bash" | "sh" => resto.iter().any(|t| t.rsplit(['/', '\\']).next() == Some("cm-heavy")),
        _ => false,
    }
}

/// Manda una senal con `kill` (sin shell ni `unsafe`): `true` si el proceso la acepto.
fn senalar(pid: u32, sig: &str) -> bool {
    std::process::Command::new("kill").args([sig, &pid.to_string()]).status().is_ok_and(|s| s.success())
}

/// Espera hasta que los PIDs dejen de estar vivos (o venza el tope) y devuelve los que quedan.
fn esperar_muertes(pids: &[u32], tope: Duration) -> Vec<u32> {
    let fin = Instant::now() + tope;
    loop {
        let vivos: Vec<u32> = pids.iter().copied().filter(|p| vivo(*p)).collect();
        if vivos.is_empty() || Instant::now() >= fin { return vivos; }
        std::thread::sleep(Duration::from_millis(100));
    }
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

    #[test]
    fn v199_arbol_desde_ordena_raiz_e_hijos() {
        let tabla = vec![(10, 1), (11, 10), (12, 11), (13, 10), (20, 1)];
        assert_eq!(arbol_desde(10, &tabla), vec![10, 11, 13, 12]);
        assert_eq!(arbol_desde(99, &tabla), vec![99]);
    }

    #[test]
    fn v199_es_titular_reconoce_sentinela_heavy_y_cm_heavy() {
        assert!(es_titular("/home/dev/.local/bin/sentinela heavy bash -lc cargo build"));
        assert!(es_titular("cm-heavy bash -lc cargo build"));
        assert!(es_titular("bash /usr/local/bin/cm-heavy cargo build"));
        assert!(!es_titular("sentinela doctor"));
        assert!(!es_titular("cargo build"));
        assert!(!es_titular(""));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn v199_liberar_rechaza_un_pid_que_no_es_el_titular() {
        let dir = std::env::temp_dir().join(format!("sentinela-liberar-{}", std::process::id()));
        assert!(std::fs::create_dir_all(&dir).is_ok());
        let buzon = dir.join("cm-heavy.lock.owner");
        assert!(std::fs::write(&buzon, "pid=424242\tproyecto=demo\tcmd=cargo build\tdesde=2026-12-22 23:00:00").is_ok());
        let config = crate::heavy::Config { candado: dir.join("cm-heavy.lock"), log_esperas: dir.join("esperas.log"), ..crate::heavy::Config::default() };
        // 1 no es el titular del buzon (424242): se rechaza sin tocar el candado ni matar nada.
        assert_eq!(liberar_titular(&config, 1), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn v199_liberar_con_candado_libre_no_mata_al_pid_del_buzon() {
        let dir = std::env::temp_dir().join(format!("sentinela-liberar-libre-{}", std::process::id()));
        assert!(std::fs::create_dir_all(&dir).is_ok());
        let pid = std::process::id();
        let buzon = dir.join("cm-heavy.lock.owner");
        // El buzon apunta a este mismo proceso (vivo), pero el candado no esta tomado: no debe matar.
        assert!(std::fs::write(&buzon, format!("pid={pid}\tproyecto=demo\tcmd=viejo\tdesde=2026-12-22 23:00:00")).is_ok());
        let config = crate::heavy::Config { candado: dir.join("cm-heavy.lock"), log_esperas: dir.join("esperas.log"), ..crate::heavy::Config::default() };
        assert_eq!(liberar_titular(&config, pid), 0);
        assert!(vivo(pid));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
