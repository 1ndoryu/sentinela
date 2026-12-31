//! Trabajador efímero Colab Pro CPU High-RAM (`colab-1`, prioridad 0, K1–K3).
//!
//! Empaqueta y sube desde `dev66` (fuera de `cm-heavy`, 0 bytes al SSD del portátil), mantiene
//! `/content` caliente en NVMe (bootstrap idempotente + caché opcional en Drive) y clasifica
//! cortes de websocket como `Infra` con 1 reintento antes de caer a Freestyle/Instabox/66.

use std::time::{Duration, Instant};

use crate::cita::cita;
use crate::contexto::Contexto;
use crate::paquete::cargo::Plan;
use crate::sistema::transporte;
use crate::taller::{OverflowCfg, TrabajadorOverflow};

use super::Clase;
use super::colab_cli::ssh_taller;
use super::colab_dist::{capa_dist_cmd, capa_dist_subida, dist_front_de, entorno_plan};
pub(super) use super::preparacion::{SalidaRun, base64_ascii, clasificar_salida_colab, extraer_marcador_u64};

pub use super::colab_cli::ejecutar_cli;
pub use super::colab_cli::sesiones_desde;

pub const CU_POR_HORA: f64 = 0.26;
pub(super) const SESION_DEFECTO: &str = "taller-cpu";
pub(super) const ENV_COLAB: &str = "export PATH=\"$HOME/.local/bin:$HOME/.cargo/bin:$PATH\" PYTHON_KEYRING_BACKEND=keyrings.alt.file.PlaintextKeyring";

pub(crate) fn ejecutar_en_colab(
    ctx: &Contexto,
    plan: &Plan,
    w: &TrabajadorOverflow,
    exclusiones: &[String],
    hermanas: &[String],
    timeout_s: u64,
    stall_cfg: u64,
) -> anyhow::Result<(Clase, u64, u64, u64, u64, u64)> {
    let inicio = Instant::now();
    if !transporte::host_permitido(&ctx.ajustes.host, &ctx.ajustes.host) {
        anyhow::bail!("host '{}' no permitido para Colab", ctx.ajustes.host);
    }
    let dir_local = plan.raiz.file_name().map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| plan.id.clone());
    let dist = dist_front_de(ctx, &plan.id);
    let dest = DestinoColab { dir_remoto: &ctx.ajustes.dir_remoto, id: &plan.id, dir_local: &dir_local, hermanas, exclusiones, servir_ref: servir_ref_en_run(exclusiones), dist: dist.as_deref() };
    let script = script_dev66(&dest, w, plan, timeout_s, stall_efectivo(plan.stall_s, stall_cfg));
    let mut cmd = ssh_taller(&ctx.ajustes.host);
    cmd.arg(format!("bash -lc {}", cita(&script)));
    let (codigo, cola) = super::transmitir(cmd)?;
    super::creditos::guardar_colab_si_presente(&cola);
    let total_s = inicio.elapsed().as_secs();
    let bytes = bytes_subidos(&cola);
    let boot_s = extraer_marcador_u64(&cola, "__SENTINELA_COLAB_BOOT__=").unwrap_or(0);
    let upload_s = extraer_marcador_u64(&cola, "__SENTINELA_COLAB_UPLOAD_S__=").unwrap_or(0);
    let cache_s = extraer_marcador_u64(&cola, "__SENTINELA_COLAB_CACHE_S__=").unwrap_or(0);
    registrar_glibc_vm(&w.id, &plan.id, &cola);
    let clase = clasificar_salida_colab(codigo, &cola);
    // SG-95: la fila de causa deja en overflow.log el por que (error:101/infra sin texto no sirve).
    if clase != Clase::Codigo(0) {
        let etiqueta = match &clase { Clase::Codigo(n) => format!("error:{n}"), Clase::Infra => "infra".to_owned(), Clase::CuotaAgotada => "cuota-agotada".to_owned() };
        super::estado::registrar(w, plan, &format!("{etiqueta}:{}", super::preparacion::causa_en_cola(&cola)), super::estado::TelemetriaColab::de(total_s));
    }
    Ok((clase, total_s, boot_s, bytes, upload_s, cache_s))
}

/// SG-76: techo de stall efectivo (env del llamante > `--stall-s` del plan > `[overflow] stall_s` > 240).
fn stall_desde_env(texto: Option<&str>) -> Option<u64> {
    texto.and_then(|t| t.trim().parse::<u64>().ok()).filter(|n| *n > 0)
}

pub(super) fn stall_efectivo(plan_s: Option<u64>, cfg_s: u64) -> u64 {
    let env = std::env::var("SENTINELA_COLAB_STALL_S").ok();
    stall_desde_env(env.as_deref())
        .or_else(|| plan_s.filter(|n| *n > 0))
        .unwrap_or(if cfg_s > 0 { cfg_s } else { 240 })
}

/// SG-202 P3: espera del pool en `run --colab`: `--espera-s`/`SENTINELA_COLAB_ESPERA_S` > `[overflow] reintento_pool_s` > 300.
fn espera_desde(env: Option<&str>, cfg_s: u64) -> u64 {
    stall_desde_env(env).unwrap_or(if cfg_s > 0 { cfg_s } else { 300 })
}

fn espera_pool_s(cfg_s: u64) -> u64 {
    espera_desde(std::env::var("SENTINELA_COLAB_ESPERA_S").ok().as_deref(), cfg_s)
}

/// SG-202 P3: titulares de la espera del pool, como `sentinela cola` (sesión: pid/proyecto/hace/cmd).
fn titulares_espera(colab_ws: &[TrabajadorOverflow], probados: &[String], gpu: bool, vivas: &Option<Vec<String>>) -> String {
    let ahora = super::estado::epoch();
    let mut partes = Vec::new();
    for w in colab_ws {
        if probados.iter().any(|p| p == &w.id) { continue; }
        if !gpu && !super::colab_cli::sesion_viva_ok(w, vivas) { continue; }
        let dueno = super::estado::dueno_slot_vivo(&w.id).map(|d| d.resumen(ahora)).unwrap_or_else(|| "sin-dueno".to_owned());
        partes.push(format!("{}: {dueno}", w.id));
    }
    if partes.is_empty() { "sin sesiones vivas libres".to_owned() } else { partes.join("; ") }
}

/// SG-168: bytes realmente subidos; `SUBE=0` (caché remota) registra 0, no el tamaño del tar.
fn bytes_subidos(cola: &str) -> u64 {
    extraer_marcador_u64(cola, "__SENTINELA_COLAB_BYTES_SUBIDOS__=")
        .or_else(|| extraer_marcador_u64(cola, "__SENTINELA_COLAB_BYTES__="))
        .unwrap_or(0)
}

/// Línea `__SENTINELA_COLAB_GLIBC__=...` que emite la celda (SG-68 REV-06).
fn glibc_vm_de(cola: &str) -> Option<(u32, u32)> {
    let linea = cola.lines().find(|l| l.contains("__SENTINELA_COLAB_GLIBC__="))?;
    crate::comandos::version_glibc(linea)
}

/// Deja la glibc de la VM en `overflow.log` si la celda la reportó.
fn registrar_glibc_vm(worker: &str, proyecto: &str, cola: &str) {
    if let Some((a, b)) = glibc_vm_de(cola) {
        super::estado::registrar_glibc(worker, proyecto, &format!("{a}.{b}"));
    }
}

/// A0.3: ejecuta un comando arbitrario (`sentinela run --colab -- ...`) sobre árbol local en Colab Pro (8 vCPU).
#[allow(clippy::too_many_arguments)]
pub fn correr_run_en_colab(
    ctx: &Contexto,
    id: &str,
    raiz: &std::path::Path,
    comando: &[String],
    salida: Option<&std::path::Path>,
    gpu: bool,
    solo_subir: bool,
    descargas: &[super::Descarga],
) -> i32 {
    correr_run_en_colab_detalle(ctx, id, raiz, comando, salida, gpu, solo_subir, descargas).rc
}

/// OVFAIL: como `correr_run_en_colab` pero con la clase y la causa del resultado.
#[allow(clippy::too_many_arguments)]
pub(crate) fn correr_run_en_colab_detalle(
    ctx: &Contexto,
    id: &str,
    raiz: &std::path::Path,
    comando: &[String],
    salida: Option<&std::path::Path>,
    gpu: bool,
    solo_subir: bool,
    descargas: &[super::Descarga],
) -> SalidaRun {
    // SG-131: las sesiones vivas se consultan una vez para todo el reintento entre workers.
    let vivas = super::colab_cli::nombres_sesiones_vivas(&ctx.ajustes);
    correr_run_en_colab_int(ctx, id, raiz, comando, salida, gpu, &vivas, Vec::new(), solo_subir, descargas)
}

fn etiqueta_slot(gpu: bool) -> &'static str { if gpu { "colab-gpu" } else { "colab" } }

/// SG-165: la capa `ref` se sirve siempre que el proyecto la excluya del sync; no depende de
/// que el comando la mencione (un `cargo build` puede incluir `ref/...` desde el código).
fn servir_ref_en_run(exclusiones: &[String]) -> bool {
    exclusiones.iter().any(|p| p.trim_matches('/') == "ref")
}

/// SG-202 P2: comando remoto de `--solo-subir`: tras extraer el tar confirma la ruta extraída.
fn linea_solo_subir() -> String {
    "echo __SENTINELA_COLAB_SUBIDO__=$(pwd)".to_owned()
}

/// SG-204: registra el motor Colab y devuelve el RC de `run --colab`.
fn registrar_motor_run(w: &TrabajadorOverflow, id: &str, cmd: &str, clase: Clase, causa: &str, dur: u64) -> i32 {
    let cu = (dur as f64) * CU_POR_HORA / 3600.0;
    match clase {
        Clase::Codigo(0) => { crate::uso::registrar_motor(&w.id, id, cmd, "ok", dur, 0, 0, cu); 0 }
        Clase::Codigo(n) => { crate::uso::registrar_motor(&w.id, id, cmd, &format!("error:{n}:{causa}"), dur, 0, 0, cu); n }
        Clase::CuotaAgotada => { crate::uso::registrar_motor(&w.id, id, cmd, "cuota-agotada", dur, 0, 0, 0.0); 75 }
        Clase::Infra => { crate::uso::registrar_motor(&w.id, id, cmd, &format!("infra:{causa}"), dur, 0, 0, cu); 1 }
    }
}

/// SG-204: `run --colab` cae a cajas solo sin `--colab-gpu` ni `--solo-subir`.
fn cae_a_cajas(gpu: bool, solo_subir: bool) -> bool { !gpu && !solo_subir }

/// SG-204: cajas candidatas para `run --colab` (freestyle/instabox por prioridad; la selección
/// no consulta cooldown: `run --colab` es explícito y el slot libre manda).
fn cajas_candidatas(trabajadores: &[TrabajadorOverflow]) -> Vec<TrabajadorOverflow> {
    let mut cajas: Vec<TrabajadorOverflow> = trabajadores.iter()
        .filter(|w| matches!(w.tipo.as_str(), "freestyle" | "instabox"))
        .cloned().collect();
    cajas.sort_by_key(|w| w.prioridad);
    cajas
}

/// SG-204: registra el resultado de una caja en `run --colab`; `Some(rc)` si corrió el comando.
fn registrar_caja_run(cfg: &OverflowCfg, w: &TrabajadorOverflow, id: &str, comando: &[String], r: super::cajas_run::ResultadoRunCaja) -> Option<SalidaRun> {
    let base_run = match &r.clase {
        Clase::Codigo(0) => "ejecutado".to_owned(),
        Clase::Codigo(n) => format!("error:{n}:{}", r.causa),
        Clase::Infra => format!("infra:{}", r.causa),
        Clase::CuotaAgotada => "cuota-agotada".to_owned(),
    };
    let resultado_run = if r.linea_max > 1_000_000 { format!("{base_run}:aviso-salida-grande:linea_max={}", r.linea_max) } else { base_run };
    super::estado::registrar_run(w, id, comando, &resultado_run, super::estado::TelemetriaColab { total_s: r.dur_s, boot_s: r.boot_s, bytes: r.bytes, upload_s: 0, cache_s: 0 });
    let cmd_txt = comando.join(" ");
    match r.clase {
        Clase::Codigo(n) => {
            super::estado::anota_resultado(&w.id, true, cfg.cooldown_fallos, cfg.cooldown_s);
            let res = if n == 0 { "ok".to_owned() } else { format!("error:{n}:{}", r.causa) };
            crate::uso::registrar_motor(&w.id, id, &cmd_txt, &res, r.dur_s, 0, 0, 0.0);
            Some(SalidaRun { rc: n, clase: r.clase, causa: r.causa, detalle: r.detalle })
        }
        Clase::CuotaAgotada => {
            super::estado::anota_cuota_agotada(&w.id, cfg.cooldown_fallos, cfg.cooldown_s);
            crate::uso::registrar_motor(&w.id, id, &cmd_txt, "cuota-agotada", r.dur_s, 0, 0, 0.0);
            eprintln!("sentinela run --colab: {} sin cuota; siguiente", w.id);
            None
        }
        Clase::Infra => {
            super::estado::anota_resultado(&w.id, false, cfg.cooldown_fallos, cfg.cooldown_s);
            crate::uso::registrar_motor(&w.id, id, &cmd_txt, "infra", r.dur_s, 0, 0, 0.0);
            eprintln!("sentinela run --colab: {} falló por infraestructura; siguiente", w.id);
            None
        }
    }
}

/// SG-204: registra una caja que no pudo correr (despertar/preflight/transfer) y abre cooldown.
fn registrar_caja_infra(cfg: &OverflowCfg, w: &TrabajadorOverflow, id: &str, comando: &[String], msg: &str, dur: u64) {
    if super::es_cuota_agotada(msg) { super::estado::anota_cuota_agotada(&w.id, cfg.cooldown_fallos, cfg.cooldown_s); } else { super::estado::anota_resultado(&w.id, false, cfg.cooldown_fallos, cfg.cooldown_s); }
    super::estado::registrar_run(w, id, comando, &format!("infra:{msg}"), super::estado::TelemetriaColab::de(dur));
    crate::uso::registrar_motor(&w.id, id, &comando.join(" "), "infra", dur, 0, 0, 0.0);
    eprintln!("sentinela run --colab: caja {} no disponible ({msg}); siguiente", w.id);
}

/// SG-204: corre `run --colab` en la primera caja con slot libre; `Some(rc)` si una caja ejecutó
/// el comando, `None` si ninguna pudo (se sigue esperando un hueco Colab).
fn correr_run_en_cajas(ctx: &Contexto, id: &str, raiz: &std::path::Path, comando: &[String], salida: Option<&std::path::Path>) -> Option<SalidaRun> {
    let cfg = &ctx.taller.overflow;
    for w in cajas_candidatas(&cfg.trabajadores) {
        let Some(_slot) = super::estado::Slot::tomar_con_dueno(&w.id, id, "run --colab") else { continue; };
        eprintln!("[sentinela -> {} (caja) | run --colab | 0 bytes SSD]", w.id);
        let run = super::cajas_run::RunCaja { id, raiz, comando, salida };
        let inicio = Instant::now();
        match super::cajas_run::ejecutar_run_en_caja(ctx, &run, &w, cfg) {
            Ok(r) => if let Some(s) = registrar_caja_run(cfg, &w, id, comando, r) { return Some(s); },
            Err(e) => registrar_caja_infra(cfg, &w, id, comando, &format!("{e}"), inicio.elapsed().as_secs()),
        }
    }
    None
}

/// SG-207: deja solo los `colab` dentro del tope `max_activas` (los `colab-gpu` van aparte).
fn limitar_al_tope(colab_ws: Vec<TrabajadorOverflow>, max_activas: u64, gpu: bool) -> Vec<TrabajadorOverflow> {
    if gpu { return colab_ws; }
    let en_tope = super::colab_cli::colab_en_tope(&colab_ws, max_activas);
    colab_ws.into_iter().filter(|w| en_tope.iter().any(|id| id == &w.id)).collect()
}

/// SG-221: transmite la salida de `run --colab` (con `--out` y/o `--traer`); `Err(())` → código 2.
fn transmitir_run(cmd: std::process::Command, salida: Option<&std::path::Path>, descargas: &[super::Descarga]) -> Result<(i32, String, usize, bool), ()> {
    if !descargas.is_empty() {
        let (c, s, cola, ok) = super::transmitir_con_traer(cmd, salida, true, descargas).map_err(|_| ())?;
        let max = if let Some(ruta) = salida { super::resumen_salida(ruta, &s); s.linea_max } else { 0 };
        return Ok((c, cola, max, ok));
    }
    if let Some(ruta) = salida {
        let (c, s, cola) = super::transmitir_a_fichero(cmd, ruta, true).map_err(|_| ())?;
        super::resumen_salida(ruta, &s);
        return Ok((c, cola, s.linea_max, true));
    }
    let (c, cola) = super::transmitir(cmd).map_err(|_| ())?;
    Ok((c, cola, 0, true))
}

/// SG-131: un intento de `run --colab` en un worker; ante infra y con otro viable, reintenta ahi.
#[allow(clippy::too_many_arguments)]
fn correr_run_en_colab_int(
    ctx: &Contexto,
    id: &str,
    raiz: &std::path::Path,
    comando: &[String],
    salida: Option<&std::path::Path>,
    gpu: bool,
    vivas: &Option<Vec<String>>,
    probados: Vec<String>,
    solo_subir: bool,
    descargas: &[super::Descarga],
) -> SalidaRun {
    if !transporte::host_permitido(&ctx.ajustes.host, &ctx.ajustes.host) {
        eprintln!("sentinela run --colab: host '{}' no permitido", ctx.ajustes.host);
        return SalidaRun { rc: 2, clase: Clase::Infra, causa: "host no permitido".to_owned(), detalle: Vec::new() };
    }
    let dir_local = raiz.file_name().map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| id.to_owned());
    let excl = super::exclusiones_de(ctx, id);
    let hermanas = super::hermanas_de(raiz, Some(&ctx.area));
    let tipo = if gpu { "colab-gpu" } else { "colab" };
    let mut colab_ws: Vec<TrabajadorOverflow> = ctx.taller.overflow.trabajadores.iter().filter(|w| w.tipo == tipo).cloned().collect();
    if colab_ws.is_empty() {
        colab_ws.push(if gpu {
            TrabajadorOverflow { id: "colab-gpu".into(), tipo: "colab-gpu".into(), maquina: "taller-gpu".into(), gpu: Some("T4".into()), jobs: 4, ..Default::default() }
        } else {
            TrabajadorOverflow { id: "colab-1".into(), tipo: "colab".into(), maquina: SESION_DEFECTO.into(), jobs: 8, ..Default::default() }
        });
    }
    colab_ws.sort_by_key(|w| w.prioridad);
    // SG-207: el enrutado automático de CPU solo usa los `max_activas` primeros (colab-1..2);
    // `colab-3..6` no se intentan y, sin hueco en el tope, `run --colab` cae a las cajas (SG-204).
    colab_ws = limitar_al_tope(colab_ws, ctx.taller.overflow.max_activas, gpu);
    // SG-51: afinidad: prefiere la ultima sesion Colab de este proyecto (target caliente).
    if let Some(pref) = super::estado::ultimo_worker_colab_de(id) {
        if let Some(pos) = colab_ws.iter().position(|w| w.id == pref) { let w = colab_ws.remove(pos); colab_ws.insert(0, w); }
    }
    // SG-47: pool de hasta 6 sesiones: espera un slot libre y lo retiene hasta el fin.
    // SG-202 P3: espera configurable (`--espera-s`/`[overflow] reintento_pool_s`, 300 s por defecto) y
    // titulares visibles como en `sentinela cola` mientras se espera (antes: 300 s mudos).
    let espera_s = espera_pool_s(ctx.taller.overflow.reintento_pool_s);
    let limite = Instant::now() + Duration::from_secs(espera_s);
    let mut elegido = None;
    let mut ultimo_aviso: Option<Instant> = None;
    let mut cajas_probadas = false;
    while elegido.is_none() {
        for w in &colab_ws {
            if probados.iter().any(|p| p == &w.id) || (!gpu && !super::colab_cli::sesion_viva_ok(w, vivas)) { continue; }
            if let Some(slot) = super::estado::Slot::tomar_con_dueno(&w.id, id, etiqueta_slot(gpu)) { elegido = Some((w.clone(), slot)); break; }
        }
        // SG-204: sin hueco Colab, `run --colab` cae a cajas (freestyle/instabox) antes de esperar.
        if elegido.is_none() && !cajas_probadas {
            cajas_probadas = true;
            // SG-221: con `--traer` no se cae a cajas: la bajada corre en la misma celda que el comando.
            if descargas.is_empty() && cae_a_cajas(gpu, solo_subir) {
                if let Some(r) = correr_run_en_cajas(ctx, id, raiz, comando, salida) { return r; }
            }
        }
        if elegido.is_none() {
            if Instant::now() >= limite { break; }
            if ultimo_aviso.is_none_or(|t| t.elapsed() >= Duration::from_secs(30)) {
                eprintln!("sentinela run --colab: pool ocupado; espero hasta {espera_s} s → {}", titulares_espera(&colab_ws, &probados, gpu, vivas));
                ultimo_aviso = Some(Instant::now());
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    }
    let Some((colab_w, _slot)) = elegido else {
        eprintln!("sentinela run --colab: todas las sesiones Colab del pool ocupadas tras {espera_s} s de espera ({}); reintenta en unos minutos o sube --espera-s", titulares_espera(&colab_ws, &probados, gpu, vivas));
        return SalidaRun { rc: 75, clase: Clase::CuotaAgotada, causa: format!("pool ocupado tras {espera_s} s"), detalle: Vec::new() };
    };
    // SG-68 REV-10: se respeta el `timeout_s` configurado tal cual (sin suelo de 3600).
    let timeout_s = colab_w.timeout_s.unwrap_or(ctx.taller.overflow.timeout_s);
    let seguro = super::estado::sanitiza_segmento(id);
    let linea = if solo_subir { linea_solo_subir() } else { super::preparacion::reescribir_rutas_target(&crate::cita::unir(comando), &seguro) };
    let remoto = script_colab_shell_con(id, &dir_local, colab_w.jobs, "", "", &linea, &bloque_traer(descargas));
    let dest = DestinoColab { dir_remoto: &ctx.ajustes.dir_remoto, id, dir_local: &dir_local, hermanas: &hermanas, exclusiones: &excl, servir_ref: servir_ref_en_run(&excl), dist: None };
    let script = script_dev66_con(&dest, &colab_w, &remoto, timeout_s, stall_efectivo(None, ctx.taller.overflow.stall_s));
    let mut cmd = ssh_taller(&ctx.ajustes.host);
    cmd.arg(format!("bash -lc {}", cita(&script)));
    let inicio = Instant::now();
    eprintln!("[sentinela -> {} (colab) | run --colab | 0 bytes SSD]", colab_w.id);
    let (codigo, cola, linea_max_salida, traer_ok) = match transmitir_run(cmd, salida, descargas) {
        Ok(v) => v,
        Err(()) => return SalidaRun { rc: 2, clase: Clase::Infra, causa: "no se pudo transmitir la salida".to_owned(), detalle: Vec::new() },
    };
    super::creditos::guardar_colab_si_presente(&cola);
    let dur = inicio.elapsed().as_secs();
    let boot_s = extraer_marcador_u64(&cola, "__SENTINELA_COLAB_BOOT__=").unwrap_or(0);
    let bytes = bytes_subidos(&cola);
    let upload_s = extraer_marcador_u64(&cola, "__SENTINELA_COLAB_UPLOAD_S__=").unwrap_or(0);
    let cache_s = extraer_marcador_u64(&cola, "__SENTINELA_COLAB_CACHE_S__=").unwrap_or(0);
    registrar_glibc_vm(&colab_w.id, id, &cola);
    let clase = clasificar_salida_colab(codigo, &cola);
    // SG-221: un comando verde con una descarga fallida no puede devolver 0.
    let clase = if !traer_ok && matches!(clase, Clase::Codigo(0)) { Clase::Codigo(1) } else { clase };
    if solo_subir && matches!(clase, Clase::Codigo(0)) {
        eprintln!("sentinela run --colab: {id} subido a /content/ws/{} en {} (sin ejecutar comando)", dir_local.replace('\'', ""), colab_w.id);
    }
    // SG-149: un resultado real del comando (aunque sea error de codigo) demuestra que el worker
    // funciona y limpia el cooldown que pudo dejar un infra transitorio anterior.
    if matches!(clase, Clase::Codigo(_)) {
        super::estado::anota_resultado(&colab_w.id, true, ctx.taller.overflow.cooldown_fallos, ctx.taller.overflow.cooldown_s);
    }
    // SG-95: el resultado de run --colab lleva la causa (npm infra sin texto era indiagnosticable).
    let causa = super::preparacion::causa_en_cola(&cola);
    let base_run = match &clase { Clase::Codigo(0) if solo_subir => "subido".to_owned(), Clase::Codigo(0) => "ejecutado".to_owned(), Clase::Codigo(n) => format!("error:{n}:{causa}"), Clase::Infra => format!("infra:{causa}"), Clase::CuotaAgotada => "cuota-agotada".to_owned() };
    let resultado_run = if linea_max_salida > 1_000_000 { format!("{base_run}:aviso-salida-grande:linea_max={linea_max_salida}") } else { base_run };
    let subir_cmd = ["subir".to_owned()];
    let cmd_ref: &[String] = if solo_subir { &subir_cmd } else { comando };
    super::estado::registrar_run(&colab_w, id, cmd_ref, &resultado_run, super::estado::TelemetriaColab { total_s: dur, boot_s, bytes, upload_s, cache_s });
    // SG-131: el infra de run abre cooldown (como el despacho) y, si queda otro worker viable,
    // se reintenta alli en vez de devolver 1 con el pool entero disponible.
    if matches!(clase, Clase::Infra) {
        super::estado::anota_resultado(&colab_w.id, false, ctx.taller.overflow.cooldown_fallos, ctx.taller.overflow.cooldown_s);
        if super::colab_cli::hay_otro_worker_viable(&colab_ws, &probados, &colab_w.id, vivas) {
            eprintln!("sentinela run --colab: {} fallo por infraestructura; reintento en el siguiente worker", colab_w.id);
            let mut probados = probados;
            probados.push(colab_w.id.clone());
            // SG-149: soltar el slot antes de reintentar; si no, el reintento retenia los dos.
            drop(_slot);
            return correr_run_en_colab_int(ctx, id, raiz, comando, salida, gpu, vivas, probados, solo_subir, descargas);
        }
    }
    let detalle = if matches!(clase, Clase::Codigo(n) if n != 0) { super::preparacion::detalle_de_error(&cola, 12) } else { Vec::new() };
    SalidaRun { rc: registrar_motor_run(&colab_w, id, &cmd_ref.join(" "), clase, &causa, dur), clase, causa, detalle }
}


// Destino, trabajador y plan ya vienen agrupados; partir la firma escondería el contrato de la plantilla (SG-76).
fn script_dev66(dest: &DestinoColab<'_>, w: &TrabajadorOverflow, plan: &Plan, timeout_s: u64, stall_s: u64) -> String {
    let remoto = script_colab_remoto_con(&plan.id, dest.dir_local, w.jobs, plan, dest.dist);
    script_dev66_con(dest, w, &remoto, timeout_s, stall_s)
}

struct DestinoColab<'a> {
    dir_remoto: &'a str,
    id: &'a str,
    dir_local: &'a str,
    hermanas: &'a [String],
    exclusiones: &'a [String],
    servir_ref: bool,
    dist: Option<&'a str>,
}

fn script_dev66_con(dest: &DestinoColab<'_>, w: &TrabajadorOverflow, remoto: &str, timeout_s: u64, stall_s: u64) -> String {
    let sesion = if w.maquina.is_empty() { SESION_DEFECTO } else { w.maquina.as_str() };
    let mut excl = String::new();
    for p in dest.exclusiones {
        excl.push_str(&format!(" --exclude={}", cita(p)));
    }
    let mut tops = vec![cita(dest.dir_local)];
    for h in dest.hermanas { tops.push(cita(h)); }
    let tops_txt = tops.join(" ");
    let b64_remoto = base64_ascii(remoto.as_bytes());
    let capa_ref = if dest.servir_ref {
        let dir_ref = format!("{}/ref", dest.dir_local);
        let ref_abs = cita(&format!("{}/{}", dest.dir_remoto.trim_end_matches('/'), dir_ref));
        let ref_rel = cita(&dir_ref);
        format!("REFTAR=\"/tmp/sentinela-colab-ref-{id_s}_$$.tar.gz\"; if [ -d {ref_abs} ]; then tar -cf - --sort=name --directory={} {ref_rel} | gzip -n > \"$REFTAR\"; RSHA=$(sha256sum \"$REFTAR\" | cut -d' ' -f1); echo \"__SENTINELA_COLAB_REF_SHA__=$RSHA\"; R0=$(date +%s); RB=$(stat -c%s \"$REFTAR\"); SUBER=1; if [ -f \"$BASE/colab-ref-{ses_lock}.sha\" ] && [ \"$(cat \"$BASE/colab-ref-{ses_lock}.sha\")\" = \"$RSHA\" ] && [ \"$RB\" -ge 5242880 ]; then printf \"!bash -lc 'test -f /content/ref.tar.gz && test -f /content/.sentinela-ref-%s.ok && echo SENTINELA_REF_OK'\\n\" \"$RSHA\" | timeout 120 colab exec -s {ses} --timeout 0 2>/dev/null | grep -q SENTINELA_REF_OK && SUBER=0; fi; if [ \"$RB\" -lt 5242880 ]; then SUBER=1; fi; if [ \"$SUBER\" = 1 ]; then if ! colab upload -s {ses} \"$REFTAR\" /content/ref.tar.gz >/dev/null 2>&1; then crear && colab upload -s {ses} \"$REFTAR\" /content/ref.tar.gz >/dev/null 2>&1; fi; fi; echo \"__SENTINELA_COLAB_REF_S__=$(( $(date +%s) - R0 ))\"; echo \"$RSHA\" > \"$BASE/colab-ref-{ses_lock}.sha\"; rm -f \"$REFTAR\"; fi; ", cita(dest.dir_remoto), id_s = super::estado::sanitiza_segmento(dest.id), ses_lock = super::estado::sanitiza_segmento(sesion), ses = cita(sesion))
    } else { String::new() };
    let capa_dist = dest.dist.map(|d| capa_dist_subida(dest.dir_remoto, dest.dir_local, dest.id, sesion, d)).unwrap_or_default();
    // SG-72 REV-16/37: la plantilla `dev66` vive en `scripts/colab-dev66.sh` con marcadores `%%…%%`.
    let crear_flags = match w.gpu.as_deref().map(str::trim).filter(|g| !g.is_empty()) {
        Some(g) => format!("--gpu {}", cita(g)),
        None => "--high-mem".to_owned(),
    };
    let plantilla = include_str!("../../../../scripts/colab-dev66.sh");
    plantilla
        .replace("%%ENV_COLAB%%", &format!("{ENV_COLAB} SENTINELA_COLAB_STALL_S={stall_s}"))
        .replace("%%DIR_REMOTO%%", &cita(dest.dir_remoto))
        .replace("%%excl%%", &excl)
        .replace("%%tops_txt%%", &tops_txt)
        .replace("%%capa_ref%%", &capa_ref)
        .replace("%%capa_dist%%", &capa_dist)
        .replace("%%timeout_s%%", &timeout_s.to_string())
        .replace("%%b64%%", &cita(&b64_remoto))
        .replace("%%id_s%%", &super::estado::sanitiza_segmento(dest.id))
        .replace("%%ses%%", &cita(sesion))
        .replace("%%ses_lock%%", &super::estado::sanitiza_segmento(sesion))
        .replace("%%crear_flags%%", &crear_flags)
        .to_owned()
}

/// Script puro ejecutado dentro de la VM Colab (CPU High-RAM u GPU según el trabajador).
#[cfg(test)]
pub(crate) fn script_colab_remoto(id: &str, dir_local: &str, jobs: u64, plan: &Plan) -> String {
    script_colab_remoto_con(id, dir_local, jobs, plan, None)
}

/// SG-208: `dist` = carpeta `[build].distFront` que viaja en capa aparte (los ignores la sacan del tar).
pub(crate) fn script_colab_remoto_con(id: &str, dir_local: &str, jobs: u64, plan: &Plan, dist: Option<&str>) -> String {
    let es_xwin = plan.args.iter().any(|a| a == "xwin" || a.contains("x86_64-pc-windows"));
    let sqlx = if plan.raiz.join(".sqlx").is_dir() { "export SQLX_OFFLINE=true; " } else { "" };
    let entorno = format!("{sqlx}{}", entorno_plan(plan));
    let args = plan.args.iter().map(|a| cita(a)).collect::<Vec<_>>().join(" ");
        // SG-72 REV-30: `lld`/`llvm`/`clang` vienen de apt de la imagen Ubuntu 24.04 de la VM (sin pin: la imagen manda); Node, rustup y cargo-xwin van fijados con sha/version arriba/abajo.
    let xwin_setup = if es_xwin {
        super::preparacion::xwin_setup()
    } else {
        // SG-65: en Colab tambien ld.lld en builds Linux (xwin usa su propio enlazador arriba).
        "command -v ld.lld >/dev/null 2>&1 && export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS=\"-C link-arg=-fuse-ld=lld\"; "
    };
    let clippy_setup = if plan.args.iter().take(2).any(|a| a == "clippy") {
        "rustup component add clippy >/dev/null 2>&1 || /content/cargo/bin/rustup component add clippy >/dev/null 2>&1 || true; "
    } else { "" };
    // SG-95: targets del plan (wasm32 siempre) instalados una vez por VM, sin red si ya estan.
    let targets_setup = super::preparacion::targets_de_plan(&plan.args).iter().map(|t| format!("rustup target list --installed 2>/dev/null | grep -qx {t} || rustup target add {t} >/dev/null 2>&1 || true; ")).collect::<String>();
    let prefijo = dist.map(|d| capa_dist_cmd(id, dir_local, d)).unwrap_or_default();
    script_colab_shell(id, dir_local, jobs, &format!("{xwin_setup}{clippy_setup}{targets_setup}"), &entorno, &format!("{prefijo}cargo {args}"))
}

/// SG-221: bloque de la celda que baja los archivos de `--traer` en trozos base64 de 1 MiB.
///
/// Corre tras el comando y solo si terminó en 0 (un build fallido no debe bajar artefactos viejos);
/// cada trozo va como una línea suelta que `transmitir_con_traer` decodifica al vuelo al destino local.
fn bloque_traer(descargas: &[super::Descarga]) -> String {
    if descargas.is_empty() { return String::new(); }
    let mut s = String::from("if [ \"$RC\" = 0 ]; then ");
    for (i, d) in descargas.iter().enumerate() {
        let remoto = cita(&d.remoto);
        s.push_str(&format!(
            "F={remoto}; if [ -f \"$F\" ]; then S=$(stat -c %s \"$F\"); H=$(sha256sum \"$F\" | cut -d' ' -f1); echo \"__SENTINELA_COLAB_TRAER__=INI {i} $S $H\"; base64 -w 1048576 \"$F\"; echo \"__SENTINELA_COLAB_TRAER__=FIN {i}\"; else echo \"__SENTINELA_COLAB_TRAER__=ERR {i} no existe en la VM\"; fi; "
        ));
    }
    s.push_str("fi; ");
    s
}

fn script_colab_shell(id: &str, dir_local: &str, jobs: u64, xwin_setup: &str, sqlx: &str, cmd_linea: &str) -> String {
    script_colab_shell_con(id, dir_local, jobs, xwin_setup, sqlx, cmd_linea, "")
}

/// SG-221: como `script_colab_shell` con el bloque `traer` (`--traer`) al final de la celda.
fn script_colab_shell_con(id: &str, dir_local: &str, jobs: u64, xwin_setup: &str, sqlx: &str, cmd_linea: &str, traer: &str) -> String {
    let seguro = super::estado::sanitiza_segmento(id);
    let dir = dir_local.replace('\'', "");
    format!("!bash -lc {}", cita(&format!("{}{}", celda_preambulo(&seguro, jobs, xwin_setup, sqlx), celda_cierre(&dir, cmd_linea, traer))))
}

fn celda_preambulo(seguro: &str, jobs: u64, xwin_setup: &str, sqlx: &str) -> String {
    format!(
            "set -o pipefail; mkdir -p /content/cargo /content/rustup /content/target /content/ws /tmp; \
             export CARGO_HOME=/content/cargo RUSTUP_HOME=/content/rustup \
                    PATH=/content/target/{seguro}/release-rapido:/content/target/{seguro}/release:/content/node22/bin:/content/cargo/bin:$PATH \
                    CARGO_TARGET_DIR=/content/target/{seguro} TMPDIR=/tmp RUSTC_WRAPPER= CARGO_BUILD_JOBS={jobs} \
                    NO_COLOR=1 CARGO_TERM_PROGRESS_WHEN=never CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_INCREMENTAL=0; \
             {bootstrap}\
             echo \"[colab-prep] xwin/sqlx\" >&2; {xwin_setup}{sqlx}"
        , bootstrap = celda_bootstrap()
    )
}

fn celda_bootstrap() -> String {
             "echo \"[colab-prep] base\" >&2; \
             echo \"[colab-prep] node\" >&2; if [ ! -x /content/node22/bin/node ] && ! command -v node >/dev/null 2>&1; then mkdir -p /content/node22; curl -sL https://nodejs.org/dist/v22.14.0/node-v22.14.0-linux-x64.tar.gz -o /tmp/node22.tar.gz && echo \"9d942932535988091034dc94cc5f42b6dc8784d6366df3a36c4c9ccb3996f0c2  /tmp/node22.tar.gz\" | sha256sum -c - >/dev/null && tar -xzf /tmp/node22.tar.gz -C /content/node22 --strip-components=1; fi; \
             echo \"[colab-prep] rustup\" >&2; if [ ! -x /content/cargo/bin/cargo ]; then \
               if [ -f /content/drive/MyDrive/sentinela-colab/cargo-cache.tar ]; then \
                 tar -xf /content/drive/MyDrive/sentinela-colab/cargo-cache.tar -C /content >/dev/null 2>&1 || true; \
               fi; \
               if [ ! -x /content/cargo/bin/cargo ]; then \
                 curl -sSf https://sh.rustup.rs | sh -s -- -y --no-modify-path --profile minimal --default-toolchain 1.96.0 >/dev/null 2>&1; \
               fi; \
             fi;".to_owned()
}

fn celda_cierre(dir: &str, cmd_linea: &str, traer: &str) -> String {
    format!(
             "echo \"[colab-prep] src\" >&2; SHA_R=$(sha256sum /content/src.tar.gz 2>/dev/null | cut -d' ' -f1); if [ -n \"$SHA_R\" ] && [ -f \"/content/.sentinela-src-$SHA_R.ok\" ] && [ -d \"/content/ws/{dir}\" ]; then echo \"__SENTINELA_COLAB_SRC_CACHE__=1\" >&2; else rm -rf /content/ws/{dir}; tar -xzf /content/src.tar.gz -C /content/ws && touch \"/content/.sentinela-src-$SHA_R.ok\"; fi; \
             echo \"[colab-prep] ref\" >&2; if [ -f /content/ref.tar.gz ]; then RSHA_R=$(sha256sum /content/ref.tar.gz 2>/dev/null | cut -d' ' -f1); if [ -n \"$RSHA_R\" ] && {{ [ ! -f \"/content/.sentinela-ref-$RSHA_R.ok\" ] || [ ! -d \"/content/ws/{dir}/ref\" ]; }}; then rm -rf /content/ws/{dir}/ref; tar -xzf /content/ref.tar.gz -C /content/ws && touch \"/content/.sentinela-ref-$RSHA_R.ok\" && echo \"__SENTINELA_COLAB_REF_EXTRACT__=1\" >&2; fi; fi; \
             echo \"__SENTINELA_COLAB_GLIBC__=$(ldd --version 2>/dev/null | head -1)\" >&2; \
             echo \"[colab-prep] cmd\" >&2; cd /content/ws/{dir} && {{ : > /tmp/sentinela-out; rm -f /tmp/sentinela-rc; {{ {cmd_linea} 2>&1 | tee /tmp/sentinela-out; }} & CMD_PID=$!; ( S=; trap 'kill $S 2>/dev/null; exit 0' TERM; while kill -0 $CMD_PID 2>/dev/null; do sleep 30 & S=$!; wait $S; echo \"[colab] vivo: el comando sigue ($SECONDSs)\" >&2; done ) & LATIDO=$!; wait $CMD_PID; RC=$?; kill $LATIDO 2>/dev/null; wait $LATIDO 2>/dev/null; echo \"$RC\" > /tmp/sentinela-rc; echo \"__SENTINELA_COLAB_RC__=$RC\" >&2; {traer}}}"
    )
}

#[cfg(test)]
pub(crate) fn pruebas_plan_xwin() -> Plan {
    Plan {
        id: "sentinela".into(),
        raiz: std::path::PathBuf::from("/tmp/sentinela"),
        rutas: crate::rutas::Rutas { dir_remoto: String::new(), dir_logs: String::new(), target: String::new() },
        args: vec!["xwin".into(), "build".into()],
        env: Vec::new(),
        prepath: Vec::new(),
        nombre_bd: None,
        base_bd: None,
        semilla: None, stall_s: None,
    }
}

#[cfg(test)]
#[path = "colab_pruebas.rs"]
mod pruebas;
