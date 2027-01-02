//! SG-77: validador de configuraciones (FALLA/AVISO) de fichas y árboles de proyecto.
//! Vive fuera de `diagnostico.rs` para que ese archivo no crezca sin límite (regla archivo-enorme).

use super::diagnostico::Comprobacion;
use crate::ciclo::estado_arranque::modo_activo;
use sentinela_base::salud::problemas::{hallazgos_config, raiz_ficha};

/// `config`: existe, parsea y (en Unix) tiene permisos 0600. Sin archivo lo dice explícitamente.
pub(crate) fn comprobar_config() -> Comprobacion {
    let ruta = crate::config::ruta_config();
    // En Windows no hay `0600` que comprobar: los `mut` sobran y el compilador lo dice.
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut detalle = ruta.display().to_string();
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut ok = ruta.is_file();
    if !ok { detalle = format!("{detalle} (sin config.toml)"); }
    if ok {
        match std::fs::read_to_string(&ruta)
            .map_err(|e| e.to_string())
            .and_then(|texto| crate::config::validar_claves_raiz(&texto).map_err(|e| e.to_string()))
        {
            Ok(()) => {}
            Err(e) => {
                ok = false;
                detalle = format!("{detalle}: {e}");
            }
        }
    }
    #[cfg(unix)]
    if ok {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = std::fs::metadata(&ruta) {
            let modo = meta.permissions().mode() & 0o777;
            ok = modo == 0o600;
            detalle = format!("{detalle} (0600: {modo:o})");
        }
    }
    Comprobacion { nombre: "config".into(), ok, detalle }
}

/// SG-77: FALLAS de configuración de todas las fichas (los avisos no tumban el doctor).
pub(crate) fn comprobar_fichas() -> Comprobacion {
    let Ok(registro) = crate::ficha::Registro::leer() else { return Comprobacion { nombre: "fichas".into(), ok: true, detalle: "sin registro legible".into() } };
    let area = crate::contexto::area_por_defecto().unwrap_or_default();
    // V185: `ignores_de` releía y parseaba config.toml dos veces por ficha; aquí una sola vez.
    let taller = crate::config::ajustes().ok().and_then(|a| crate::taller::leer(&a).ok());
    let (mut fallos, mut avisos) = (0usize, 0usize);
    for f in registro.proyectos.iter().filter(|f| f.estado.as_deref().is_none_or(|e| e == "activo")) {
        let raiz = raiz_ficha(&area, f);
        let ignores = taller.as_ref().map(|t| t.ignores(&f.id)).unwrap_or_default();
        for (cat, _) in hallazgos_config(Some(f), &raiz, &ignores) { if cat.ends_with("FALLA") { fallos += 1 } else { avisos += 1 } }
    }
    Comprobacion { nombre: "fichas".into(), ok: fallos == 0, detalle: format!("{} fichas: {fallos} fallos, {avisos} avisos (ver sentinela problemas --todos)", registro.proyectos.len()) }
}

/// SG-184: WIP de código `>= 2 h` y ramas/worktrees `>= 12 h` en los proyectos del área.
pub(crate) fn comprobar_huerfanos() -> Comprobacion {
    let area = crate::contexto::area_por_defecto().unwrap_or_default();
    let raices = sentinela_base::salud::problemas::raices_de_proyectos(&area);
    let proyectos = sentinela_base::salud::problemas::resumen_todos(&raices, std::time::SystemTime::now());
    let total: usize = proyectos.iter().map(|p| p.hallazgos.len()).sum();
    let detalle = if total == 0 {
        format!("{} proyectos sin WIP >= 2 h ni ramas/worktrees >= 12 h", raices.len())
    } else {
        format!("aviso: {total} hallazgos en {} proyectos (ver sentinela problemas --todos)", proyectos.len())
    };
    Comprobacion { nombre: "huerfanos".into(), ok: true, detalle }
}

/// SG-77: `R:` montado sin RAM para usarlo es un aviso, no un fallo del taller.
/// SG-226: sin montar también es aviso, pero con el motivo (`[local_ram]` inactivo, RAM bajo
/// guarda o falta `ram up`): `doctor` no debe dar un OK seco cuando `R:` lleva días fuera.
pub(crate) fn comprobar_ram_local() -> Comprobacion {
    let aviso = |d: String| Comprobacion { nombre: "ram-r".into(), ok: true, detalle: d };
    let Ok(ajustes) = crate::config::ajustes() else { return aviso("aviso: sin config para mirar R:".into()) };
    let Ok(taller) = crate::taller::leer(&ajustes) else { return aviso("aviso: sin taller para mirar R:".into()) };
    let cfg = &taller.local_ram;
    if !crate::ram::sesion_activa(cfg) {
        return aviso(format!("aviso: R: no montado ({})", motivo_ram_inactiva(cfg.activo, crate::ram::ram_libre_gb(), cfg.min_libre_gb)));
    }
    match crate::ram::ram_libre_gb() {
        Some(gb) if gb >= 4.0 => aviso(format!("R: montado, {gb} GB libres")),
        Some(gb) => aviso(format!("aviso: R: montado con solo {gb} GB libres (<4 GB no compila en RAM; desmonta o libera memoria)")),
        None => aviso("R: montado (RAM no medida)".into()),
    }
}

/// SG-226: por qué `R:` no está montado, con lo que exige `ram up` (`min_libre_gb` de RAM).
fn motivo_ram_inactiva(activo: bool, libre_gb: Option<f64>, min_libre_gb: u64) -> String {
    let mut partes = Vec::new();
    if !activo { partes.push("[local_ram] activo=false".to_owned()); }
    if let Some(gb) = libre_gb.filter(|g| *g < min_libre_gb as f64) {
        partes.push(format!("RAM libre {gb:.1} GB < guarda {min_libre_gb} GB"));
    }
    if partes.is_empty() { return "montar con `sentinela ram up`".to_owned(); }
    partes.join("; ")
}

/// SG-147: un tunel registrado con PID muerto o sin su puerto local es una deriva que
/// `status` ve pero `doctor` no debe callar. Solo mira estados presentes: un proyecto
/// parado sin estado no es un fallo.
/// SG-226: con el PID muerto es aviso con motivo (suele ser el estado viejo de un proyecto
/// parado; se limpia con `stop`); un proceso vivo que no escucha sí tumba el `doctor`.
pub(crate) fn comprobar_tuneles(host: &str) -> Comprobacion {
    let Ok(registro) = crate::ficha::Registro::leer() else {
        return Comprobacion { nombre: "tuneles".into(), ok: true, detalle: "sin registro legible".into() };
    };
    let vivos = crate::procesos::ssh_vivos();
    let mut revisados = 0usize;
    let (mut caidos, mut rotos): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    for f in registro.proyectos.iter().filter(|f| f.estado.as_deref().is_none_or(|e| e == "activo")) {
        let pares = pares_tunel_activos(f, &vivos, host);
        if pares.is_empty() { continue; }
        let locales: Vec<u16> = pares.iter().map(|(l, _)| *l).collect();
        // El túnel permanente (`--solo-tunel`) manda si existe; el estado del `up` puede
        // quedar con el PID viejo cuando el reparo rearma solo el túnel.
        let estado = if let Some(t) = crate::sistema::estado::leer_tunel(&f.id) {
            Some((t.pid, t.pares.iter().map(|(l, _)| *l).collect::<Vec<u16>>()))
        } else {
            crate::sistema::estado::leer(&f.id).and_then(|e| e.tunel_pid.map(|pid| (pid, locales)))
        };
        let Some((pid, puertos)) = estado else { continue; };
        revisados += 1;
        let vivo = crate::sistema::tunel::vivo(pid);
        let Some(motivo) = tunel_caido_motivo(pid, &puertos, vivo, crate::sistema::tunel::puerto_escucha) else { continue; };
        let texto = format!("{}: {motivo}", f.id);
        if vivo { rotos.push(texto); } else { caidos.push(texto); }
    }
    let (ok, detalle) = veredicto_tuneles(revisados, &rotos, &caidos);
    Comprobacion { nombre: "tuneles".into(), ok, detalle }
}

/// SG-226: veredicto de `tuneles` a partir de lo revisado. Un proceso vivo que no escucha
/// es fallo; uno muerto es aviso (estado viejo de un proyecto parado).
fn veredicto_tuneles(revisados: usize, rotos: &[String], caidos: &[String]) -> (bool, String) {
    if !rotos.is_empty() {
        return (false, format!("túnel vivo sin escuchar: {} (repara: sentinela status <id> --reparar o sentinela up <id> --solo-tunel)", rotos.join("; ")));
    }
    if !caidos.is_empty() {
        return (true, format!("aviso: túnel caído: {} (repara: si el proyecto está parado, sentinela stop <id>; si no, sentinela status <id> --reparar o sentinela up <id> --solo-tunel)", caidos.join("; ")));
    }
    if revisados == 0 { return (true, "sin túneles registrados".to_owned()); }
    (true, format!("{revisados} túneles vivos"))
}

/// SG-186: sesiones Mutagen detenidas porque su raíz local ya no existe (basura demostrable).
pub(crate) fn comprobar_mutagen_sesiones() -> Comprobacion {
    if cfg!(not(target_os = "windows")) {
        return Comprobacion { nombre: "mutagen_sesiones".into(), ok: true, detalle: "solo se revisan en el portátil".into() };
    }
    let bin = crate::mutagen::binario();
    let salida = std::process::Command::new(&bin)
        .args(["sync", "list", "--template", "{{json .}}"])
        .output();
    let Ok(salida) = salida else {
        return Comprobacion { nombre: "mutagen_sesiones".into(), ok: true, detalle: format!("no se pudo ejecutar {bin}") };
    };
    if !salida.status.success() {
        return Comprobacion { nombre: "mutagen_sesiones".into(), ok: true, detalle: "mutagen sync list falló".into() };
    }
    let detenidas = crate::mutagen::sesiones_detenidas_de_salida(&String::from_utf8_lossy(&salida.stdout));
    let detalle = if detenidas.is_empty() {
        "sin sesiones detenidas por raíz borrada".to_owned()
    } else {
        let nombres: Vec<&str> = detenidas.iter().map(|d| d.nombre.as_str()).collect();
        format!("{} sesiones detenidas por raíz borrada: {} (terminar con mutagen sync terminate)", detenidas.len(), nombres.join(", "))
    };
    Comprobacion { nombre: "mutagen_sesiones".into(), ok: true, detalle }
}

/// SG-186: el doctor juzga el túnel por el modo activo, igual que `status` y `puertos`.
fn pares_tunel_activos(ficha: &crate::ficha::Ficha, vivos: &[crate::procesos::Proceso], host: &str) -> Vec<(u16, u16)> {
    ficha.pares_tunel(modo_activo(ficha, vivos, host))
}

/// Motivo por el que un túnel registrado no está sano; `None` si PID y puertos responden.
fn tunel_caido_motivo(pid: u32, puertos: &[u16], vivo: bool, escucha: impl Fn(u16) -> bool) -> Option<String> {
    if !vivo { return Some(format!("pid {pid} muerto")); }
    if let Some(p) = puertos.iter().find(|p| !escucha(**p)) {
        return Some(format!("pid {pid} sin escuchar en {p}"));
    }
    None
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn sg147_tunel_caido_por_pid_o_puerto() {
        assert_eq!(super::tunel_caido_motivo(10, &[3184], false, |_| true), Some("pid 10 muerto".to_owned()));
        assert_eq!(super::tunel_caido_motivo(10, &[3184], true, |p| p == 3184), None);
        assert_eq!(super::tunel_caido_motivo(10, &[3184], true, |_| false), Some("pid 10 sin escuchar en 3184".to_owned()));
    }

    #[test]
    fn sg186_doctor_tuneles_usa_modo_activo() {
        let ficha: crate::ficha::Ficha = serde_json::from_str(r#"{"id":"WANDORI-OS","modo":"build","puertos":[3104,3177],"puertosLocales":[13104,15177],"puertosRemotos":[3104,3177],"build":{"puertos":[3104],"puertosLocales":[13104]}}"#).expect("ficha WANDORI-OS");
        let p = crate::procesos::Proceso {
            pid: 24580,
            imagen: "ssh.exe".into(),
            orden: "ssh -N -L 127.0.0.1:13104:127.0.0.1:3104 -L 127.0.0.1:15177:127.0.0.1:3177 dev66".into(),
        };
        let con_dev = super::pares_tunel_activos(&ficha, &[p], "dev66");
        assert_eq!(con_dev, vec![(13104, 3104), (15177, 3177)]);
        let sin_dev = super::pares_tunel_activos(&ficha, &[], "dev66");
        assert_eq!(sin_dev, vec![(13104, 3104)]);
    }

    #[test]
    fn sg226_ram_inactiva_da_motivo() {
        assert_eq!(super::motivo_ram_inactiva(false, Some(1.8), 5), "[local_ram] activo=false; RAM libre 1.8 GB < guarda 5 GB");
        assert_eq!(super::motivo_ram_inactiva(true, Some(1.8), 5), "RAM libre 1.8 GB < guarda 5 GB");
        assert_eq!(super::motivo_ram_inactiva(true, Some(7.2), 5), "montar con `sentinela ram up`");
        assert_eq!(super::motivo_ram_inactiva(true, None, 5), "montar con `sentinela ram up`");
    }

    #[test]
    fn sg226_tunel_muerto_es_aviso_y_vivo_sin_escuchar_falla() {
        let muerto = vec!["Glory-Laminal: pid 26400 muerto".to_owned()];
        let (ok, d) = super::veredicto_tuneles(1, &[], &muerto);
        assert!(ok, "pid muerto no debe tumbar doctor: {d}");
        assert!(d.starts_with("aviso: túnel caído: Glory-Laminal: pid 26400 muerto"), "{d}");
        assert!(d.contains("sentinela stop <id>"), "{d}");
        let roto = vec!["X: pid 10 sin escuchar en 3184".to_owned()];
        let (ok, d) = super::veredicto_tuneles(1, &roto, &[]);
        assert!(!ok, "proceso vivo que no escucha sí falla: {d}");
        assert!(d.contains("túnel vivo sin escuchar: X: pid 10 sin escuchar en 3184"), "{d}");
        let (ok, d) = super::veredicto_tuneles(2, &roto, &muerto);
        assert!(!ok, "{d}");
        assert!(d.contains("X: pid 10"), "{d}");
        assert_eq!(super::veredicto_tuneles(0, &[], &[]), (true, "sin túneles registrados".to_owned()));
        assert_eq!(super::veredicto_tuneles(2, &[], &[]), (true, "2 túneles vivos".to_owned()));
    }
}
