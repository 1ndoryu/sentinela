//! Gestión directa del pool de Colab desde la CLI (`colab up|status|stop|limpiar`): las sesiones
//! salen de la config (`[[overflow.trabajadores]]`, SG-71 REV-13) y este archivo vive fuera de
//! `colab.rs` para que el trabajador de overflow no crezca sin límite (regla `archivo-enorme`).

use std::process::Command;

use crate::cita::cita;
use crate::sistema::transporte;
use crate::taller::TrabajadorOverflow;

use super::colab::{ENV_COLAB, SESION_DEFECTO};

/// Sesiones del pool declaradas en la config (`[[overflow.trabajadores]]` con tipo `colab` y
/// `maquina` no vacía), sin duplicados (SG-71 REV-13). Vacío = el llamante decide el fallback.
pub fn sesiones_desde(trabajadores: &[TrabajadorOverflow]) -> Vec<String> {
    let mut sesiones: Vec<String> = Vec::new();
    for w in trabajadores.iter().filter(|w| es_colab(w) && !w.maquina.is_empty()) {
        if !sesiones.contains(&w.maquina) { sesiones.push(w.maquina.clone()); }
    }
    sesiones
}


/// SG-207: ids de los trabajadores Colab (CPU) dentro del tope `max_activas` de la cuenta: los
/// primeros por prioridad (`colab-1`, `colab-2` con el tope real de 2). `0` = sin tope. Los
/// trabajadores fuera del tope no se enrutan solos: el pool cae a `freestyle-1`/`instabox-1`.
pub fn colab_en_tope(trabajadores: &[TrabajadorOverflow], max_activas: u64) -> Vec<String> {
    let mut colab: Vec<&TrabajadorOverflow> = trabajadores.iter().filter(|w| w.tipo == "colab").collect();
    colab.sort_by_key(|w| w.prioridad);
    if max_activas > 0 { colab.truncate(max_activas as usize); }
    colab.iter().map(|w| w.id.clone()).collect()
}

/// SG-207: sesiones Colab (CPU) que el tope espera vivas (`colab-1`..`colab-2` → `taller-cpu`,
/// `taller-cpu-2`), más las GPU declaradas (su slot es aparte); `doctor` compara contra estas y
/// no contra las 6 CPU declaradas.
pub fn sesiones_en_tope(trabajadores: &[TrabajadorOverflow], max_activas: u64) -> Vec<String> {
    let ids = colab_en_tope(trabajadores, max_activas);
    let en_orden = ids.iter().filter_map(|id| trabajadores.iter().find(|w| &w.id == id));
    let mut sesiones: Vec<String> = Vec::new();
    for w in en_orden.chain(trabajadores.iter().filter(|w| w.tipo == "colab-gpu")) {
        if !w.maquina.is_empty() && !sesiones.contains(&w.maquina) { sesiones.push(w.maquina.clone()); }
    }
    sesiones
}

/// SG-131: nombres de sesion Colab vivas segun `colab sessions` en dev66; `None` si la consulta
/// falla (sin lista no se bloquea a nadie: se sigue como hasta ahora, sin sesgo a ciegas).
pub fn nombres_sesiones_vivas(ajustes: &crate::config::Ajustes) -> Option<Vec<String>> {
    let orden = format!("bash -lc {}", cita(&format!("{ENV_COLAB}; colab sessions 2>/dev/null")));
    let salida = transporte::correr(&ajustes.host, &orden, &[], ajustes).ok()?;
    Some(extraer_nombres_sesiones(&salida.stdout))
}

/// SG-164: sesiones GPU vivas segun `colab sessions`; `None` si no se pudo consultar.
fn sesiones_gpu_vivas(ajustes: &crate::config::Ajustes) -> Option<Vec<String>> {
    let orden = format!("bash -lc {}", cita(&format!("{ENV_COLAB}; colab sessions 2>/dev/null")));
    let salida = transporte::correr(&ajustes.host, &orden, &[], ajustes).ok()?;
    Some(extraer_sesiones_gpu(&salida.stdout))
}

fn extraer_sesiones_gpu(texto: &str) -> Vec<String> {
    let mut salida: Vec<String> = Vec::new();
    for linea in texto.lines() {
        let t = linea.trim();
        let Some(resto) = t.strip_prefix('[') else { continue };
        let Some((nombre, resto)) = resto.split_once(']') else { continue };
        let nombre = nombre.trim();
        if nombre.is_empty() || nombre.eq_ignore_ascii_case("colab") { continue; }
        let baja = resto.to_ascii_lowercase();
        let es_gpu = baja.contains("hardware: t4") || baja.contains("hardware: gpu") || baja.contains("variant: gpu");
        if es_gpu && !salida.iter().any(|n| n == nombre) { salida.push(nombre.to_owned()); }
    }
    salida
}

/// SG-164: una sesion GPU viva que no es de las configuradas ocupa el unico slot GPU.
fn gpu_ocupada_por_ajena(gpus: &[String], configuradas: &[TrabajadorOverflow]) -> Option<String> {
    gpus.iter().find(|n| !configuradas.iter().any(|w| w.gpu.is_some() && w.maquina == **n)).cloned()
}

/// SG-131: extrae los nombres `[sesion]` de `colab sessions` (ignora los avisos `[colab]`).
pub fn extraer_nombres_sesiones(texto: &str) -> Vec<String> {
    let mut salida: Vec<String> = Vec::new();
    for linea in texto.lines() {
        let t = linea.trim();
        let Some(resto) = t.strip_prefix('[') else { continue };
        let Some((nombre, _)) = resto.split_once(']') else { continue };
        let nombre = nombre.trim();
        if !nombre.is_empty() && !nombre.eq_ignore_ascii_case("colab") && !salida.iter().any(|n| n == nombre) {
            salida.push(nombre.to_owned());
        }
    }
    salida
}

/// COLABGLIBC: marca con la que la sonda de glibc de una sesión viaja en la salida de `colab up`.
const MARCA_GLIBC: &str = "__SENTINELA_GLIBC_VM__=";

/// COLABGLIBC: sonda de la glibc de una sesión Colab viva (`ldd --version` dentro de la VM).
pub(super) fn sonda_glibc(sesion: &str) -> String {
    format!(
        "echo \"{MARCA_GLIBC}{sesion} $(printf \"!bash -lc 'ldd --version 2>/dev/null | head -1'\\n\" | timeout 40 colab exec -s {} --timeout 0 2>/dev/null | tail -1)\"",
        cita(sesion),
    )
}

/// COLABGLIBC: pares (sesión, glibc) que dejó la sonda en la salida de `colab up` o de un sondeo.
pub(super) fn glibcs_de_salida(texto: &str) -> Vec<(String, (u32, u32))> {
    let mut out = Vec::new();
    for linea in texto.lines() {
        let Some(resto) = linea.trim().strip_prefix(MARCA_GLIBC) else { continue };
        let Some((sesion, version)) = resto.trim().split_once(' ') else { continue };
        if let Some(v) = crate::comandos::version_glibc(version) { out.push((sesion.to_owned(), v)); }
    }
    out
}

/// COLABGLIBC: deja en `overflow.log` la glibc que reportó la sonda de `colab up`.
fn registrar_glibc_sonda(cola: &str) {
    for (sesion, (a, b)) in glibcs_de_salida(cola) {
        super::estado::registrar_glibc(&sesion, "-", &format!("{a}.{b}"));
    }
}

/// COLABGLIBC: glibc de la VM para la puerta del precompilar frío: la última medida en
/// `overflow.log` o, si no hay ninguna, una sonda en vivo a la primera sesión Colab viva (y queda
/// registrada). `None` = no se pudo medir; la puerta deniega y el `up` lo avisa.
pub fn glibc_vm_ahora(ajustes: &crate::config::Ajustes) -> Option<(u32, u32)> {
    if let Some(v) = super::estado::ultima_glibc_vm() { return Some(v); }
    let vivas = nombres_sesiones_vivas(ajustes)?;
    let orden = format!("bash -lc {}", cita(&format!("{ENV_COLAB}; {}", sonda_glibc(vivas.first()?))));
    let salida = transporte::correr(&ajustes.host, &orden, &[], ajustes).ok()?;
    let medido = glibcs_de_salida(&salida.stdout).into_iter().next()?;
    super::estado::registrar_glibc(&medido.0, "-", &format!("{}.{}", medido.1.0, medido.1.1));
    Some(medido.1)
}

/// SG-131: ¿la sesion del trabajador esta viva? Sin lista fiable (`None`) o sin maquina declarada
/// se da por buena; a un trabajador de caja nunca se le aplica el filtro de sesiones.
pub fn sesion_viva_ok(w: &TrabajadorOverflow, vivas: &Option<Vec<String>>) -> bool {
    if !es_colab(w) || w.maquina.is_empty() { return true; }
    match vivas { None => true, Some(lista) => lista.iter().any(|n| n == &w.maquina) }
}


/// SG-230: saldo mínimo en CU para reponer una sesión Colab caída sin intervención.
const SALDO_MIN_REPONER: f64 = 100.0;

/// SG-230: sesiones del tope que no están vivas y se pueden reponer sin pasar de `max_activas`
/// sesiones Colab CPU vivas (cuenta las vivas de cualquier `colab`, no solo las del tope).
pub fn sesiones_a_reponer(trabajadores: &[TrabajadorOverflow], en_tope: &[String], vivas: &[String], max_activas: u64) -> Vec<String> {
    let vivas_cpu = trabajadores.iter().filter(|w| w.tipo == "colab" && !w.maquina.is_empty() && vivas.iter().any(|v| v == &w.maquina)).count() as u64;
    let mut faltan: Vec<String> = Vec::new();
    for id in en_tope {
        let Some(w) = trabajadores.iter().find(|w| &w.id == id) else { continue };
        if w.maquina.is_empty() || vivas.iter().any(|v| v == &w.maquina) { continue; }
        if max_activas > 0 && vivas_cpu + faltan.len() as u64 + 1 > max_activas { break; }
        faltan.push(w.maquina.clone());
    }
    faltan
}

/// SG-230: saldo Colab en CU desde la caché de créditos (`colab-1`: «160.58 CU (~618h, …)»).
pub fn saldo_colab_cache() -> Option<f64> {
    let cache = super::creditos::leer_cache();
    parsear_saldo_cu(&cache.get("colab-1")?.1)
}

pub(super) fn parsear_saldo_cu(resumen: &str) -> Option<f64> {
    resumen.split(" CU").next()?.trim().parse::<f64>().ok()
}

/// SG-230: solo se repone con sesiones faltantes y saldo conocido por encima del umbral.
pub(super) fn debe_reponer(saldo: Option<f64>, faltan: &[String]) -> bool {
    !faltan.is_empty() && saldo.is_some_and(|s| s >= SALDO_MIN_REPONER)
}

/// SG-230: repone las sesiones del tope que no estén vivas (bajo el mismo candado que `colab up`)
/// si el saldo alcanza; devuelve la lista de vivas releída para seguir el despacho con ella.
pub fn reponer_faltantes(ajustes: &crate::config::Ajustes, overflow: &crate::taller::OverflowCfg, vivas: Option<Vec<String>>) -> Option<Vec<String>> {
    let vivas = vivas?;
    let en_tope = colab_en_tope(&overflow.trabajadores, overflow.max_activas);
    let faltan = sesiones_a_reponer(&overflow.trabajadores, &en_tope, &vivas, overflow.max_activas);
    let saldo = saldo_colab_cache();
    if !debe_reponer(saldo, &faltan) {
        if !faltan.is_empty() {
            eprintln!("sentinela colab: faltan sesiones ({}) y el saldo no alcanza ({:.0} CU mínimo); no repongo", faltan.join(", "), SALDO_MIN_REPONER);
        }
        return Some(vivas);
    }
    let ws: Vec<TrabajadorOverflow> = overflow.trabajadores.iter().filter(|w| faltan.iter().any(|m| m == &w.maquina)).cloned().collect();
    let orden = format!(
        "bash -lc {}",
        cita(&format!(
            "{ENV_COLAB}; mkdir -p \"$HOME/.local/share/sentinela\"; ( if command -v flock >/dev/null 2>&1; then flock 9; fi; {} ) 9>\"$HOME/.local/share/sentinela/colab-crear.lock\"; date +%s > \"$HOME/.local/share/sentinela/colab-actividad.ts\"; colab sessions 2>/dev/null",
            acciones_crear(&ws)
        ))
    );
    eprintln!("[sentinela] colab: repongo sesión(es) {} (saldo {:.2} CU, tope {})", faltan.join(", "), saldo.unwrap_or(0.0), overflow.max_activas);
    match transporte::correr(&ajustes.host, &orden, &[], ajustes) {
        Ok(salida) => {
            let nuevas = extraer_nombres_sesiones(&salida.stdout);
            if nuevas.is_empty() { Some(vivas) } else { Some(nuevas) }
        }
        Err(e) => {
            eprintln!("sentinela colab: no se pudo reponer {} ({}); sigo con las vivas", faltan.join(", "), e);
            Some(vivas)
        }
    }
}

/// SG-230: consulta las sesiones vivas y repone las del tope que falten si el saldo alcanza.
pub fn vivas_o_reponer(ajustes: &crate::config::Ajustes, overflow: &crate::taller::OverflowCfg, gpu: bool) -> Option<Vec<String>> {
    let vivas = nombres_sesiones_vivas(ajustes);
    if gpu { return vivas; }
    reponer_faltantes(ajustes, overflow, vivas)
}

/// SG-131: queda otro trabajador Colab viable (no probado y con sesion viva) para reintentar.
pub fn hay_otro_worker_viable(ws: &[TrabajadorOverflow], probados: &[String], actual: &str, vivas: &Option<Vec<String>>) -> bool {
    ws.iter().any(|w| w.id != actual && !probados.iter().any(|p| p == &w.id) && sesion_viva_ok(w, vivas))
}

/// Sesiones del pool según la config viva; `None` si no se pudo leer (SG-71 REV-13).
fn sesiones_config(ajustes: &crate::config::Ajustes) -> Vec<String> {
    crate::taller::leer(ajustes).map(|t| sesiones_desde(&t.overflow.trabajadores)).unwrap_or_default()
}

/// Trabajadores Colab (CPU o GPU) con sesión declarada.
fn trabajadores_colab(ajustes: &crate::config::Ajustes) -> Vec<TrabajadorOverflow> {
    crate::taller::leer(ajustes).map(|t| t.overflow.trabajadores.into_iter().filter(|w| es_colab(w) && !w.maquina.is_empty()).collect()).unwrap_or_default()
}

fn es_colab(w: &TrabajadorOverflow) -> bool { w.tipo == "colab" || w.tipo == "colab-gpu" }

/// Flags de creación de la sesión: GPU dedicada (`--gpu T4`) o CPU High-RAM (`--high-mem`).
fn crear_flags(w: &TrabajadorOverflow) -> String {
    match w.gpu.as_deref().map(str::trim).filter(|g| !g.is_empty()) {
        Some(g) => format!("--gpu {}", cita(g)),
        None => "--high-mem".to_owned(),
    }
}

fn acciones_crear(trabajadores: &[TrabajadorOverflow]) -> String {
    if trabajadores.is_empty() {
        return format!("(! colab status -s {SESION_DEFECTO} 2>&1 | grep -qiE 'not found|error' || colab new -s {SESION_DEFECTO} --high-mem)");
    }
    trabajadores.iter().map(|w| {
        let s = cita(&w.maquina);
        format!("(! colab status -s {s} 2>&1 | grep -qiE 'not found|error' || colab new -s {s} {})", crear_flags(w))
    }).collect::<Vec<_>>().join("; ")
}

/// `sentinela colab up|status|stop`: gestión directa de las sesiones del pool en `dev66` (SG-71 REV-13).
pub fn ejecutar_cli(accion: &str) -> i32 {
    let Ok(ajustes) = crate::config::ajustes() else {
        eprintln!("sentinela colab: sin config.toml");
        return 2;
    };
    if !transporte::host_permitido(&ajustes.host, &ajustes.host) {
        eprintln!("sentinela colab: host '{}' no permitido", ajustes.host);
        return 2;
    }
    let mut gpu_ocupada = false;
    let orden = match accion {
        "up" => {
            let sesiones = sesiones_config(&ajustes);
            let sesiones = if sesiones.is_empty() { vec![SESION_DEFECTO.to_owned()] } else { sesiones };
            let trabajadores = trabajadores_colab(&ajustes);
            let dueno_gpu = if trabajadores.iter().any(|w| w.gpu.is_some()) {
                sesiones_gpu_vivas(&ajustes).and_then(|gpus| gpu_ocupada_por_ajena(&gpus, &trabajadores))
            } else { None };
            if let Some(dueno) = &dueno_gpu {
                let objetivo = trabajadores.iter().find(|w| w.gpu.is_some()).map(|w| w.maquina.as_str()).unwrap_or("taller-gpu");
                eprintln!("sentinela colab up: slot GPU ocupado por '{dueno}' (Hardware: T4); no se crea '{objetivo}'");
                gpu_ocupada = true;
            }
            let trabajadores_crear: Vec<TrabajadorOverflow> = trabajadores.iter()
                .filter(|w| !(w.gpu.is_some() && dueno_gpu.is_some()))
                .cloned().collect();
            let acciones = if trabajadores.is_empty() {
                acciones_crear(&[])
            } else if trabajadores_crear.is_empty() {
                String::new()
            } else {
                acciones_crear(&trabajadores_crear)
            };
            format!(
                "bash -lc {}",
                cita(&format!(
                    "{ENV_COLAB}; mkdir -p \"$HOME/.local/share/sentinela\"; \
                     ( if command -v flock >/dev/null 2>&1; then flock 9; fi; \
                       {acciones} \
                    ) 9>\"$HOME/.local/share/sentinela/colab-crear.lock\"; \
                     date +%s > \"$HOME/.local/share/sentinela/colab-actividad.ts\"; \
                     colab status -s {}; colab usage; {}",
                    sesiones[0], sonda_glibc(&sesiones[0])
                ))
            )
        },
        "status" => format!(
            "bash -lc {}",
            cita(&format!(
                "{ENV_COLAB}; test -f \"$HOME/.local/share/python_keyring/keyring_pass.cfg\" && echo 'keyring: ok' || echo 'keyring: falta'; \
                 colab sessions; colab usage"
            ))
        ),
        "stop" => format!("bash -lc {}", cita(&script_detener_taller(&sesiones_stop(&ajustes)))),
        "limpiar" => format!("bash -lc {}", cita(&script_limpiar_huerfanas())),
        _ => {
            eprintln!("sentinela colab: usa up | status | stop | limpiar");
            return 64;
        }
    };
    let mut cmd = ssh_taller(&ajustes.host);
    cmd.arg(&orden);
    let Ok((codigo, cola)) = super::transmitir(cmd) else {
        return transporte::correr_heredando(&ajustes, &orden).unwrap_or(1);
    };
    super::creditos::guardar_colab_si_presente(&cola);
    registrar_glibc_sonda(&cola);
    if gpu_ocupada { 1 } else { codigo }
}

/// Sesiones a apagar en `colab stop`: las de la config o el pool histórico completo (SG-71 REV-13).
fn sesiones_stop(ajustes: &crate::config::Ajustes) -> Vec<String> {
    let sesiones = sesiones_config(ajustes);
    if sesiones.is_empty() { ["taller-cpu", "taller-cpu-2", "taller-cpu-3", "taller-cpu-4", "taller-cpu-5", "taller-cpu-6", "taller-gpu"].iter().map(|s| s.to_string()).collect() } else { sesiones }
}

/// SG-41: libera asignaciones Colab activas sin sesión local (`[?]`), p. ej. una huérfana
/// creada al duplicar `taller-cpu`; no toca las sesiones locales de este equipo.
/// SG-47: `colab stop` apaga todas las sesiones del pool (`taller-cpu`..`taller-cpu-6`).
pub(super) fn script_detener_taller(sesiones: &[String]) -> String {
    format!(
        "{ENV_COLAB}; for s in {}; do colab stop -s \"$s\" 2>/dev/null || true; done; \
         rm -f \"$HOME/.local/share/sentinela/colab-actividad.ts\"; \
         colab usage", sesiones.iter().map(|s| cita(s)).collect::<Vec<_>>().join(" ")
    )
}

pub(super) fn script_limpiar_huerfanas() -> String {
    format!(
        "{ENV_COLAB}; PY=\"$HOME/.local/share/uv/tools/google-colab-cli/bin/python\"; \
         test -x \"$PY\" || {{ echo 'falta python de colab CLI'; exit 1; }}; \
         \"$PY\" -c 'from colab_cli.common import state; l, a = state.sync_sessions(); k = {{s.endpoint for s in l.values()}}; h = [x for x in a if x.endpoint not in k]; [state.client.unassign(x.endpoint) for x in h]; print(\"huerfanas=\" + str(len(h)))'; \
         colab usage 2>/dev/null || true"
    )
}


pub(super) fn ssh_taller(host: &str) -> Command {
    let mut cmd = Command::new(transporte::cliente());
    cmd.args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=20", host]);
    cmd
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// SG-131: la lista real de `colab sessions` deja fuera los avisos `[colab]`.
    #[test]
    fn sg131_extrae_solo_sesiones_reales() {
        let texto = "[taller-cpu] gpu-a | Hardware: cpu\n[colab] Session READY.\n[taller-cpu-2] gpu-b | Hardware: cpu\n";
        assert_eq!(extraer_nombres_sesiones(texto), vec!["taller-cpu".to_owned(), "taller-cpu-2".to_owned()]);
    }

    /// SG-131: sesion no listada se salta; sin lista fiable no se bloquea a nadie.
    #[test]
    fn sg131_sesion_no_viva_se_salta_y_sin_lista_pasa() {
        let mut w = TrabajadorOverflow { tipo: "colab".into(), maquina: "taller-cpu-3".into(), ..Default::default() };
        let vivas = Some(vec!["taller-cpu".to_owned(), "taller-cpu-2".to_owned()]);
        assert!(!sesion_viva_ok(&w, &vivas));
        assert!(sesion_viva_ok(&w, &None));
        w.maquina = "taller-cpu-2".into();
        assert!(sesion_viva_ok(&w, &vivas));
        w.tipo = "freestyle".into();
        w.maquina = "lo-que-sea".into();
        assert!(sesion_viva_ok(&w, &vivas), "las cajas no pasan por el filtro de sesiones");
    }

    /// SG-131: tras infra en un worker, solo hay reintento si queda otro viable sin probar.
    #[test]
    fn sg131_hay_otro_worker_viable() {
        let mk = |id: &str, maq: &str| TrabajadorOverflow { id: id.into(), tipo: "colab".into(), maquina: maq.into(), ..Default::default() };
        let ws = vec![mk("colab-1", "taller-cpu"), mk("colab-2", "taller-cpu-2"), mk("colab-3", "taller-cpu-3")];
        let vivas = Some(vec!["taller-cpu".to_owned(), "taller-cpu-2".to_owned()]);
        assert!(hay_otro_worker_viable(&ws, &[], "colab-1", &vivas));
        assert!(!hay_otro_worker_viable(&ws, &["colab-2".to_owned()], "colab-1", &vivas), "colab-3 no vive: no es viable");
    }

    #[test]
    fn sg164_gpu_ocupada_por_otra_sesion() {
        let texto = "[stems] gpu-t4-s-usc1f2-uzny72ctmeis | Hardware: T4 | Shape: Standard | Variant: GPU\n[taller-cpu] m-hm | Hardware: CPU | Shape: High-RAM\n";
        let gpus = extraer_sesiones_gpu(texto);
        assert_eq!(gpus, vec!["stems".to_owned()]);
        let cfg = vec![TrabajadorOverflow { tipo: "colab-gpu".into(), maquina: "taller-gpu".into(), gpu: Some("T4".into()), ..Default::default() }];
        assert_eq!(gpu_ocupada_por_ajena(&gpus, &cfg), Some("stems".to_owned()));
        let propia = vec![TrabajadorOverflow { tipo: "colab-gpu".into(), maquina: "stems".into(), gpu: Some("T4".into()), ..Default::default() }];
        assert_eq!(gpu_ocupada_por_ajena(&gpus, &propia), None);
    }

    /// SG-143: el script de `colab stop` debe ser shell válido (una comilla suelta tras `done`
    /// hacía fallar el stop y dejaba las sesiones activas).
    #[test]
    fn sg143_script_detener_taller_pasa_bash_n() {
        let s = script_detener_taller(&["taller-cpu".to_owned(), "taller-cpu-2".to_owned()]);
        let out = std::process::Command::new("bash").args(["-n", "-c", &s]).output().expect("bash");
        assert!(out.status.success(), "bash -n: {}", String::from_utf8_lossy(&out.stderr));
        assert!(!s.contains("done; \""), "no debe quedar una comilla suelta tras done");
    }

    /// SG-207: con 6 `colab` declarados solo entran al enrutado automático los `max_activas` primeros.
    #[test]
    fn sg207_tope_de_colab_enrutado() {
        let mk = |id: &str, tipo: &str, prioridad: u64, maq: &str| TrabajadorOverflow {
            id: id.into(), tipo: tipo.into(), prioridad, maquina: maq.into(), ..Default::default()
        };
        let ws = vec![
            mk("colab-2", "colab", 1, "taller-cpu-2"),
            mk("colab-1", "colab", 0, "taller-cpu"),
            mk("colab-3", "colab", 2, "taller-cpu-3"),
            mk("colab-4", "colab", 3, "taller-cpu-4"),
            mk("colab-gpu", "colab-gpu", 0, "taller-gpu"),
            mk("freestyle-1", "freestyle", 6, "overflow-1"),
            mk("instabox-1", "instabox", 7, "wan"),
        ];
        assert_eq!(colab_en_tope(&ws, 2), vec!["colab-1".to_owned(), "colab-2".to_owned()]);
        assert_eq!(sesiones_en_tope(&ws, 2), vec!["taller-cpu".to_owned(), "taller-cpu-2".to_owned(), "taller-gpu".to_owned()]);
        assert_eq!(colab_en_tope(&ws, 1), vec!["colab-1".to_owned()]);
        assert_eq!(colab_en_tope(&ws, 0).len(), 4, "0 = sin tope");
    }
}
