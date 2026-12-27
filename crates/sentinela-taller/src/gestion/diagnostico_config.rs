//! SG-77: validador de configuraciones (FALLA/AVISO) de fichas y árboles de proyecto.
//! Vive fuera de `diagnostico.rs` para que ese archivo no crezca sin límite (regla archivo-enorme).

use super::diagnostico::Comprobacion;
use sentinela_base::salud::problemas::{hallazgos_config, ignores_de, raiz_ficha};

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
    let (mut fallos, mut avisos) = (0usize, 0usize);
    for f in registro.proyectos.iter().filter(|f| f.estado.as_deref().is_none_or(|e| e == "activo")) {
        let raiz = raiz_ficha(&area, f);
        for (cat, _) in hallazgos_config(Some(f), &raiz, &ignores_de(&f.id)) { if cat.ends_with("FALLA") { fallos += 1 } else { avisos += 1 } }
    }
    Comprobacion { nombre: "fichas".into(), ok: fallos == 0, detalle: format!("{} fichas: {fallos} fallos, {avisos} avisos (ver sentinela problemas)", registro.proyectos.len()) }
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
pub(crate) fn comprobar_ram_local() -> Comprobacion {
    let aviso = |d: String| Comprobacion { nombre: "ram-r".into(), ok: true, detalle: d };
    let Ok(ajustes) = crate::config::ajustes() else { return aviso("sin config para mirar R:".into()) };
    let Ok(taller) = crate::taller::leer(&ajustes) else { return aviso("sin taller para mirar R:".into()) };
    if !crate::ram::sesion_activa(&taller.local_ram) { return aviso("R: no montado".into()); }
    match crate::ram::ram_libre_gb() {
        Some(gb) if gb >= 4.0 => aviso(format!("R: montado, {gb} GB libres")),
        Some(gb) => aviso(format!("aviso: R: montado con solo {gb} GB libres (<4 GB no compila en RAM; desmonta o libera memoria)")),
        None => aviso("R: montado (RAM no medida)".into()),
    }
}

/// SG-147: un tunel registrado con PID muerto o sin su puerto local es una deriva que
/// `status` ve pero `doctor` no debe callar. Solo mira estados presentes: un proyecto
/// parado sin estado no es un fallo.
pub(crate) fn comprobar_tuneles() -> Comprobacion {
    let Ok(registro) = crate::ficha::Registro::leer() else {
        return Comprobacion { nombre: "tuneles".into(), ok: true, detalle: "sin registro legible".into() };
    };
    let mut revisados = 0usize;
    let mut caidos: Vec<String> = Vec::new();
    for f in registro.proyectos.iter().filter(|f| f.estado.as_deref().is_none_or(|e| e == "activo")) {
        let pares = f.pares_tunel(f.modo_efectivo(None));
        if pares.is_empty() { continue; }
        let locales: Vec<u16> = pares.iter().map(|(l, _)| *l).collect();
        // El túnel permanente (`--solo-tunel`) manda si existe; el estado del `up` puede
        // quedar con el PID viejo cuando el reparo rearma solo el túnel.
        let estado = if let Some(t) = crate::sistema::estado::leer_tunel(&f.id) {
            Some((t.pid, t.pares.iter().map(|(l, _)| *l).collect::<Vec<u16>>()))
        } else {
            crate::sistema::estado::leer(&f.id).and_then(|e| e.tunel_pid.map(|pid| (pid, locales)))
        };
        if let Some((pid, puertos)) = estado {
            revisados += 1;
            if let Some(motivo) = tunel_caido_motivo(pid, &puertos, crate::sistema::tunel::vivo(pid), crate::sistema::tunel::puerto_escucha) {
                caidos.push(format!("{}: {motivo}", f.id));
            }
        }
    }
    let (ok, detalle) = if caidos.is_empty() {
        (true, if revisados == 0 { "sin túneles registrados".to_owned() } else { format!("{revisados} túneles vivos") })
    } else {
        (false, format!("túnel caído: {} (repara: sentinela status <id> --reparar o sentinela up <id> --solo-tunel)", caidos.join("; ")))
    };
    Comprobacion { nombre: "tuneles".into(), ok, detalle }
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
}
