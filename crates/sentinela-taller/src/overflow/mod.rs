//! Overflow a trabajadores efímeros (SG-23): cuando la 66 está ocupada o el build es pesado
//! (`--release`, `--profile release*`, `--ignored`, `xwin`, target frío), desborda al pool y vuelve.

use std::path::PathBuf;
use std::process::Command;
use std::time::Instant;

use crate::contexto::Contexto;
use crate::paquete::cargo::Plan;
use crate::taller::{OverflowCfg, TrabajadorOverflow};
use crate::transporte;

mod cajas;
mod cajas_run;
pub mod colab;
pub mod colab_cli;
mod colab_dist;
pub mod creditos;
pub(crate) mod frio;
pub(crate) mod preparacion;
pub(crate) mod estado;
mod hermanas;

use cajas::ejecutar_en_caja;
#[cfg(test)]
use cajas::extraer_disponible;
use estado::{anota_cuota_agotada, anota_resultado, en_cooldown, registrar, registrar_probe_66, registrar_suelto, sanitiza_segmento, ultimo_worker_colab_de, TelemetriaColab, Slot};
pub(crate) use estado::{debe_reintentar_pool, resumen_saltados, titular_cm_heavy};
#[cfg(test)]
use estado::titular_de;
use hermanas::{argumentos_tar, hermanas_con_origen, hermanas_de, hermanas_no_soportadas};

/// Código dedicado de sentinela heavy en modo sin-espera: taller ocupado y desbordable.
pub const CODIGO_DESBORDABLE: i32 = 76;
/// Exclusiones fijas de seguridad, además de las de la config (sync.ignorar y familia).
const EXCLUSIONES_FIJAS: &[&str] = &[
    "target", ".git", "node_modules", ".env", ".env.*", "*.pem", "*.key",
    "config/settings.json", "config/backups", "Agente/usuario", "Agente",
];

/// Exclusiones extra por proyecto (SG-168): datos pesados que no hacen falta en el taller.
const EXCLUSIONES_POR_PROYECTO: &[(&str, &[&str])] = &[
    ("WANDORI-OS", &["backups", "frontend/public"]),
    ("glory-harness", &["data/referencias-cli"]),
];

fn exclusiones_extra(id: &str) -> &'static [&'static str] {
    EXCLUSIONES_POR_PROYECTO.iter().find(|(proy, _)| *proy == id).map(|(_, extra)| *extra).unwrap_or(&[])
}

pub(crate) fn exclusiones_de(ctx: &Contexto, id: &str) -> Vec<String> {
    let mut excl: Vec<String> = EXCLUSIONES_FIJAS.iter().map(|s| (*s).to_owned()).collect();
    excl.extend(exclusiones_extra(id).iter().map(|s| (*s).to_owned()));
    for p in ctx.taller.ignores(id) { excl.push(p.trim_matches('/').to_owned()); }
    excl
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Clase {
    Codigo(i32),
    Infra,
    CuotaAgotada,
}

/// SG-131 (revierte SG-111): el infra de Colab tambien abre cooldown. SG-81 recrea la sesion
/// y reintenta una vez en el acto; si aun asi es infra, cuenta como fallo: tras
/// `cooldown_fallos` seguidos el worker entra en backoff en vez de reintentarse en cada despacho
/// (sesiones inexistentes ya se filtran antes, SG-131).
fn infra_cuenta_para_cooldown(_tipo: &str) -> bool {
    true
}

pub(crate) fn despachar(ctx: &Contexto, plan: &Plan, orden_sin_espera: &str) -> Option<anyhow::Result<i32>> {
    despachar_con_resumen(ctx, plan, orden_sin_espera).0
}

/// SG-108: como despachar, pero devuelve los motivos de salto (ocupado/cooldown/infra)
/// del ultimo intento para que cargo nombre la causa en vez de encolar a ciegas (SG-109).
pub(crate) fn despachar_con_resumen(ctx: &Contexto, plan: &Plan, orden_sin_espera: &str) -> (Option<anyhow::Result<i32>>, Vec<String>) {
    let mut saltados: Vec<String> = Vec::new();
    if !apto(ctx, plan) { return (None, saltados); }
    let cfg = &ctx.taller.overflow;
    let es_release = es_perfil_release(&plan.args);
    let es_ignored = plan.args.iter().any(|a| a == "--ignored" || a == "--include-ignored");
    let es_xwin = plan.args.iter().any(|a| a == "xwin" || a.contains("x86_64-pc-windows"));
    let motivo = if es_release { "--release" } else if es_ignored { "--ignored" } else if es_xwin { "xwin" } else { "cola-66" };
    if !es_release && !es_ignored && !es_xwin {
        let inicio_probe = Instant::now();
        let mut probe = 255;
        for intento in 0..2 {
            probe = transporte::correr_heredando(&ctx.ajustes, orden_sin_espera).unwrap_or(255);
            if probe != 255 { break; }
            if intento == 0 { eprintln!("sentinela cargo: sonda a la 66 sin respuesta (255); reintento en 2 s"); std::thread::sleep(std::time::Duration::from_secs(2)); }
        }
        if probe == 255 {
            saltados.push("sonda-66:no-responde".to_owned());
            registrar_suelto(plan, "sonda-fallo-66", inicio_probe.elapsed().as_secs());
            return (None, saltados);
        }
        if probe != CODIGO_DESBORDABLE {
            // SG-57: la sonda ejecuta en la 66; sin esta fila el trabajo más caro de una ventana
            // queda fuera de `motores.log`/`uso --motores` y solo se ve en `esperas.log`.
            let dur = inicio_probe.elapsed().as_secs();
            let res = if probe == 0 { "ok".to_owned() } else { format!("error:{probe}") };
            registrar_probe_66(plan, &res, dur);
            crate::uso::registrar_motor("66", &plan.id, &plan.args.join(" "), &res, dur, 0, 0, 0.0);
            return (Some(Ok(probe)), saltados);
        }
    }
    eprintln!("sentinela cargo: taller ocupado o carga pesada ({motivo}); enrutando al pool...");
    let inicio = Instant::now();
    let mut roster: Vec<&TrabajadorOverflow> = cfg.trabajadores.iter().collect();
    roster.sort_by_key(|w| w.prioridad);
    // SG-207: fuera del tope de sesiones Colab de la cuenta (`max_activas`, 2) no se enruta solo:
    // `colab-3..6` se saltan y el pool cae a `freestyle-1`/`instabox-1` sin minutos perdidos.
    let en_tope = colab_cli::colab_en_tope(&cfg.trabajadores, cfg.max_activas);
    // SG-51: afinidad: la ultima sesion Colab de este proyecto va primera si sigue en el pool
    // (target caliente en esa VM); el resto conserva el orden por prioridad.
    if let Some(pref) = ultimo_worker_colab_de(&plan.id) {
        if let Some(pos) = roster.iter().position(|w| w.id == pref && w.tipo == "colab") { let w = roster.remove(pos); roster.insert(0, w); }
    }
    let cmd_txt = plan.args.join(" ");
    // SG-131: sesiones Colab vivas consultadas una vez por despacho; sin sesion viva se salta
    // al trabajador en vez de pagar sus dos intentos de recreacion (17 min medidos en la auditoria).
    let vivas = if roster.iter().any(|w| w.tipo == "colab") { colab_cli::vivas_o_reponer(&ctx.ajustes, cfg, false) } else { None };
    for w in roster {
        if !apto_trabajador(w, plan) { continue; }
        if w.tipo == "colab" && !en_tope.iter().any(|id| id == &w.id) {
            registrar(w, plan, "saltado-tope-activas", TelemetriaColab::de(0));
            saltados.push(format!("{}:tope-activas", w.id));
            continue;
        }
        if !colab_cli::sesion_viva_ok(w, &vivas) {
            registrar(w, plan, "saltado-sin-sesion", TelemetriaColab::de(0));
            saltados.push(format!("{}:sin-sesion", w.id));
            continue;
        }
        if en_cooldown(&w.id) { registrar(w, plan, "saltado-cooldown", TelemetriaColab::de(0)); saltados.push(format!("{}:cooldown", w.id)); continue; }
        let Some(_slot) = Slot::tomar_con_dueno(&w.id, &plan.id, &cmd_txt) else {
            // SG-110: el salto nombra al dueno del slot (pid/proyecto/cmd/hace cuanto).
            let dueno_txt = estado::dueno_slot_vivo(&w.id).map(|d| d.resumen(estado::epoch())).unwrap_or_else(|| "sin-dueno".to_owned());
            registrar(w, plan, &format!("saltado-ocupado[{dueno_txt}]"), TelemetriaColab::de(0));
            saltados.push(format!("{}:ocupado[{dueno_txt}]", w.id));
            continue;
        };
        eprintln!("[sentinela -> {} ({}) | {motivo} | 0 bytes SSD]", w.id, w.tipo);
        match ejecutar_con_reintento(ctx, plan, w, cfg, inicio) {
            Ok(Clase::Codigo(n)) => {
                anota_resultado(&w.id, true, cfg.cooldown_fallos, cfg.cooldown_s);
                let dur = inicio.elapsed().as_secs();
                registrar(w, plan, "codigo", TelemetriaColab::de(dur));
                let res = if n == 0 { "ok".to_owned() } else { format!("error:{n}") };
                crate::uso::registrar_motor(&w.id, &plan.id, &cmd_txt, &res, dur, 0, 0, cu_estimado(w, dur));
                return (Some(Ok(n)), saltados);
            }
            Ok(Clase::Infra) => {
                // SG-131: el infra abre cooldown en todo trabajador (Colab ya reintento con sesion recreada).
                if infra_cuenta_para_cooldown(&w.tipo) { anota_resultado(&w.id, false, cfg.cooldown_fallos, cfg.cooldown_s); }
                // SG-81: Infra no suma al cooldown (la sesión ya se recreó y reintentó una vez);
                // el cooldown queda para fallos de código/cuota, no para la VM.
                let dur = inicio.elapsed().as_secs();
                registrar(w, plan, "infra", TelemetriaColab::de(dur));
                crate::uso::registrar_motor(&w.id, &plan.id, &cmd_txt, "infra", dur, 0, 0, cu_estimado(w, dur));
                saltados.push(format!("{}:infra", w.id));
            }
            Ok(Clase::CuotaAgotada) => {
                anota_cuota_agotada(&w.id, cfg.cooldown_fallos, cfg.cooldown_s);
                let dur = inicio.elapsed().as_secs();
                registrar(w, plan, "cuota-agotada", TelemetriaColab::de(dur));
                crate::uso::registrar_motor(&w.id, &plan.id, &cmd_txt, "cuota-agotada", dur, 0, 0, cu_estimado(w, dur));
                saltados.push(format!("{}:cuota", w.id));
                eprintln!("sentinela cargo: {} sin cuota; pausa configurada y salta al siguiente motor", w.id);
            }
            Err(e) => {
                let msg = format!("{e}");
                if es_cuota_agotada(&msg) { anota_cuota_agotada(&w.id, cfg.cooldown_fallos, cfg.cooldown_s); } else { anota_resultado(&w.id, false, cfg.cooldown_fallos, cfg.cooldown_s); }
                let dur = inicio.elapsed().as_secs();
                registrar(w, plan, &format!("infra:{e}"), TelemetriaColab::de(dur));
                crate::uso::registrar_motor(&w.id, &plan.id, &cmd_txt, "infra", dur, 0, 0, cu_estimado(w, dur));
                saltados.push(format!("{}:infra({})", w.id, e.to_string().chars().take(120).collect::<String>()));
                eprintln!("sentinela cargo: trabajador {} no disponible ({e}); siguiente", w.id);
            }
        }
    }
    let dur = inicio.elapsed().as_secs();
    registrar_suelto(plan, "reencolado-66", dur);
    crate::uso::registrar_motor("pool", &plan.id, &cmd_txt, "reencolado", dur, 0, 0, 0.0);
    (None, saltados)
}

/// SG-90: decisión pura de ruta para una etapa del gate (`check`/`test` en el taller):
/// al pool solo con la 66 ocupada o el target frío; `test` con BD o sin filtro nunca
/// desborda (Postgres vive en la 66); en `check`/`clippy` manda después `apto` (`.sqlx`).
fn debe_desbordar_etapa(sub: &str, filtro: bool, usa_bd: bool, ocupado: bool, frio: bool) -> bool {
    if !(ocupado || frio) { return false; }
    match sub {
        "test" => filtro && !usa_bd,
        "check" | "clippy" => true,
        _ => false,
    }
}

/// SG-90: desborde de una etapa del gate al pool cuando la 66 está ocupada o el target
/// está frío. `args` lleva el binario (`cargo`) delante, como lo compone `prueba.rs`.
/// `None` = la etapa corre en el taller como siempre. La decisión ya garantiza
/// `ocupado || frio`, así que la sonda de desborde se fuerza con `exit 76` (la misma
/// señal que devuelve `cm-heavy` sin espera) y `despachar` salta al pool sin resondear.
pub fn despachar_etapa(ctx: &Contexto, id: &str, raiz: &std::path::Path, args: &[String], ocupado: bool, frio: bool) -> Option<anyhow::Result<i32>> {
    let args: &[String] = if args.first().map(String::as_str) == Some("cargo") { &args[1..] } else { args };
    let sub = args.first().map(String::as_str).unwrap_or("");
    let proyecto = ctx.taller.proyectos.get(id).cloned().unwrap_or_default();
    let toml = std::fs::read_to_string(raiz.join("Cargo.toml")).unwrap_or_default();
    let con_filtro = args.len() > 1 && crate::cargo::tiene_filtro(&args[1..]);
    if !debe_desbordar_etapa(sub, con_filtro, crate::cargo::usa_bd(&proyecto, &toml), ocupado, frio) { return None; }
    let rama = crate::rutas::rama_local(raiz);
    let rutas = crate::rutas::de(&ctx.ajustes, id, &rama);
    let plan = Plan { id: id.to_owned(), raiz: raiz.to_path_buf(), rutas, args: args.to_vec(), env: Vec::new(), prepath: Vec::new(), nombre_bd: None, base_bd: None, semilla: None, stall_s: None };
    despachar(ctx, &plan, "exit 76")
}

/// Marcas reales de cuota agotada. No valen `compute units` ni `billing` sueltos: `colab usage`
/// imprime el saldo normal al final de cada corrida y convertía cualquier fallo en cuota agotada.
const MARCAS_CUOTA: &[&str] = &[
    "quota exceeded",
    "quota has been exceeded",
    "exceeded your quota",
    "exceeded your compute units",
    "exceeded your compute unit limit",
    "quota limit exceeded",
    "usage limit exceeded",
    "compute units exhausted",
    "insufficient compute units",
    "insufficient quota",
    "insufficient credits",
    "not enough compute units",
    "out of compute units",
    "out of credits",
    "billing limit exceeded",
];

fn es_cuota_agotada(texto: &str) -> bool {
    let l = texto.to_ascii_lowercase();
    MARCAS_CUOTA.iter().any(|p| l.contains(p))
}

fn cu_estimado(w: &TrabajadorOverflow, dur_s: u64) -> f64 {
    if w.tipo == "colab" || w.tipo == "colab-gpu" { (dur_s as f64) * colab::CU_POR_HORA / 3600.0 } else { 0.0 }
}

fn apto(ctx: &Contexto, plan: &Plan) -> bool {
    let cfg = &ctx.taller.overflow;
    if !cfg.activo || cfg.trabajadores.is_empty() || cfg.excluir.contains(&plan.id) { return false; }
    if !soporta_subcomando(&cfg.trabajadores, plan) { return false; }
    let proyecto = ctx.taller.proyectos.get(&plan.id).cloned().unwrap_or_default();
    let toml = std::fs::read_to_string(plan.raiz.join("Cargo.toml")).unwrap_or_default();
    let sub = plan.args.first().map(String::as_str).unwrap_or("");
    if bloquea_por_bd(&proyecto, &toml, sub, &ctx.taller.bd_subcomandos) { return false; }
    // SG-88: el chequeo de caché offline solo aplica a proyectos Postgres de verdad
    // (`usa_bd`): un `sqlx` solo sqlite compila en el pool sin `.sqlx/`.
    if crate::cargo::usa_bd(&proyecto, &toml) && !crate::cargo::es_sqlx_offline(&plan.raiz) { return false; }
    if hermanas_no_soportadas(&plan.raiz) { return false; }
    true
}

/// SG-38: un subcomando que toca BD no desborda si el proyecto usa BD de verdad
/// (ficha `bd = false` lo niega; `basedatos`, `bd = true` o `sqlx` lo confirman).
fn bloquea_por_bd(
    proyecto: &crate::taller::ProyectoTaller,
    cargo_toml: &str,
    sub: &str,
    bd_subcomandos: &[String],
) -> bool {
    bd_subcomandos.iter().any(|s| s == sub) && crate::cargo::usa_bd(proyecto, cargo_toml)
}

/// `--release` o `--profile release*` / `--profile=release*` / `bench`.
pub fn es_perfil_release(args: &[String]) -> bool {
    if args.iter().any(|a| a == "--release") { return true; }
    let mut i = 0;
    while i < args.len() {
        let perfil = if let Some(v) = args[i].strip_prefix("--profile=") {
            Some(v)
        } else if args[i] == "--profile" {
            args.get(i + 1).map(String::as_str)
        } else { None };
        if let Some(p) = perfil {
            if p.starts_with("release") || p == "bench" { return true; }
        }
        i += 1;
    }
    false
}

fn soporta_subcomando(trabajadores: &[TrabajadorOverflow], plan: &Plan) -> bool {
    let sub = plan.args.first().map(String::as_str).unwrap_or("");
    if sub == "xwin" {
        let xsub = plan.args.get(1).map(String::as_str).unwrap_or("");
        if !matches!(xsub, "check" | "clippy" | "build" | "test") { return false; }
        if xsub == "test" && !crate::cargo::tiene_filtro(&plan.args[2..]) { return false; }
        return trabajadores.iter().any(|w| apto_trabajador(w, plan));
    }
    let es_release = sub == "build" && es_perfil_release(&plan.args);
    if !matches!(sub, "check" | "clippy" | "build" | "test") { return false; }
    if sub == "build" && !es_release { return false; }
    !(sub == "test" && !crate::cargo::tiene_filtro(&plan.args[1..]))
}

/// SG-106: estar `suspended` en caché solo bloquea a quien no sabe despertar:
/// en Instabox la suspensión es el reposo por inactividad y `despertar` hace
/// `resume` por API antes de sondear SSH; en el resto se mantiene SG-81.
fn suspended_bloquea(tipo: &str, suspended: bool) -> bool {
    suspended && tipo != "instabox"
}

pub(crate) fn apto_trabajador(w: &TrabajadorOverflow, plan: &Plan) -> bool {
    // La GPU es un canal explícito (`run --colab-gpu`): el enrutado normal de cargo no la usa.
    if w.tipo == "colab-gpu" { return false; }
    // SG-81: un trabajador suspendido (caché de créditos) no se reintenta a ciegas.
    // SG-106: excepción Instabox (suspended = reposo inactivo, se resume en `despertar`).
    if suspended_bloquea(&w.tipo, creditos::trabajador_suspended(&w.id)) { return false; }
    let es_xwin = plan.args.iter().any(|a| a == "xwin" || a.contains("x86_64-pc-windows"));
    if es_xwin { return w.tipo == "colab"; }
    true
}

/// SG-81: ante `Clase::Infra` en Colab se recrea la sesión una vez (`colab stop -s`) y se reintenta;
/// el segundo resultado manda. Sin cooldown en ninguno de los dos intentos infra.
fn ejecutar_con_reintento(ctx: &Contexto, plan: &Plan, w: &TrabajadorOverflow, cfg: &OverflowCfg, inicio: Instant) -> anyhow::Result<Clase> {
    let primero = ejecutar_en(ctx, plan, w, cfg);
    if !matches!(primero, Ok(Clase::Infra)) || w.tipo != "colab" || w.maquina.is_empty() { return primero; }
    registrar(w, plan, "infra", TelemetriaColab::de(inicio.elapsed().as_secs()));
    eprintln!("sentinela cargo: {} falló por infraestructura; recreo la sesión y reintento una vez", w.id);
    recrear_sesion_colab(ctx, w);
    ejecutar_en(ctx, plan, w, cfg)
}

/// Apaga la sesión Colab del trabajador en dev66 para que el reintento nazca en VM nueva (SG-81).
fn recrear_sesion_colab(ctx: &Contexto, w: &TrabajadorOverflow) {
    let orden = format!("bash -lc {}", crate::cita::cita(&format!("{}; colab stop -s {} 2>/dev/null || true", colab::ENV_COLAB, crate::cita::cita(&w.maquina))));
    let _ = transporte::correr_heredando(&ctx.ajustes, &orden);
}

fn ejecutar_en(ctx: &Contexto, plan: &Plan, w: &TrabajadorOverflow, cfg: &OverflowCfg) -> anyhow::Result<Clase> {
    if w.tipo == "colab" {
        let excl = exclusiones_de(ctx, &plan.id);
        let hermanas = hermanas_de(&plan.raiz, Some(&ctx.area));
        let timeout_s = w.timeout_s.unwrap_or(cfg.timeout_s);
        let (clase, dur_s, boot_s, bytes, upload_s, cache_s) = colab::ejecutar_en_colab(ctx, plan, w, &excl, &hermanas, timeout_s, cfg.stall_s)?;
        registrar(w, plan, "ejecutado", TelemetriaColab { total_s: dur_s, boot_s, bytes, upload_s, cache_s });
        return Ok(clase);
    }
    ejecutar_en_caja(ctx, plan, w, cfg)
}

pub(super) fn clasificar(codigo: i32, cola: &str) -> Clase {
    // SG-53: celda muda cortada por el vigilante de salida; es infra en este trabajador, no un reintento a ciegas.
    if cola.contains("__SENTINELA_COLAB_STALL__") { return Clase::Infra; }
    if es_cuota_agotada(cola) { return Clase::CuotaAgotada; }
    match codigo {
        0 => Clase::Codigo(0),
        101 => {
            const MARCADORES: &[&str] = &["No space left", "failed to download", "Could not connect",
                "connection refused", "Temporary failure in name resolution", "error: failed to get"];
            if MARCADORES.iter().any(|m| cola.contains(m)) { Clase::Infra } else { Clase::Codigo(101) }
        }
        124 | 137 | 143 | 255 => Clase::Infra,
        n => Clase::Codigo(n),
    }
}

/// SG-204: empaqueta el árbol de `raiz` (cargo y `run --colab` en caja comparten el tar).
pub(super) fn empaquetar(ctx: &Contexto, id: &str, raiz: &std::path::Path, trabajador: &str) -> anyhow::Result<PathBuf> {
    let nombre = sanitiza_segmento(&format!("sentinela-overflow-{trabajador}-{id}.tar.gz"));
    let destino = ruta_tar_temporal(ctx, &nombre);
    let dir_proy = raiz.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| id.to_owned());
    let padre = raiz.parent().ok_or_else(|| anyhow::anyhow!("el proyecto no tiene carpeta padre"))?;
    let hermanas = hermanas_con_origen(raiz, Some(&ctx.area));
    let args = argumentos_tar(&destino, &dir_proy, padre, &hermanas, &exclusiones_de(ctx, id));
    let out = Command::new("tar").args(&args).output().map_err(|e| anyhow::anyhow!("no se pudo abrir tar: {e}"))?;
    if !out.status.success() {
        anyhow::bail!("tar del árbol salió {}: {}", out.status, String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(destino)
}

fn ruta_tar_temporal(ctx: &Contexto, nombre: &str) -> PathBuf {
    let limpio = sanitiza_segmento(nombre);
    if crate::ram::sesion_activa(&ctx.taller.local_ram) {
        let dir = PathBuf::from(&ctx.taller.local_ram.letra).join("tmp");
        let _ = std::fs::create_dir_all(&dir); // si falla, la ruta tmp bajo R: simplemente no existe todavia
        return crate::ruta::dentro(&dir, &limpio);
    }
    crate::ruta::dentro(&std::env::temp_dir(), &limpio)
}

pub(super) mod salida;
pub(super) use salida::transmitir;
pub(super) use salida::transmitir_con_traer;
pub use salida::{descargas_de, resumen_salida, transmitir_a_fichero, Descarga, StatsSalida};

#[cfg(test)]
mod pruebas {

    #[test]
    fn sg115_acumula_stats() {
        let mut stats = StatsSalida::default();
        salida::acumula_stats(b"corta\n", &mut stats);
        salida::acumula_stats(b"una linea mas larga\n", &mut stats);
        assert_eq!(stats.lineas, 2);
        assert_eq!(stats.linea_max, 19);
        assert_eq!(stats.bytes, 26);
    }

    use super::*;

    #[test]
fn sg90_decision_de_ruta_etapas() {
        // 66 libre y caliente: siempre el taller, ni con BD ni sin ella.
        assert!(!super::debe_desbordar_etapa("check", false, false, false, false));
        assert!(!super::debe_desbordar_etapa("test", true, false, false, false));
        // Ocupada o fría: check/clippy desbordan; `apto` filtra después la caché `.sqlx`.
        assert!(super::debe_desbordar_etapa("check", false, true, true, false));
        assert!(super::debe_desbordar_etapa("clippy", false, true, false, true));
        // Test filtrado sin BD desborda; con BD (Postgres en la 66) o sin filtro, no.
        assert!(super::debe_desbordar_etapa("test", true, false, true, false));
        assert!(!super::debe_desbordar_etapa("test", true, true, true, false));
        assert!(!super::debe_desbordar_etapa("test", false, false, true, true));
        assert!(!super::debe_desbordar_etapa("bench", true, false, true, false));
    }

    #[test]
    fn sg53_stall_es_infra() {
    assert_eq!(clasificar(0, "__SENTINELA_COLAB_STALL__=1 sin salida"), Clase::Infra);
    assert_eq!(clasificar(0, "todo bien"), Clase::Codigo(0));
}
#[test]
    fn clasifica_codigo_e_infraestructura() {
        assert_eq!(clasificar(0, ""), Clase::Codigo(0));
        assert_eq!(clasificar(101, "error[E0308]: mismatched types"), Clase::Codigo(101));
        assert_eq!(clasificar(101, "failed to download serde"), Clase::Infra);
        assert_eq!(clasificar(255, ""), Clase::Infra);
        assert_eq!(clasificar(124, ""), Clase::Infra);
        assert_eq!(clasificar(1, "Error: insufficient compute units / quota exceeded"), Clase::CuotaAgotada);
        assert!(es_perfil_release(&["build".into(), "--profile".into(), "release-rapido".into()]));
        assert!(es_perfil_release(&["build".into(), "--release".into()]));
        assert!(!es_perfil_release(&["build".into(), "--profile".into(), "dev".into()]));
        let colab = crate::taller::TrabajadorOverflow { id: "colab-1".into(), tipo: "colab".into(), ..Default::default() };
        let free = crate::taller::TrabajadorOverflow { id: "f".into(), tipo: "freestyle".into(), ..Default::default() };
        let px = colab::pruebas_plan_xwin();
        assert!(apto_trabajador(&colab, &px));
        assert!(!apto_trabajador(&free, &px));
        assert!(soporta_subcomando(std::slice::from_ref(&colab), &px));
        assert!(!soporta_subcomando(&[free], &px));
    }

    #[test]
    fn sg106_suspended_solo_bloquea_a_quien_no_sabe_despertar() {
        // Instabox: suspended es reposo por inactividad; `despertar` hace resume.
        assert!(!super::suspended_bloquea("instabox", true));
        assert!(!super::suspended_bloquea("instabox", false));
        // SG-81 intacto en el resto de proveedores.
        assert!(super::suspended_bloquea("colab", true));
        assert!(super::suspended_bloquea("freestyle", true));
        assert!(!super::suspended_bloquea("colab", false));
        assert!(!super::suspended_bloquea("freestyle", false));
        // La caché de créditos marca suspended por el resumen, case-insensitive.
        assert!(crate::overflow::creditos::resumen_suspended("free | suspended | max 480m"));
        assert!(crate::overflow::creditos::resumen_suspended("SUSPENDED"));
        assert!(!crate::overflow::creditos::resumen_suspended("running"));
    }

    #[test]
    fn sg108_presupuesto_y_resumen_de_saltados() {
        assert!(super::debe_reintentar_pool(0, 300));
        assert!(super::debe_reintentar_pool(299, 300));
        assert!(!super::debe_reintentar_pool(300, 300));
        assert!(!super::debe_reintentar_pool(301, 300));
        assert!(!super::debe_reintentar_pool(0, 0));
        assert_eq!(super::resumen_saltados(&[]), "sin detalle");
        assert_eq!(super::resumen_saltados(&["colab-1:ocupado".into(), "freestyle-1:infra".into()]), "colab-1:ocupado; freestyle-1:infra");
    }

    /// SG-141: los backups del proyecto nunca viajan en el tar del overflow (789 MB medidos).
    #[test]
    fn sg141_backups_fuera_del_tar() {
        assert!(super::EXCLUSIONES_FIJAS.contains(&"config/backups"));
    }

    #[test]
    fn sg168_exclusiones_extra_por_proyecto() {
        assert!(super::exclusiones_extra("WANDORI-OS").contains(&"backups"));
        assert!(super::exclusiones_extra("WANDORI-OS").contains(&"frontend/public"));
        assert!(super::exclusiones_extra("glory-harness").contains(&"data/referencias-cli"));
        assert!(super::exclusiones_extra("sentinela").is_empty());
    }


    #[test]
    fn sg111_infra_de_caja_si_cuenta_para_cooldown() {
        assert!(super::infra_cuenta_para_cooldown("freestyle"));
        assert!(super::infra_cuenta_para_cooldown("instabox"));
        assert!(super::infra_cuenta_para_cooldown("colab"), "SG-131: colab infra tambien cuenta tras recrear y reintentar");
    }

    #[test]
    fn sg109_titular_de_la_foto_de_cola() {
        assert_eq!(super::titular_de("titular: PID 4242 (proyecto: sentinela, cmd: cargo test) desde hace 3m
esperas: 0"), Some("PID 4242 (proyecto: sentinela, cmd: cargo test) desde hace 3m".to_owned()));
        assert_eq!(super::titular_de("titular: nadie (candado libre)"), Some("nadie (candado libre)".to_owned()));
        assert_eq!(super::titular_de("sin cola"), None);
        assert_eq!(super::titular_de(""), None);
    }

    #[test]
    fn el_uso_normal_de_colab_no_es_cuota_agotada() {
        let fixture = include_str!("../../tests/fixtures/colab_falso_cuota.txt");
        assert!(!es_cuota_agotada(fixture));
        assert_eq!(clasificar(101, fixture), Clase::Codigo(101));
        assert!(es_cuota_agotada("Quota exceeded: you have no compute units left"));
        assert!(es_cuota_agotada("ERROR: compute units exhausted for this workspace"));
    }

    #[test]
    fn escapa_solo_fuera_de_la_raiz() {
        assert_eq!(extraer_disponible("Avail\n 12\n}"), Some(12));
        assert_eq!(extraer_disponible("Avail\n 24G"), Some(24));
        assert_eq!(extraer_disponible("sin numeros"), None);
        assert_eq!(sanitiza_segmento("overflow-instabox.env"), "overflow-instabox.env");
        assert!(!sanitiza_segmento("../../etc/passwd").contains(".."));
    }

    #[test]
    fn los_tests_sin_bd_desbordan_y_los_de_bd_no() {
        use crate::taller::ProyectoTaller;
        let paquete = "[package]\nname = \"limpiador-pc\"\n";
        let subs = vec!["test".to_owned(), "bench".to_owned()];
        assert!(!bloquea_por_bd(&ProyectoTaller { bd: Some(false), ..Default::default() }, paquete, "test", &subs));
        assert!(!bloquea_por_bd(&ProyectoTaller::default(), paquete, "test", &subs));
        let con_sqlx = "[package]\nname = \"app\"\n[dependencies]\nsqlx = { version = \"0.8\", features = [\"postgres\"] }\n";
        assert!(bloquea_por_bd(&ProyectoTaller::default(), con_sqlx, "test", &subs));
        // SG-88: `sqlx` solo sqlite no bloquea el overflow de tests.
        let con_sqlite = "[package]\nname = \"app\"\n[dependencies]\nsqlx = { version = \"0.8\", features = [\"sqlite\"] }\n";
        assert!(!bloquea_por_bd(&ProyectoTaller::default(), con_sqlite, "test", &subs));
        let con_basedatos = ProyectoTaller { basedatos: Some("app".into()), ..Default::default() };
        assert!(bloquea_por_bd(&con_basedatos, paquete, "test", &subs));
        assert!(!bloquea_por_bd(&con_basedatos, paquete, "check", &subs));
    }
}
