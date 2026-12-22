//! Overflow a trabajadores efímeros (SG-23, fases F2/F3): cuando la 66 está ocupada
//! (sentinela heavy sale con 76 en modo sin-espera), el trabajo de iteración se desborda a una
//! caja SSH persistente (Clase A) y vuelve; si todo falla, se encola en la 66 como siempre.
//!
//! [por que el ejecutor captura y retransmite] Clasificar el fallo (código vs infraestructura)
//! exige ver la salida; se lee línea a línea y se imprime al momento, acumulando solo la cola
//! para buscar marcadores. La ventana de gracia al pausar es un proceso hijo desacoplado: el
//! usuario recupera su terminal en cuanto el job termina.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::cita::cita;
use crate::contexto::Contexto;
use crate::paquete::cargo::Plan;
use crate::taller::{OverflowCfg, TrabajadorOverflow};
use crate::transporte;
pub mod colab;
pub mod creditos;
mod estado;
mod hermanas;
use estado::{Slot, anota_cuota_agotada, anota_resultado, en_cooldown, leer_env, registrar, registrar_suelto, sanitiza_segmento};
use hermanas::{hermanas_de, hermanas_no_soportadas};

/// Código dedicado de sentinela heavy en modo sin-espera: taller ocupado y desbordable.
pub const CODIGO_DESBORDABLE: i32 = 76;
/// Exclusiones fijas de seguridad, además de las de la config (sync.ignorar y familia).
const EXCLUSIONES_FIJAS: &[&str] = &[
    "target", ".git", "node_modules", ".env", ".env.*", "*.pem", "*.key",
    "config/settings.json", "Agente/usuario",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Clase {
    Codigo(i32),
    Infra,
    CuotaAgotada,
}

/// Punto de entrada desde paquete::cargo::intentar: si el overflow no aplica, None y el
/// camino normal no se toca. Si aplica, prueba primero la 66 en modo sin-espera (atómico):
/// cualquier código distinto de 76 es el resultado definitivo; con 76 recorre el roster.
pub(crate) fn despachar(ctx: &Contexto, plan: &Plan, orden_sin_espera: &str) -> Option<anyhow::Result<i32>> {
    if !apto(ctx, plan) { return None; }
    let cfg = &ctx.taller.overflow;
    // E3 + K2: release, xwin, --ignored o target frio van directo al pool rapido (colab-1 primero).
    let es_release = plan.args.first().map(String::as_str) == Some("build")
        && plan.args.iter().any(|a| a == "--release");
    let es_ignored = plan.args.iter().any(|a| a == "--ignored" || a == "--include-ignored");
    let es_xwin = plan.args.iter().any(|a| a == "xwin" || a.contains("x86_64-pc-windows"));
    let mut motivo = if es_release { "--release" } else if es_ignored { "--ignored" } else if es_xwin { "xwin" } else { "cola-66" };
    if !es_release && !es_ignored && !es_xwin && !target_frio(ctx, plan) {
        let probe = match transporte::correr_heredando(&ctx.ajustes, orden_sin_espera) {
            Ok(c) => c,
            Err(_) => return None,
        };
        if probe != CODIGO_DESBORDABLE {
            return if probe == 255 { None } else { Some(Ok(probe)) };
        }
    } else if !es_release && !es_ignored && !es_xwin {
        motivo = "target-frio";
    }
    eprintln!("sentinela cargo: taller ocupado o carga pesada ({motivo}); enrutando al pool...");
    let inicio = Instant::now();
    let mut roster: Vec<&TrabajadorOverflow> = cfg.trabajadores.iter().collect();
    roster.sort_by_key(|w| w.prioridad);
    let cmd_txt = plan.args.join(" ");
    for w in roster {
        if !apto_trabajador(w, plan) { continue; }
        if en_cooldown(&w.id) { registrar(w, plan, "saltado-cooldown", 0, 0, 0); continue; }
        let Some(_slot) = Slot::tomar(&w.id) else {
            registrar(w, plan, "saltado-ocupado", 0, 0, 0);
            continue;
        };
        eprintln!("[sentinela -> {} ({}) | {motivo} | 0 bytes SSD]", w.id, w.tipo);
        match ejecutar_en(ctx, plan, w, cfg) {
            Ok(Clase::Codigo(n)) => {
                anota_resultado(&w.id, true);
                let dur = inicio.elapsed().as_secs();
                registrar(w, plan, "codigo", dur, 0, 0);
                let res = if n == 0 { "ok".to_owned() } else { format!("error:{n}") };
                crate::uso::registrar_motor(&w.id, &plan.id, &cmd_txt, &res, dur, 0, 0, cu_estimado(w, dur));
                return Some(Ok(n));
            }
            Ok(Clase::Infra) => {
                anota_resultado(&w.id, false);
                let dur = inicio.elapsed().as_secs();
                registrar(w, plan, "infra", dur, 0, 0);
                crate::uso::registrar_motor(&w.id, &plan.id, &cmd_txt, "infra", dur, 0, 0, cu_estimado(w, dur));
            }
            Ok(Clase::CuotaAgotada) => {
                anota_cuota_agotada(&w.id);
                let dur = inicio.elapsed().as_secs();
                registrar(w, plan, "cuota-agotada", dur, 0, 0);
                crate::uso::registrar_motor(&w.id, &plan.id, &cmd_txt, "cuota-agotada", dur, 0, 0, cu_estimado(w, dur));
                eprintln!("sentinela cargo: {} sin cuota; pausa 2 h y salta al siguiente motor", w.id);
            }
            Err(e) => {
                let msg = format!("{e}");
                if es_cuota_agotada(&msg) { anota_cuota_agotada(&w.id); } else { anota_resultado(&w.id, false); }
                let dur = inicio.elapsed().as_secs();
                registrar(w, plan, &format!("infra:{e}"), dur, 0, 0);
                crate::uso::registrar_motor(&w.id, &plan.id, &cmd_txt, "infra", dur, 0, 0, cu_estimado(w, dur));
                eprintln!("sentinela cargo: trabajador {} no disponible ({e}); siguiente", w.id);
            }
        }
    }
    let dur = inicio.elapsed().as_secs();
    registrar_suelto(plan, "reencolado-66", dur);
    crate::uso::registrar_motor("pool", &plan.id, &cmd_txt, "reencolado", dur, 0, 0, 0.0);
    None
}

fn es_cuota_agotada(texto: &str) -> bool {
    let l = texto.to_ascii_lowercase();
    ["insufficient", "quota", "compute units", "billing", "limit exceeded", "usage limit"]
        .iter().any(|p| l.contains(p))
}

fn cu_estimado(w: &TrabajadorOverflow, dur_s: u64) -> f64 {
    if w.tipo == "colab" { (dur_s as f64) * colab::CU_POR_HORA / 3600.0 } else { 0.0 }
}

/// E3: true si el target remoto del proyecto no existe (build frio: la 66 lo paga caro).
fn target_frio(ctx: &Contexto, plan: &Plan) -> bool {
    let orden = format!("test -d {}", cita(&plan.rutas.target));
    transporte::correr_heredando(&ctx.ajustes, &orden).is_ok_and(|c| c == 1)
}

fn apto(ctx: &Contexto, plan: &Plan) -> bool {
    let cfg = &ctx.taller.overflow;
    if !cfg.activo || cfg.trabajadores.is_empty() || cfg.excluir.contains(&plan.id) { return false; }
    if !soporta_subcomando(&cfg.trabajadores, plan) { return false; }
    if plan.nombre_bd.is_some() { return false; }
    let toml = std::fs::read_to_string(plan.raiz.join("Cargo.toml")).unwrap_or_default();
    if toml.contains("sqlx") && !crate::cargo::es_sqlx_offline(&plan.raiz) { return false; }
    if hermanas_no_soportadas(&plan.raiz) { return false; }
    true
}

fn soporta_subcomando(trabajadores: &[TrabajadorOverflow], plan: &Plan) -> bool {
    let sub = plan.args.first().map(String::as_str).unwrap_or("");
    if sub == "xwin" {
        let xsub = plan.args.get(1).map(String::as_str).unwrap_or("");
        if !matches!(xsub, "check" | "clippy" | "build" | "test") { return false; }
        if xsub == "test" && !crate::cargo::tiene_filtro(&plan.args[2..]) { return false; }
        return trabajadores.iter().any(|w| apto_trabajador(w, plan));
    }
    let es_release = sub == "build" && plan.args.iter().any(|a| a == "--release");
    if !matches!(sub, "check" | "clippy" | "build" | "test") { return false; }
    if sub == "build" && !es_release { return false; }
    !(sub == "test" && !crate::cargo::tiene_filtro(&plan.args[1..]))
}

/// Capacidades por trabajador: solo `colab` soporta `cargo xwin` sobre árbol local.
pub(crate) fn apto_trabajador(w: &TrabajadorOverflow, plan: &Plan) -> bool {
    let es_xwin = plan.args.iter().any(|a| a == "xwin" || a.contains("x86_64-pc-windows"));
    if es_xwin { return w.tipo == "colab"; }
    true
}

fn ejecutar_en(ctx: &Contexto, plan: &Plan, w: &TrabajadorOverflow, cfg: &OverflowCfg) -> anyhow::Result<Clase> {
    if w.tipo == "colab" {
        let mut excl: Vec<String> = EXCLUSIONES_FIJAS.iter().map(|s| (*s).to_owned()).collect();
        for p in ctx.taller.ignores(&plan.id) { excl.push(p.trim_matches('/').to_owned()); }
        let hermanas = hermanas_de(&plan.raiz);
        let timeout_s = w.timeout_s.unwrap_or(cfg.timeout_s);
        let (clase, dur_s, boot_s, bytes) = colab::ejecutar_en_colab(ctx, plan, w, &excl, &hermanas, timeout_s)?;
        registrar(w, plan, "ejecutado", dur_s, boot_s, bytes);
        return Ok(clase);
    }
    let env = leer_env(&w.tipo);
    let inicio = Instant::now();
    despertar(w, &env)?;
    let boot_s = inicio.elapsed().as_secs();
    // Tras despertar, la pausa desacoplada va siempre (tambien si algo falla a mitad):
    // una VM olvidada despierta quema cuota.
    let resultado = (|| -> anyhow::Result<Clase> {
        let mut libre_gb = preflight(w, &env)?;
        if libre_gb < w.min_libre_gb {
            libre_gb = preflight(w, &env)?;
            if libre_gb < w.min_libre_gb { anyhow::bail!("disco en {}: {libre_gb} GB tras podar", w.id); }
        }
        // El scp de destino exige el directorio: se crea antes de transferir (en frío no existe).
        let _ = correr_script(w, &env, &format!("mkdir -p {}", cita(&w.workspace_dir)));
        let tar = empaquetar(ctx, plan, &w.id)?;
        let bytes = std::fs::metadata(&tar).map(|m| m.len()).unwrap_or(0);
        let subido = transferir(w, &env, &tar);
        let _ = std::fs::remove_file(&tar);
        subido?;
        let timeout_s = w.timeout_s.unwrap_or(cfg.timeout_s);
        let (codigo, cola) = correr_remoto(w, &env, plan, timeout_s)?;
        registrar(w, plan, "ejecutado", inicio.elapsed().as_secs(), boot_s, bytes);
        Ok(clasificar(codigo, &cola))
    })();
    pausar_despues(w, &env);
    resultado
}

fn clasificar(codigo: i32, cola: &str) -> Clase {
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

fn despertar(w: &TrabajadorOverflow, env: &BTreeMap<String, String>) -> anyhow::Result<()> {
    match w.tipo.as_str() {
        "freestyle" => {
            let (mut cmd, _) = freestyle_cmd(env);
            cmd.args(["vm", "start", &w.maquina]).stdout(Stdio::null()).stderr(Stdio::null());
            let _ = cmd.status();
            // Pausa fiable: timeout de inactividad en la VM (el hijo desacoplado puede morir con la sesion).
            let (mut upd, _) = freestyle_cmd(env);
            let _ = upd.args(["vm", "update", &w.maquina, "--idle-timeout-seconds", "120"]).stdout(Stdio::null()).stderr(Stdio::null()).status();
            if freestyle_en_marcha(w, env) { return Ok(()); }
            anyhow::bail!("freestyle {} no llegó a running", w.maquina)
        }
        "instabox" => {
            instabox_destino(env)?;
            // E2: con INSTABOX_API_KEY se pide resume por API y se sondea ssh hasta 60 s;
            // sin clave se conserva la sonda ssh (si esta dormida, el despachador salta al siguiente).
            if env.contains_key("INSTABOX_API_KEY") { let _ = instabox_api(w, env, "resume"); }
            for _ in 0..30 {
                let codigo = ssh_cmd(env).arg("true").stdout(Stdio::null()).stderr(Stdio::null()).status()
                    .map(|s| s.code().unwrap_or(1)).unwrap_or(1);
                if codigo == 0 { return Ok(()); }
                std::thread::sleep(Duration::from_secs(2));
            }
            anyhow::bail!("instabox no responde por SSH tras resume (clave ausente o maquina dormida)")
        }
        otro => anyhow::bail!("tipo de trabajador desconocido: {otro}"),
    }
}

/// Sondea `vm get` hasta que la VM este running (30 intentos, 2 s).
fn freestyle_en_marcha(w: &TrabajadorOverflow, env: &BTreeMap<String, String>) -> bool {
    for _ in 0..30 {
        let (mut cmd, _) = freestyle_cmd(env);
        let out = cmd.args(["--output", "json", "vm", "get", &w.maquina]).output();
        let en_marcha = out.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains("\"running\""));
        if en_marcha { return true; }
        std::thread::sleep(Duration::from_secs(2));
    }
    false
}
fn instabox_id<'a>(w: &'a TrabajadorOverflow, env: &'a BTreeMap<String, String>) -> &'a str {
    env.get("INSTABOX_MACHINE_ID").map(String::as_str).filter(|s| !s.is_empty()).unwrap_or(&w.maquina)
}

fn idempotency_key(accion: &str) -> String {
    let ns = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("sentinela-{accion}-{ns}")
}

fn pausar_despues(w: &TrabajadorOverflow, env: &BTreeMap<String, String>) {
    if w.tipo == "instabox" {
        // Suspend desacoplado (10 s de gracia): requiere ID de maquina e Idempotency-Key.
        if let Some(clave) = env.get("INSTABOX_API_KEY") {
            let id = instabox_id(w, env);
            let idem = idempotency_key("suspend");
            let url = format!("https://api.instabox.sh/v1/machines/{id}/suspend");
            let mut cmd = if cfg!(windows) {
                let mut c = Command::new("cmd");
                c.args(["/C", &format!("timeout /t 10 /nobreak >nul && curl.exe -s -o NUL -X POST -H \"X-API-Key: %INSTABOX_API_KEY%\" -H \"Idempotency-Key: {idem}\" {url}")]);
                c
            } else {
                let mut c = Command::new("sh");
                c.args(["-c", &format!("sleep 10; curl -s -o /dev/null -X POST -H \"X-API-Key: $INSTABOX_API_KEY\" -H \"Idempotency-Key: {idem}\" {url}")]);
                c
            };
            let _ = cmd.env("INSTABOX_API_KEY", clave).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
        }
        return;
    }
    if w.tipo != "freestyle" { return; }
    let clave = match env.get("FREESTYLE_API_KEY") { Some(k) => k.clone(), None => return };
    let orden = format!("npx -y freestyle@latest vm pause {}", cita(&w.maquina));
    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", &format!("timeout /t 10 /nobreak >nul && {orden}")]);
        c
    } else {
        let mut c = Command::new("sh");
        c.args(["-c", &format!("sleep 10; {orden}")]);
        c
    };
    let _ = cmd.env("FREESTYLE_API_KEY", clave).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

fn preflight(w: &TrabajadorOverflow, env: &BTreeMap<String, String>) -> anyhow::Result<u64> {
    let script = format!(
        "find {} -mindepth 1 -maxdepth 1 -mtime +7 -exec rm -rf {{}} + 2>/dev/null; df -BG --output=avail {} | tail -1",
        cita(&w.target_dir), cita(&w.tmp_dir));
    let (codigo, cola) = correr_script(w, env, &script)?;
    if codigo != 0 { anyhow::bail!("preflight en {} salió {codigo}", w.id); }
    extraer_disponible(&cola).ok_or_else(|| anyhow::anyhow!(
        "preflight en {} sin número legible (cola={:?})", w.id,
        &cola[cola.len().saturating_sub(200)..]))
}


/// GB disponibles en la salida del preflight: el ultimo token entero de la salida (la
/// envoltura del ejecutor puede traer texto tras el numero de `df`).
fn extraer_disponible(salida: &str) -> Option<u64> {
    salida.split_whitespace().rev().find_map(|t| t.trim_end_matches(|c: char| !c.is_ascii_digit()).parse().ok())
}

fn empaquetar(ctx: &Contexto, plan: &Plan, trabajador: &str) -> anyhow::Result<PathBuf> {
    let nombre = sanitiza_segmento(&format!("sentinela-overflow-{trabajador}-{}.tar.gz", plan.id));
    let destino = ruta_tar_temporal(ctx, &nombre);
    let mut cmd = Command::new("tar");
    cmd.arg("-czf").arg(&destino);
    let dir_proy = plan.raiz.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| plan.id.clone());
    let mut tops_excl = vec![dir_proy.clone()];
    tops_excl.extend(hermanas_de(&plan.raiz));
    for p in EXCLUSIONES_FIJAS {
        if p.contains('/') { for top in &tops_excl { cmd.arg(format!("--exclude={top}/{p}")); } }
        cmd.arg(format!("--exclude={p}"));
    }
    for p in ctx.taller.ignores(&plan.id) { cmd.arg(format!("--exclude={}", p.trim_matches('/'))); }
    let padre = plan.raiz.parent().ok_or_else(|| anyhow::anyhow!("el proyecto no tiene carpeta padre"))?;
    let dir_proy = plan.raiz.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| plan.id.clone());
    let mut tops = vec![dir_proy];
    tops.extend(hermanas_de(&plan.raiz));
    cmd.arg("-C").arg(padre);
    for top in &tops { cmd.arg(top); }
    let out = cmd.output().map_err(|e| anyhow::anyhow!("no se pudo abrir tar: {e}"))?;
    if !out.status.success() {
        anyhow::bail!("tar del árbol salió {}: {}", out.status, String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(destino)
}

/// K1 anti-desgaste SSD: escribe el `.tar.gz` temporal en `R:\tmp` si la sesión RAM está activa.
fn ruta_tar_temporal(ctx: &Contexto, nombre: &str) -> PathBuf {
    let limpio = sanitiza_segmento(nombre);
    if crate::ram::sesion_activa(&ctx.taller.local_ram) {
        let dir = PathBuf::from(&ctx.taller.local_ram.letra).join("tmp");
        let _ = std::fs::create_dir_all(&dir);
        return crate::ruta::dentro(&dir, &limpio);
    }
    crate::ruta::dentro(&std::env::temp_dir(), &limpio)
}

fn transferir(w: &TrabajadorOverflow, env: &BTreeMap<String, String>, tar: &Path) -> anyhow::Result<()> {
    match w.tipo.as_str() {
        "freestyle" => {
            let (mut cmd, _) = freestyle_cmd(env);
            let destino = format!("{}:{}/src.tar.gz", w.maquina, w.workspace_dir.trim_end_matches('/'));
            // La CLI lee `C:\...` como ruta de VM (los dos puntos): se copia con nombre relativo.
            let nombre = tar.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if let Some(padre) = tar.parent() { cmd.current_dir(padre); }
            let st = cmd.args(["vm", "scp", &nombre, &destino])
                .stdout(Stdio::null()).stderr(Stdio::null()).status()
                .map_err(|e| anyhow::anyhow!("scp de freestyle: {e}"))?;
            if st.success() { Ok(()) } else { anyhow::bail!("scp de freestyle salió {st}") }
        }
        "instabox" => {
            let (host, user, port) = instabox_destino(env)?;
            let destino = format!("{user}@{host}:/data/workspace/src.tar.gz");
            let st = Command::new("scp").args(["-P", &port, "-o", "BatchMode=yes", "-o", "ConnectTimeout=20"])
                .arg(tar).arg(&destino).stdout(Stdio::null()).stderr(Stdio::null()).status()
                .map_err(|e| anyhow::anyhow!("scp de instabox: {e}"))?;
            if st.success() { Ok(()) } else { anyhow::bail!("scp de instabox salió {st}") }
        }
        otro => anyhow::bail!("tipo desconocido: {otro}"),
    }
}

fn correr_remoto(w: &TrabajadorOverflow, env: &BTreeMap<String, String>, plan: &Plan, timeout_s: u64) -> anyhow::Result<(i32, String)> {
    let dir_local = plan.raiz.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| plan.id.clone());
    let proyecto_dir = format!("{}/{}", w.workspace_dir.trim_end_matches('/'), dir_local);
    let target = format!("{}/{}", w.target_dir.trim_end_matches('/'), plan.id);
    let args = plan.args.iter().map(|a| cita(a)).collect::<Vec<_>>().join(" ");
    let script = format!(
        "export PATH=$HOME/.cargo/bin:$PATH CARGO_TARGET_DIR={} CARGO_HOME={} TMPDIR={} RUSTC_WRAPPER= CARGO_BUILD_JOBS={}; mkdir -p {} {} {} {}; tar -xzf {}/src.tar.gz -C {}; cd {}; cargo {args} 2>&1",
        cita(&target), cita(&w.cargo_home), cita(&w.tmp_dir), w.jobs,
        cita(&proyecto_dir), cita(&target), cita(&w.cargo_home), cita(&w.tmp_dir),
        cita(w.workspace_dir.trim_end_matches('/')), cita(w.workspace_dir.trim_end_matches('/')), cita(&proyecto_dir),
    );
    match w.tipo.as_str() {
        "freestyle" => {
            let (mut cmd, _) = freestyle_cmd(env);
            cmd.args(["vm", "exec", &w.maquina, "--timeout-ms", &(timeout_s * 1000).to_string(), "--", "bash", "-lc", &script]);
            transmitir(cmd)
        }
        "instabox" => {
            let remota = format!("timeout -k 10 {timeout_s} bash -lc {}", cita(&script));
            let mut cmd = ssh_cmd(env);
            cmd.arg(remota);
            transmitir(cmd)
        }
        otro => anyhow::bail!("tipo desconocido: {otro}"),
    }
}

fn correr_script(w: &TrabajadorOverflow, env: &BTreeMap<String, String>, script: &str) -> anyhow::Result<(i32, String)> {
    match w.tipo.as_str() {
        "freestyle" => {
            let (mut cmd, _) = freestyle_cmd(env);
            cmd.args(["vm", "exec", &w.maquina, "--timeout-ms", "120000", "--", "bash", "-lc", script]);
            transmitir(cmd)
        }
        "instabox" => {
            let mut cmd = ssh_cmd(env);
            cmd.arg(format!("bash -lc {}", cita(script)));
            transmitir(cmd)
        }
        otro => anyhow::bail!("tipo desconocido: {otro}"),
    }
}

pub(super) fn transmitir(mut cmd: Command) -> anyhow::Result<(i32, String)> {
    cmd.stdout(Stdio::piped()).stderr(Stdio::null()).stdin(Stdio::null());
    let mut hijo = cmd.spawn().map_err(|e| anyhow::anyhow!("no se pudo lanzar el ejecutor: {e}"))?;
    let stdout = hijo.stdout.take().ok_or_else(|| anyhow::anyhow!("sin stdout del ejecutor"))?;
    let mut cola: Vec<String> = Vec::new();
    for linea in BufReader::new(stdout).lines() {
        let Ok(l) = linea else { break };
        println!("{l}");
        cola.push(l);
        if cola.len() > 200 { cola.remove(0); }
    }
    let codigo = hijo.wait().map(|s| s.code().unwrap_or(1)).unwrap_or(1);
    Ok((codigo, cola.join("\n")))
}

fn freestyle_cmd(env: &BTreeMap<String, String>) -> (Command, ()) {
    let mut cmd = if cfg!(windows) { Command::new("npx.cmd") } else { Command::new("npx") };
    cmd.args(["-y", "freestyle@latest"]);
    if let Some(k) = env.get("FREESTYLE_API_KEY") { cmd.env("FREESTYLE_API_KEY", k); }
    (cmd, ())
}

/// POST a la API de Instabox (E2): `resume`, `start` o `suspend` sobre w.maquina.
/// La clave viaja por stdin de curl (-K -), nunca en argv ni en config.toml.
fn instabox_api(w: &TrabajadorOverflow, env: &BTreeMap<String, String>, accion: &str) -> bool {
    use std::io::Write;
    let Some(clave) = env.get("INSTABOX_API_KEY") else { return false };
    let id = instabox_id(w, env);
    let idem = idempotency_key(accion);
    let url = format!("https://api.instabox.sh/v1/machines/{id}/{accion}");
    let nulo = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let mut cmd = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    cmd.args(["-s", "-o", nulo, "-w", "%{http_code}", "-X", "POST", "-H", &format!("Idempotency-Key: {idem}"), "-K", "-", &url])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut hijo = match cmd.spawn() { Ok(h) => h, Err(_) => return false };
    if let Some(mut stdin) = hijo.stdin.take() {
        let _ = writeln!(stdin, "header = \"X-API-Key: {clave}\"");
    }
    let salida = hijo.wait_with_output().ok();
    let codigo = salida.and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<u32>().ok()).unwrap_or(0);
    (200..300).contains(&codigo)
}

fn ssh_cmd(env: &BTreeMap<String, String>) -> Command {
    let (host, user, port) = instabox_destino(env).unwrap_or_else(|_| ("ssh.instabox.sh".into(), String::new(), "2222".into()));
    let mut cmd = Command::new("ssh");
    cmd.args(["-p", &port, "-o", "BatchMode=yes", "-o", "ConnectTimeout=20"])
        .arg(format!("{user}@{host}"));
    cmd
}

fn instabox_destino(env: &BTreeMap<String, String>) -> anyhow::Result<(String, String, String)> {
    let user = env.get("INSTABOX_SSH_USER").cloned()
        .ok_or_else(|| anyhow::anyhow!("overflow-instabox.env sin INSTABOX_SSH_USER"))?;
    Ok((env.get("INSTABOX_SSH_HOST").cloned().unwrap_or_else(|| "ssh.instabox.sh".into()),
        user,
        env.get("INSTABOX_SSH_PORT").cloned().unwrap_or_else(|| "2222".into())))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn clasifica_codigo_e_infraestructura() {
        assert_eq!(clasificar(0, ""), Clase::Codigo(0));
        assert_eq!(clasificar(101, "error[E0308]: mismatched types"), Clase::Codigo(101));
        assert_eq!(clasificar(101, "failed to download serde"), Clase::Infra);
        assert_eq!(clasificar(255, ""), Clase::Infra);
        assert_eq!(clasificar(124, ""), Clase::Infra);
        assert_eq!(clasificar(1, "Error: insufficient compute units / quota exceeded"), Clase::CuotaAgotada);
        let colab = crate::taller::TrabajadorOverflow { id: "colab-1".into(), tipo: "colab".into(), ..Default::default() };
        let free = crate::taller::TrabajadorOverflow { id: "f".into(), tipo: "freestyle".into(), ..Default::default() };
        let px = colab::pruebas_plan_xwin();
        assert!(apto_trabajador(&colab, &px));
        assert!(!apto_trabajador(&free, &px));
        assert!(soporta_subcomando(&[colab.clone()], &px));
        assert!(!soporta_subcomando(&[free], &px));
    }

    #[test]
    fn escapa_solo_fuera_de_la_raiz() {
        assert_eq!(extraer_disponible("Avail\n 12\n}"), Some(12));
        assert_eq!(extraer_disponible("Avail\n 24G"), Some(24));
        assert_eq!(extraer_disponible("sin numeros"), None);
        assert_eq!(sanitiza_segmento("overflow-instabox.env"), "overflow-instabox.env");
        assert!(!sanitiza_segmento("../../etc/passwd").contains(".."));
    }
}
