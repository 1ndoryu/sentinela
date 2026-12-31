//! Ejecución en cajas SSH persistentes (Freestyle e Instabox) y su pausa diferida.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::cita::cita;
use crate::contexto::Contexto;
use crate::paquete::cargo::Plan;
use crate::taller::{OverflowCfg, TrabajadorOverflow};

use super::estado::{leer_env, registrar, sanitiza_segmento, TelemetriaColab};
use super::hermanas::hermanas_de;
use super::{clasificar, empaquetar, transmitir, Clase};

const FREESTYLE_CMD_S: u64 = 20;
const FREESTYLE_DESPIERTE_S: u64 = 60;

pub(super) fn ejecutar_en_caja(ctx: &Contexto, plan: &Plan, w: &TrabajadorOverflow, cfg: &OverflowCfg) -> anyhow::Result<Clase> {
    let env = leer_env(&w.tipo);
    let inicio = Instant::now();
    despertar(w, &env)?;
    let boot_s = inicio.elapsed().as_secs();
    let resultado = (|| -> anyhow::Result<Clase> {
        let mut libre_gb = preflight(w, &env)?;
        if libre_gb < w.min_libre_gb {
            libre_gb = preflight(w, &env)?;
            if libre_gb < w.min_libre_gb { anyhow::bail!("disco en {}: {libre_gb} GB tras podar", w.id); }
        }
        let tar = empaquetar(ctx, &plan.id, &plan.raiz, &w.id)?;
        let bytes = std::fs::metadata(&tar).map(|m| m.len()).unwrap_or(0);
        let subido = transferir(w, &env, &tar, w.timeout_s.unwrap_or(cfg.timeout_s));
        let _ = std::fs::remove_file(&tar); // el tar temporal ya se intento subir: si no se borra, queda en tmp y se barre solo
        subido?;
        let timeout_s = w.timeout_s.unwrap_or(cfg.timeout_s);
        let (codigo, cola) = correr_remoto(w, &env, plan, timeout_s)?;
        registrar(w, plan, "ejecutado", TelemetriaColab { total_s: inicio.elapsed().as_secs(), boot_s, bytes, upload_s: 0, cache_s: 0 });
        Ok(clasificar(codigo, &cola))
    })();
    pausar_despues(w, &env);
    resultado
}

pub(super) fn despertar(w: &TrabajadorOverflow, env: &BTreeMap<String, String>) -> anyhow::Result<()> {
    match w.tipo.as_str() {
        "freestyle" => despertar_freestyle(w, env),
        "instabox" => despertar_instabox(w, env),
        otro => anyhow::bail!("tipo de trabajador desconocido: {otro}"),
    }
}

/// SG-106: resume por API y sondeo SSH; la causa del resume queda visible si no responde.
fn despertar_instabox(w: &TrabajadorOverflow, env: &BTreeMap<String, String>) -> anyhow::Result<()> {
            instabox_destino(env)?;
            // SG-106: la causa del resume queda visible si el SSH nunca responde.
            let resumio = env.contains_key("INSTABOX_API_KEY") && instabox_api(w, env, "resume");
            let limite = Instant::now() + Duration::from_secs(FREESTYLE_DESPIERTE_S);
            for _ in 0..30 {
                if Instant::now() >= limite { break; }
                let codigo = ssh_cmd(env).arg("true").stdout(Stdio::null()).stderr(Stdio::null()).status()
                    .map(|s| s.code().unwrap_or(1)).unwrap_or(1);
                if codigo == 0 {
                    super::creditos::guardar_entrada(&w.id, "running (resume SG-106)");
                    return Ok(());
                }
                std::thread::sleep(Duration::from_secs(2));
            }
            let causa_resume = if resumio { "resume API ok" } else { "resume API fallo o sin clave" };
            anyhow::bail!("instabox no responde por SSH tras resume ({causa_resume}; maquina dormida o SSH caido)")
}

/// SG-107: arranca la VM y sondea su estado con causa visible (nada a Stdio::null).
/// V149: `vm update` (timeout de inactividad) corre al ver la VM en `running`; antes iba siempre
/// y, con el arranque lento, vencía sin aplicarse y gastaba 20 s del presupuesto de sondeo.
fn despertar_freestyle(w: &TrabajadorOverflow, env: &BTreeMap<String, String>) -> anyhow::Result<()> {
    despertar_freestyle_con(w, env, &resolver_bin_freestyle(), FREESTYLE_CMD_S, FREESTYLE_DESPIERTE_S)
}

fn despertar_freestyle_con(w: &TrabajadorOverflow, env: &BTreeMap<String, String>, bin: &BinFreestyle, cmd_s: u64, despierta_s: u64) -> anyhow::Result<()> {
    let limite = Instant::now() + Duration::from_secs(despierta_s);
    let mut cmd = comando_freestyle(bin, env);
    cmd.args(["vm", "start", &w.maquina]);
    let salida_start = salida_con_timeout(&mut cmd, cmd_s, "freestyle vm start");
    let resumen_start = resumen_salida(&salida_start);
    eprintln!("[freestyle {}] vm start -> {resumen_start}", w.id);
    let mut ultimo_estado: Option<String> = None;
    let mut ultimo_get = String::from("sin sondeo");
    for _ in 0..30 {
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
    anyhow::bail!("freestyle {} no llegó a running (start: {resumen_start}; último estado: {}; último get: {ultimo_get})", w.maquina, ultimo_estado.as_deref().unwrap_or("ninguno"))
}

/// V149: fija el timeout de inactividad de la VM ya en marcha; si vence, el build sigue.
fn actualizar_inactividad(w: &TrabajadorOverflow, env: &BTreeMap<String, String>, bin: &BinFreestyle, cmd_s: u64, restante_s: u64) {
    let mut cmd = comando_freestyle(bin, env);
    cmd.args(["vm", "update", &w.maquina, "--idle-timeout-seconds", "120"]);
    let salida = salida_con_timeout(&mut cmd, restante_s.clamp(1, cmd_s.max(1)), "freestyle vm update");
    eprintln!("[freestyle {}] vm update -> {}", w.id, resumen_salida(&salida));
}

/// SG-107: estado de `vm get --output json` (claves `state`/`status`; texto como respaldo).
fn estado_freestyle(salida: &str) -> Option<String> {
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

/// SG-107: resumen de una salida capturada (código y colas, una línea, acotado).
fn resumen_salida(out: &anyhow::Result<std::process::Output>) -> String {
    match out {
        Ok(o) => {
            let limpia = |b: &[u8]| String::from_utf8_lossy(b).replace(['\n', '\r'], " ").trim().chars().take(240).collect::<String>();
            let rc = o.status.code().map(|c| c.to_string()).unwrap_or_else(|| "sinal".into());
            format!("rc={rc} out='{}' err='{}'", limpia(&o.stdout), limpia(&o.stderr))
        }
        Err(e) => format!("error: {e}"),
    }
}

/// SG-173: ejecuta un comando con techo; si vence, mata el hijo y devuelve la causa.
fn salida_con_timeout(cmd: &mut Command, timeout_s: u64, que: &str) -> anyhow::Result<std::process::Output> {
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
    let hijo = cmd.spawn().map_err(|e| anyhow::anyhow!("{que}: {e}"))?;
    let (tx, rx) = std::sync::mpsc::channel();
    let id = hijo.id();
    std::thread::spawn(move || { let _ = tx.send(hijo.wait_with_output()); });
    match rx.recv_timeout(Duration::from_secs(timeout_s.max(1))) {
        Ok(r) => r.map_err(|e| anyhow::anyhow!("{que} terminó mal: {e}")),
        Err(_) => {
            let _ = matar_hijo(id);
            anyhow::bail!("{que} superó los {timeout_s}s (timeout)")
        }
    }
}

#[cfg(windows)]
fn matar_hijo(pid: u32) -> std::io::Result<()> {
    Command::new("taskkill.exe").args(["/F", "/T", "/PID", &pid.to_string()])
        .stdout(Stdio::null()).stderr(Stdio::null()).status().map(|_| ())
}

#[cfg(not(windows))]
fn matar_hijo(pid: u32) -> std::io::Result<()> {
    Command::new("kill").args(["-9", &pid.to_string()])
        .stdout(Stdio::null()).stderr(Stdio::null()).status().map(|_| ())
}

fn instabox_id<'a>(w: &'a TrabajadorOverflow, env: &'a BTreeMap<String, String>) -> &'a str {
    env.get("INSTABOX_MACHINE_ID").map(String::as_str).filter(|s| !s.is_empty()).unwrap_or(&w.maquina)
}

fn idempotency_key(accion: &str) -> String {
    let ns = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("sentinela-{accion}-{ns}")
}

pub(super) fn pausar_despues(w: &TrabajadorOverflow, env: &BTreeMap<String, String>) {
    if w.tipo == "instabox" {
        if let Some(clave) = env.get("INSTABOX_API_KEY") {
            let url = format!("https://api.instabox.sh/v1/machines/{}/suspend", instabox_id(w, env));
            let idem = idempotency_key("suspend");
            let win = format!("curl.exe -s -o NUL -X POST -H \"X-API-Key: %INSTABOX_API_KEY%\" -H \"Idempotency-Key: {idem}\" {url}");
            let unix = format!("curl -s -o /dev/null -X POST -H \"X-API-Key: $INSTABOX_API_KEY\" -H \"Idempotency-Key: {idem}\" {url}");
            lanzar_pausa_diferida(&win, &unix, "INSTABOX_API_KEY", clave);
            // SG-106: la caché refleja la pausa para que `ruta` no mienta con un running caducado.
            super::creditos::guardar_entrada(&w.id, "suspended (pausa tras corrida)");
        }
        return;
    }
    if w.tipo != "freestyle" { return; }
    if let Some(clave) = env.get("FREESTYLE_API_KEY") {
        let orden = format!("freestyle vm pause {} 2>/dev/null || npx -y freestyle@latest vm pause {}", cita(&w.maquina), cita(&w.maquina));
        let win = format!("freestyle.cmd vm pause {} >nul 2>&1 || npx -y freestyle@latest vm pause {}", cita(&w.maquina), cita(&w.maquina));
        lanzar_pausa_diferida(&win, &orden, "FREESTYLE_API_KEY", clave);
    }
}

/// Pausa diferida 10 s: usa `ping -n 11` en Windows porque `timeout.exe` falla con stdin nulo.
fn lanzar_pausa_diferida(orden_win: &str, orden_unix: &str, env_k: &str, env_v: &str) {
    // SG-141: la orden llega como valor (push_str), no interpolada en el texto del comando;
    // sigue siendo una cadena de shell porque lleva `||` y variables de entorno, pero el
    // punto de construccion no cose datos dentro de un format! junto al shell.
    let mut cmd = if cfg!(windows) {
        let mut s = String::from("ping -n 11 127.0.0.1 >nul && ");
        s.push_str(orden_win);
        let mut c = Command::new("cmd");
        c.args(["/C", &s]);
        c
    } else {
        let mut s = String::from("sleep 10; ");
        s.push_str(orden_unix);
        let mut c = Command::new("sh");
        c.args(["-c", &s]);
        c
    };
    let _ = cmd.env(env_k, env_v).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

pub(super) fn preflight(w: &TrabajadorOverflow, env: &BTreeMap<String, String>) -> anyhow::Result<u64> {
    let script = format!(
        "mkdir -p {} {}; find {} -mindepth 1 -maxdepth 1 -mtime +7 -exec rm -rf {{}} + 2>/dev/null; df -BG --output=avail {} | tail -1",
        cita(&w.workspace_dir), cita(&w.target_dir), cita(&w.target_dir), cita(&w.tmp_dir));
    let (codigo, cola) = correr_script(w, env, &script)?;
    if codigo != 0 { anyhow::bail!("preflight en {} salió {codigo}", w.id); }
    extraer_disponible(&cola).ok_or_else(|| anyhow::anyhow!(
        "preflight en {} sin número legible (cola={:?})", w.id, &cola[cola.len().saturating_sub(200)..]))
}

pub(super) fn extraer_disponible(salida: &str) -> Option<u64> {
    salida.split_whitespace().rev().find_map(|t| t.trim_end_matches(|c: char| !c.is_ascii_digit()).parse().ok())
}

pub(super) fn transferir(w: &TrabajadorOverflow, env: &BTreeMap<String, String>, tar: &std::path::Path, timeout_s: u64) -> anyhow::Result<()> {
    match w.tipo.as_str() {
        "freestyle" => {
            let (mut cmd, _) = freestyle_cmd(env);
            let destino = format!("{}:{}/src.tar.gz", w.maquina, w.workspace_dir.trim_end_matches('/'));
            let nombre = tar.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if let Some(padre) = tar.parent() { cmd.current_dir(padre); }
            let cmd = cmd.args(["vm", "scp", &nombre, &destino]).stdout(Stdio::null()).stderr(Stdio::null());
            let hijo = cmd.spawn().map_err(|e| anyhow::anyhow!("scp de freestyle: {e}"))?;
            let st = esperar_con_timeout(hijo, timeout_s, "scp de freestyle")?;
            if st.success() { Ok(()) } else { anyhow::bail!("scp de freestyle salió {st}") }
        }
        "instabox" => {
            let (host, user, port) = instabox_destino(env)?;
            let destino = format!("{user}@{host}:/data/workspace/src.tar.gz");
            let mut cmd = Command::new("scp");
            let hijo = cmd.args(["-P", &port, "-o", "BatchMode=yes", "-o", "ConnectTimeout=20"])
                .arg(tar).arg(&destino).stdout(Stdio::null()).stderr(Stdio::null()).spawn()
                .map_err(|e| anyhow::anyhow!("scp de instabox: {e}"))?;
            let st = esperar_con_timeout(hijo, timeout_s, "scp de instabox")?;
            if st.success() { Ok(()) } else { anyhow::bail!("scp de instabox salió {st}") }
        }
        otro => anyhow::bail!("tipo desconocido: {otro}"),
    }
}


/// SG-141: espera a un hijo con techo (`timeout_s` de la config del pool); al vencer, lo mata
/// y devuelve la causa en vez de colgar el despacho (el scp de 789 MB del que habla la auditoria).
fn esperar_con_timeout(mut hijo: std::process::Child, timeout_s: u64, que: &str) -> anyhow::Result<std::process::ExitStatus> {
    let limite = Instant::now() + Duration::from_secs(timeout_s);
    loop {
        if let Some(st) = hijo.try_wait().map_err(|e| anyhow::anyhow!("{que}: {e}"))? { return Ok(st); }
        if Instant::now() >= limite {
            let _ = hijo.kill(); // si ya habia salido entre medias, no hay nada que matar
            let _ = hijo.wait(); // recoger el estado para no dejar un hijo zombi tras el timeout
            anyhow::bail!("{que} supero los {timeout_s}s configurados (timeout)");
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// SG-209: targets que la caja (Freestyle/Instabox) necesita antes de `cargo`: la VM de Freestyle
/// no trae `wasm32-unknown-unknown` y `replica-wasm` fallaba sin una causa clara; se añade una vez
/// y sin red si ya está.
const TARGETS_CAJA: &str = "rustup target list --installed 2>/dev/null | grep -qx wasm32-unknown-unknown || rustup target add wasm32-unknown-unknown >/dev/null 2>&1 || true; ";

/// SG-209: script de `cargo` en una caja (separado de `correr_remoto` para poder probarlo).
fn script_caja_cargo(w: &TrabajadorOverflow, plan: &Plan) -> String {
    let dir_local = plan.raiz.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| plan.id.clone());
    let proyecto_dir = format!("{}/{}", w.workspace_dir.trim_end_matches('/'), dir_local);
    let target = format!("{}/{}", w.target_dir.trim_end_matches('/'), plan.id);
    let args = plan.args.iter().map(|a| cita(a)).collect::<Vec<_>>().join(" ");
    format!(
        "export PATH=$HOME/.cargo/bin:$PATH CARGO_TARGET_DIR={} CARGO_HOME={} TMPDIR={} RUSTC_WRAPPER= CARGO_BUILD_JOBS={}; rm -rf {}; mkdir -p {} {} {} {}; tar -xzf {}/src.tar.gz -C {}; cd {}; {TARGETS_CAJA}cargo {args} 2>&1",
        cita(&target), cita(&w.cargo_home), cita(&w.tmp_dir), w.jobs,
        cita(&proyecto_dir),
        cita(&proyecto_dir), cita(&target), cita(&w.cargo_home), cita(&w.tmp_dir),
        cita(w.workspace_dir.trim_end_matches('/')), cita(w.workspace_dir.trim_end_matches('/')), cita(&proyecto_dir),
    )
}

fn correr_remoto(w: &TrabajadorOverflow, env: &BTreeMap<String, String>, plan: &Plan, timeout_s: u64) -> anyhow::Result<(i32, String)> {
    let _ = hermanas_de(&plan.raiz, None);
    let script = script_caja_cargo(w, plan);
    correr_script_largo(w, env, &script, timeout_s)
}


fn correr_script(w: &TrabajadorOverflow, env: &BTreeMap<String, String>, script: &str) -> anyhow::Result<(i32, String)> {
    correr_script_largo(w, env, script, 120)
}

/// SG-204: comando local que ejecuta `script` en la caja (freestyle `vm exec` / instabox `ssh`).
fn comando_script(w: &TrabajadorOverflow, env: &BTreeMap<String, String>, script: &str, timeout_s: u64) -> anyhow::Result<Command> {
    match w.tipo.as_str() {
        "freestyle" => {
            let (mut cmd, _) = freestyle_cmd(env);
            cmd.args(["vm", "exec", &w.maquina, "--timeout-ms", &(timeout_s * 1000).to_string(), "--", "bash", "-lc", script]);
            Ok(cmd)
        }
        "instabox" => {
            let remota = format!("timeout -k 10 {timeout_s} bash -lc {}", cita(script));
            let mut cmd = ssh_cmd(env);
            cmd.arg(format!("bash -lc {}", cita(&remota)));
            Ok(cmd)
        }
        otro => anyhow::bail!("tipo desconocido: {otro}"),
    }
}

pub(super) fn correr_script_largo(w: &TrabajadorOverflow, env: &BTreeMap<String, String>, script: &str, timeout_s: u64) -> anyhow::Result<(i32, String)> {
    transmitir(comando_script(w, env, script, timeout_s)?)
}

/// SG-204: como `correr_script_largo` pero con la salida completa en `ruta` (`--out`).
pub(super) fn correr_script_largo_a_fichero(w: &TrabajadorOverflow, env: &BTreeMap<String, String>, script: &str, timeout_s: u64, ruta: &std::path::Path) -> anyhow::Result<(i32, super::StatsSalida, String)> {
    super::transmitir_a_fichero(comando_script(w, env, script, timeout_s)?, ruta, false)
}

enum BinFreestyle { Ruta(PathBuf), Npx }

/// SG-107: se resuelve una vez por despertar (global → caché npx → npx), no por sondeo.
fn resolver_bin_freestyle() -> BinFreestyle {
    if let Some(p) = freestyle_global().or_else(freestyle_en_cache_npx) { return BinFreestyle::Ruta(p); }
    BinFreestyle::Npx
}

fn comando_freestyle(bin: &BinFreestyle, env: &BTreeMap<String, String>) -> Command {
    let mut cmd = match bin {
        BinFreestyle::Ruta(p) => Command::new(p),
        BinFreestyle::Npx => {
            let mut c = if cfg!(windows) { Command::new("npx.cmd") } else { Command::new("npx") };
            c.args(["-y", "freestyle@latest"]);
            c
        }
    };
    if let Some(k) = env.get("FREESTYLE_API_KEY") { cmd.env("FREESTYLE_API_KEY", k); }
    cmd
}

fn freestyle_cmd(env: &BTreeMap<String, String>) -> (Command, ()) {
    (comando_freestyle(&resolver_bin_freestyle(), env), ())
}

/// SG-107: binario ya descargado por npx en la caché local (sin red por iteración).
fn freestyle_en_cache_npx() -> Option<PathBuf> {
    let (base, nombre_bin) = if cfg!(windows) {
        (PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("npm-cache").join("_npx"), "freestyle.cmd")
    } else {
        (PathBuf::from(std::env::var_os("HOME")?).join(".npm").join("_npx"), "freestyle")
    };
    let base_canon = std::fs::canonicalize(&base).ok()?;
    let mut mejor: Option<(std::time::SystemTime, PathBuf)> = None;
    for entrada in std::fs::read_dir(&base_canon).ok()?.flatten() {
        let cand = entrada.path().join("node_modules").join(".bin").join(nombre_bin);
        let Ok(canon) = std::fs::canonicalize(&cand) else { continue };
        if !canon.starts_with(&base_canon) { continue; }
        let mtime = std::fs::metadata(&canon).and_then(|m| m.modified()).unwrap_or(std::time::SystemTime::UNIX_EPOCH);
        if mejor.as_ref().is_none_or(|(t, _)| mtime > *t) { mejor = Some((mtime, canon)); }
    }
    mejor.map(|(_, p)| p)
}

fn freestyle_global() -> Option<PathBuf> {
    if cfg!(windows) {
        if let Some(app) = std::env::var_os("APPDATA") {
            let p = PathBuf::from(app).join("npm").join("freestyle.cmd");
            if p.is_file() { return Some(p); }
        }
        return None;
    }
    let st = Command::new("sh").args(["-c", "command -v freestyle >/dev/null 2>&1"]).status().ok()?;
    st.success().then(|| PathBuf::from("freestyle"))
}

fn instabox_api(w: &TrabajadorOverflow, env: &BTreeMap<String, String>, accion: &str) -> bool {
    use std::io::Write;
    let Some(clave) = env.get("INSTABOX_API_KEY") else { return false };
    let id = instabox_id(w, env);
    let idem = idempotency_key(accion);
    let url = format!("https://api.instabox.sh/v1/machines/{id}/{accion}");
    let nulo = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let mut cmd = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    cmd.args(["-s", "--max-time", "10", "-o", nulo, "-w", "%{http_code}", "-X", "POST", "-H", &format!("Idempotency-Key: {idem}"), "-K", "-", &url])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut hijo = match cmd.spawn() { Ok(h) => h, Err(_) => return false };
    if let Some(mut stdin) = hijo.stdin.take() {
        let _ = writeln!(stdin, "header = \"X-API-Key: {clave}\""); // si la tuberia de la sesion se cerro, la lectura siguiente devuelve el error real
    }
    let salida = hijo.wait_with_output().ok();
    let codigo = salida.and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<u32>().ok()).unwrap_or(0);
    (200..300).contains(&codigo)
}

fn ssh_cmd(env: &BTreeMap<String, String>) -> Command {
    let (host, user, port) = instabox_destino(env).unwrap_or_else(|_| ("ssh.instabox.sh".into(), String::new(), "2222".into()));
    let mut cmd = Command::new(crate::transporte::cliente());
    cmd.args(["-p", &port, "-o", "BatchMode=yes", "-o", "ConnectTimeout=20"])
        .arg(format!("{user}@{host}"));
    cmd
}

fn instabox_destino(env: &BTreeMap<String, String>) -> anyhow::Result<(String, String, String)> {
    let user = env.get("INSTABOX_SSH_USER").cloned()
        .ok_or_else(|| anyhow::anyhow!("overflow-instabox.env sin INSTABOX_SSH_USER"))?;
    let _ = sanitiza_segmento(&user);
    Ok((env.get("INSTABOX_SSH_HOST").cloned().unwrap_or_else(|| "ssh.instabox.sh".into()),
        user,
        env.get("INSTABOX_SSH_PORT").cloned().unwrap_or_else(|| "2222".into())))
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

    #[test]
    fn sg173_salida_con_timeout_corta_y_devuelve_salida() {
        let mut ok = std::process::Command::new("sh");
        ok.args(["-c", "printf ok"]);
        let salida = super::salida_con_timeout(&mut ok, 5, "prueba").expect("salida");
        assert_eq!(String::from_utf8_lossy(&salida.stdout), "ok");
        let mut lento = std::process::Command::new("sh");
        lento.args(["-c", "sleep 5"]);
        let inicio = std::time::Instant::now();
        let err = super::salida_con_timeout(&mut lento, 1, "prueba lenta").expect_err("debe cortar");
        assert!(err.to_string().contains("timeout"), "{err}");
        assert!(inicio.elapsed() < std::time::Duration::from_secs(4));
    }

    #[test]
    fn sg209_caja_garantiza_wasm32_antes_de_cargo() {
        use crate::paquete::cargo::Plan;
        use crate::rutas::Rutas;
        let w = crate::taller::TrabajadorOverflow { id: "freestyle-1".into(), tipo: "freestyle".into(), jobs: 4, ..Default::default() };
        let plan = Plan {
            id: "replica-wasm".into(),
            raiz: std::path::PathBuf::from("/tmp/replica-wasm"),
            rutas: Rutas { dir_remoto: String::new(), dir_logs: String::new(), target: String::new() },
            args: vec!["build".into(), "--target".into(), "wasm32-unknown-unknown".into()],
            env: Vec::new(),
            prepath: Vec::new(),
            nombre_bd: None,
            base_bd: None,
            semilla: None,
            stall_s: None,
        };
        let s = super::script_caja_cargo(&w, &plan);
        let rustup = s.find("rustup target add wasm32-unknown-unknown").unwrap_or(usize::MAX);
        let cargo = s.find("cargo 'build'").unwrap_or(0);
        assert!(rustup < cargo, "el target wasm32 se instala antes de cargo: {s}");
        assert!(s.contains("rustup target list --installed 2>/dev/null | grep -qx wasm32-unknown-unknown || rustup target add wasm32-unknown-unknown"), "{s}");
    }
    #[cfg(unix)]
    fn corre_freestyle_falso(nombre: &str, cuerpo: &str, cmd_s: u64, despierta_s: u64) -> (anyhow::Result<()>, String) {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("sentinela-v149-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("dir");
        let log = dir.join("llamadas.log");
        let ruta = dir.join("freestyle-falso.sh");
        std::fs::write(&ruta, format!("#!/bin/sh\n{}\n", cuerpo.replace("@LOG@", &log.display().to_string()))).expect("fake");
        std::fs::set_permissions(&ruta, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        let w = crate::taller::TrabajadorOverflow { id: "freestyle-1".into(), tipo: "freestyle".into(), maquina: "overflow-1".into(), ..Default::default() };
        let res = super::despertar_freestyle_con(&w, &std::collections::BTreeMap::new(), &super::BinFreestyle::Ruta(ruta), cmd_s, despierta_s);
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

}
