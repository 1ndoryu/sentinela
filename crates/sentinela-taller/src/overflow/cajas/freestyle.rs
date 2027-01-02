//! Despertar de la VM de Freestyle: `vm start` y sondeo con causa visible (SG-107, V149, V209).

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use crate::taller::TrabajadorOverflow;

use super::{comando_freestyle, resolver_bin_freestyle, resumen_salida, salida_con_timeout, BinFreestyle};

/// Techo por invocación de la CLI (`vm start`, `vm get`, `vm update`).
pub(super) const FREESTYLE_CMD_S: u64 = 30;
/// V209: ventana de sondeo (antes 60 s): el arranque lento o el `pause` diferido del despacho anterior llegan tarde.
pub(super) const FREESTYLE_DESPIERTE_S: u64 = 120;
/// V209: `vm start` extra si la VM sigue en `paused`/`stopped`, y margen mínimo entre intentos.
const REINTENTOS_START: u32 = 2;
const REINTENTO_S: u64 = 15;

pub(super) fn despertar(w: &TrabajadorOverflow, env: &BTreeMap<String, String>) -> anyhow::Result<()> {
    despertar_con(w, env, &resolver_bin_freestyle(), FREESTYLE_CMD_S, FREESTYLE_DESPIERTE_S, REINTENTO_S)
}

/// V209: además del sondeo, reintenta `vm start` cuando la VM sigue dormida: cubre el `vm pause`
/// diferido del despacho anterior (10 s) y el `start` que la CLI cortó a mitad de camino.
pub(super) fn despertar_con(w: &TrabajadorOverflow, env: &BTreeMap<String, String>, bin: &BinFreestyle, cmd_s: u64, despierta_s: u64, reintento_s: u64) -> anyhow::Result<()> {
    let limite = Instant::now() + Duration::from_secs(despierta_s);
    let mut resumen_start = String::new();
    let mut intentos = 0u32;
    let mut ultimo_intento: Option<Instant> = None;
    let mut ultimo_estado: Option<String> = None;
    let mut ultimo_get = String::from("sin sondeo");
    loop {
        if Instant::now() >= limite { break; }
        let dormida = matches!(ultimo_estado.as_deref(), Some(e) if e.eq_ignore_ascii_case("paused") || e.eq_ignore_ascii_case("stopped"));
        let toca_start = intentos == 0
            || (intentos <= REINTENTOS_START && dormida && ultimo_intento.is_some_and(|t| t.elapsed() >= Duration::from_secs(reintento_s)));
        if toca_start {
            let restante = limite.saturating_duration_since(Instant::now()).as_secs().max(1);
            let mut cmd = comando_freestyle(bin, env);
            cmd.args(["vm", "start", &w.maquina]);
            let salida_start = salida_con_timeout(&mut cmd, restante.min(cmd_s), "freestyle vm start");
            resumen_start = resumen_salida(&salida_start);
            eprintln!("[freestyle {}] vm start -> {resumen_start}", w.id);
            intentos += 1;
            ultimo_intento = Some(Instant::now());
        }
        if Instant::now() >= limite { break; }
        let restante = limite.saturating_duration_since(Instant::now()).as_secs().max(1);
        let mut cmd = comando_freestyle(bin, env);
        cmd.args(["--output", "json", "vm", "get", &w.maquina]);
        let out = salida_con_timeout(&mut cmd, restante.min(cmd_s), "freestyle vm get");
        ultimo_get = resumen_salida(&out);
        let estado = out.ok().and_then(|o| estado_freestyle(&String::from_utf8_lossy(&o.stdout)));
        if let Some(e) = estado {
            let marcha = e.eq_ignore_ascii_case("running");
            ultimo_estado = Some(e);
            if marcha {
                let restante = limite.saturating_duration_since(Instant::now()).as_secs().max(1);
                actualizar_inactividad(w, env, bin, cmd_s, restante);
                return Ok(());
            }
        }
        std::thread::sleep(Duration::from_secs(2));
    }
    anyhow::bail!("freestyle {} no llegó a running (start: {resumen_start}; último estado: {}; último get: {ultimo_get}; intentos start: {intentos})", w.maquina, ultimo_estado.as_deref().unwrap_or("ninguno"))
}

/// V149: fija el timeout de inactividad de la VM ya en marcha; si vence, el build sigue.
fn actualizar_inactividad(w: &TrabajadorOverflow, env: &BTreeMap<String, String>, bin: &BinFreestyle, cmd_s: u64, restante_s: u64) {
    let mut cmd = comando_freestyle(bin, env);
    cmd.args(["vm", "update", &w.maquina, "--idle-timeout-seconds", "120"]);
    let salida = salida_con_timeout(&mut cmd, restante_s.clamp(1, cmd_s.max(1)), "freestyle vm update");
    eprintln!("[freestyle {}] vm update -> {}", w.id, resumen_salida(&salida));
}

/// SG-107: estado de `vm get --output json` (claves `state`/`status`; texto como respaldo).
pub(super) fn estado_freestyle(salida: &str) -> Option<String> {
    for clave in ["\"state\"", "\"status\""] {
        if let Some(v) = valor_de_clave(salida, clave) { return Some(v); }
    }
    let bajo = salida.to_ascii_lowercase();
    ["running", "paused", "suspended", "stopped"].into_iter().find(|e| bajo.contains(e)).map(str::to_owned)
}

/// SG-107: valor entrecomillado de una clave JSON simple (`"state": "..."`).
fn valor_de_clave(salida: &str, clave: &str) -> Option<String> {
    let resto = &salida[salida.find(clave)? + clave.len()..];
    let dos = resto.find(':')?;
    resto[dos + 1..].trim().strip_prefix('"')?.split('"').next().map(str::to_owned)
}

#[cfg(test)]
mod pruebas {
    use super::estado_freestyle;

    #[test]
    fn sg107_parsea_estado_de_vm_get() {
        assert_eq!(estado_freestyle("{\"state\":\"running\",\"id\":\"overflow-1\"}").as_deref(), Some("running"));
        assert_eq!(estado_freestyle("{\"status\":\"Paused\"}").as_deref(), Some("Paused"));
        assert_eq!(estado_freestyle("{\"name\":\"x\", \"state\": \"suspended\"}").as_deref(), Some("suspended"));
        assert_eq!(estado_freestyle("VM is running now").as_deref(), Some("running"));
        assert_eq!(estado_freestyle("sin datos"), None);
        assert_eq!(estado_freestyle(""), None);
    }

    #[cfg(unix)]
    fn corre_freestyle_falso(nombre: &str, cuerpo: &str, cmd_s: u64, despierta_s: u64) -> (anyhow::Result<()>, String) {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("sentinela-v209-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let log = dir.join("llamadas.log");
        let ruta = dir.join("freestyle-falso.sh");
        std::fs::write(&ruta, format!("#!/bin/sh\n{}\n", cuerpo.replace("@LOG@", &log.display().to_string()))).expect("fake");
        std::fs::set_permissions(&ruta, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        let w = crate::taller::TrabajadorOverflow { id: "freestyle-1".into(), tipo: "freestyle".into(), maquina: "overflow-1".into(), ..Default::default() };
        let res = super::despertar_con(&w, &std::collections::BTreeMap::new(), &super::BinFreestyle::Ruta(ruta), cmd_s, despierta_s, 1);
        let llamadas = std::fs::read_to_string(&log).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&dir);
        (res, llamadas)
    }

    #[cfg(unix)]
    #[test]
    fn v149_sin_running_no_se_llama_vm_update() {
        let cuerpo = "echo \"$*\" >> \"@LOG@\"\nif [ \"$1 $2\" = \"vm start\" ]; then exec sleep 3; fi\nif [ \"$3 $4\" = \"vm get\" ]; then echo '{\"state\":\"starting\"}'; fi\nexit 0";
        let (res, log) = corre_freestyle_falso("sin-running", cuerpo, 1, 3);
        assert!(res.is_err(), "sin running debe fallar: {res:?}");
        assert!(log.contains("vm start") && log.contains("vm get"), "{log}");
        assert!(!log.contains("vm update"), "update no corre antes de running: {log}");
    }

    #[cfg(unix)]
    #[test]
    fn v149_update_corre_con_la_vm_en_running() {
        let cuerpo = "echo \"$*\" >> \"@LOG@\"\nif [ \"$3 $4\" = \"vm get\" ]; then echo '{\"state\":\"running\"}'; fi\nexit 0";
        let (res, log) = corre_freestyle_falso("running", cuerpo, 1, 5);
        assert!(res.is_ok(), "{res:?}");
        let get = log.find("vm get").expect("get en el log");
        let upd = log.find("vm update").expect("update tras running");
        assert!(get < upd, "update después de ver running: {log}");
    }

    #[cfg(unix)]
    #[test]
    fn v209_reintenta_start_si_la_vm_sigue_paused() {
        let cuerpo = "echo \"$*\" >> \"@LOG@\"\nif [ \"$1 $2\" = \"vm start\" ]; then n=$(grep -c 'vm start' \"@LOG@\"); if [ \"$n\" -ge 2 ]; then echo 'State: running'; fi; exit 0; fi\nif [ \"$3 $4\" = \"vm get\" ]; then n=$(grep -c 'vm start' \"@LOG@\"); if [ \"$n\" -ge 2 ]; then echo '{\"state\":\"running\"}'; else echo '{\"state\":\"paused\"}'; fi; fi\nexit 0";
        let (res, log) = corre_freestyle_falso("reintenta-paused", cuerpo, 1, 12);
        assert!(res.is_ok(), "el reintento debe despertar la VM: {res:?}");
        assert!(log.matches("vm start").count() >= 2, "debe reintentar vm start: {log}");
        assert!(log.contains("vm update"), "update tras running: {log}");
    }

    #[cfg(unix)]
    #[test]
    fn v209_start_lento_con_starting_no_reintenta() {
        let cuerpo = "echo \"$*\" >> \"@LOG@\"\nif [ \"$1 $2\" = \"vm start\" ]; then exec sleep 2; fi\nif [ \"$3 $4\" = \"vm get\" ]; then n=$(grep -c 'vm get' \"@LOG@\"); if [ \"$n\" -ge 3 ]; then echo '{\"state\":\"running\"}'; else echo '{\"state\":\"starting\"}'; fi; fi\nexit 0";
        let (res, log) = corre_freestyle_falso("starting-lento", cuerpo, 1, 12);
        assert!(res.is_ok(), "{res:?}");
        assert_eq!(log.matches("vm start").count(), 1, "con starting no se repite el start: {log}");
    }
}
