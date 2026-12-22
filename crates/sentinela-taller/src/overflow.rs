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
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::cita::cita;
use crate::contexto::Contexto;
use crate::paquete::cargo::Plan;
use crate::taller::{OverflowCfg, TrabajadorOverflow};
use crate::transporte;

/// Código dedicado de sentinela heavy en modo sin-espera: taller ocupado y desbordable.
pub const CODIGO_DESBORDABLE: i32 = 76;
/// Exclusiones fijas de seguridad, además de las de la config (sync.ignorar y familia).
const EXCLUSIONES_FIJAS: &[&str] = &[
    "target", ".git", "node_modules", ".env", ".env.*", "*.pem", "*.key",
    "config/settings.json", "Agente/usuario",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Clase {
    Codigo(i32),
    Infra,
}

/// Punto de entrada desde paquete::cargo::intentar: si el overflow no aplica, None y el
/// camino normal no se toca. Si aplica, prueba primero la 66 en modo sin-espera (atómico):
/// cualquier código distinto de 76 es el resultado definitivo; con 76 recorre el roster.
pub(crate) fn despachar(ctx: &Contexto, plan: &Plan, orden_sin_espera: &str) -> Option<anyhow::Result<i32>> {
    if !apto(ctx, plan) { return None; }
    let cfg = &ctx.taller.overflow;
    let probe = match transporte::correr_heredando(&ctx.ajustes, orden_sin_espera) {
        Ok(c) => c,
        Err(_) => return None,
    };
    if probe != CODIGO_DESBORDABLE {
        return if probe == 255 { None } else { Some(Ok(probe)) };
    }
    eprintln!("sentinela cargo: taller ocupado (76); desbordando a trabajador efímero...");
    let inicio = Instant::now();
    let mut roster: Vec<&TrabajadorOverflow> = cfg.trabajadores.iter().collect();
    roster.sort_by_key(|w| w.prioridad);
    for w in roster {
        if en_cooldown(&w.id) { registrar(w, plan, "saltado-cooldown", 0, 0, 0); continue; }
        let Some(_slot) = Slot::tomar(&w.id) else {
            registrar(w, plan, "saltado-ocupado", 0, 0, 0);
            continue;
        };
        match ejecutar_en(ctx, plan, w, cfg) {
            Ok(Clase::Codigo(n)) => {
                anota_resultado(&w.id, true);
                registrar(w, plan, "codigo", inicio.elapsed().as_secs(), 0, 0);
                return Some(Ok(n));
            }
            Ok(Clase::Infra) => {
                anota_resultado(&w.id, false);
                registrar(w, plan, "infra", inicio.elapsed().as_secs(), 0, 0);
            }
            Err(e) => {
                anota_resultado(&w.id, false);
                registrar(w, plan, &format!("infra:{e}"), inicio.elapsed().as_secs(), 0, 0);
                eprintln!("sentinela cargo: trabajador {} no disponible ({e}); siguiente", w.id);
            }
        }
    }
    registrar_suelto(plan, "reencolado-66", inicio.elapsed().as_secs());
    None
}

fn apto(ctx: &Contexto, plan: &Plan) -> bool {
    let cfg = &ctx.taller.overflow;
    if !cfg.activo || cfg.trabajadores.is_empty() || cfg.excluir.contains(&plan.id) { return false; }
    let sub = plan.args.first().map(String::as_str).unwrap_or("");
    if !matches!(sub, "check" | "clippy" | "test") { return false; }
    if sub == "test" && !crate::cargo::tiene_filtro(&plan.args[1..]) { return false; }
    if plan.nombre_bd.is_some() { return false; }
    let toml = std::fs::read_to_string(plan.raiz.join("Cargo.toml")).unwrap_or_default();
    if toml.contains("sqlx") && !crate::cargo::es_sqlx_offline(&plan.raiz) { return false; }
    if tiene_path_deps_hermanas(&plan.raiz) { return false; }
    // Plataforma Windows (xwin/--target): el trabajador es Linux, no desborda.
    if plan.args.iter().any(|a| a == "xwin" || a.contains("x86_64-pc-windows")) { return false; }
    true
}

/// Path-deps que escapan de la raiz: `../`-hermanas dentro del workspace son legitimas
/// (p. ej. `crates/sentinela-taller` -> `../sentinela-core`); solo escapa si al normalizar
/// la ruta sale del arbol (el arbol no viaja entero al trabajador).
fn tiene_path_deps_hermanas(raiz: &Path) -> bool {
    let mut manifiestos: Vec<(usize, String)> = vec![(0,
        std::fs::read_to_string(raiz.join("Cargo.toml")).unwrap_or_default())];
    if let Ok(le) = std::fs::read_dir(raiz.join("crates")) {
        for e in le.flatten() {
            let txt = std::fs::read_to_string(e.path().join("Cargo.toml")).unwrap_or_default();
            manifiestos.push((2, txt));
        }
    }
    manifiestos.iter().any(|(profundidad, txt)| {
        txt.lines().filter(|l| l.contains("path")).any(|l| {
            l.split('"').nth(1).is_some_and(|ruta| escapa_raiz(*profundidad, ruta))
        })
    })
}

/// Normaliza `ruta` desde un manifiesto a `profundidad` bajo la raiz: true si sale del arbol.
fn escapa_raiz(profundidad: usize, ruta: &str) -> bool {
    let mut nivel = profundidad as i64;
    for seg in ruta.split('/') {
        match seg {
            ".." => { nivel -= 1; if nivel < 0 { return true; } }
            "" | "." => {}
            _ => nivel += 1,
        }
    }
    false
}

fn ejecutar_en(ctx: &Contexto, plan: &Plan, w: &TrabajadorOverflow, cfg: &OverflowCfg) -> anyhow::Result<Clase> {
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
        transferir(w, &env, &tar)?;
        let timeout_s = w.timeout_s.unwrap_or(cfg.timeout_s);
        let (codigo, cola) = correr_remoto(w, &env, plan, timeout_s)?;
        registrar(w, plan, "ejecutado", inicio.elapsed().as_secs(), boot_s, bytes);
        Ok(clasificar(codigo, &cola))
    })();
    pausar_despues(w, &env);
    resultado
}

fn clasificar(codigo: i32, cola: &str) -> Clase {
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
            if freestyle_en_marcha(w, env) { return Ok(()); }
            anyhow::bail!("freestyle {} no llegó a running", w.maquina)
        }
        "instabox" => {
            instabox_destino(env)?;
            let codigo = ssh_cmd(env).arg("true").stdout(Stdio::null()).stderr(Stdio::null()).status()
                .map(|s| s.code().unwrap_or(1)).unwrap_or(1);
            if codigo == 0 { Ok(()) } else { anyhow::bail!("instabox no responde por SSH (máquina dormida sin API)") }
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
fn pausar_despues(w: &TrabajadorOverflow, env: &BTreeMap<String, String>) {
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

/// Segmento de nombre de fichero seguro: fuera [A-Za-z0-9_-] pasa a `-` (sin puntos: nada de `..`).
fn sanitiza_segmento(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect()
}
fn empaquetar(ctx: &Contexto, plan: &Plan, trabajador: &str) -> anyhow::Result<PathBuf> {
    let nombre = sanitiza_segmento(&format!("sentinela-overflow-{trabajador}-{}.tar.gz", plan.id));
    let destino = std::env::temp_dir().join(nombre);
    let mut cmd = Command::new("tar");
    cmd.arg("-czf").arg(&destino);
    for p in EXCLUSIONES_FIJAS { cmd.arg(format!("--exclude={p}")); }
    for p in ctx.taller.ignores(&plan.id) { cmd.arg(format!("--exclude={}", p.trim_matches('/'))); }
    cmd.arg("-C").arg(&plan.raiz).arg(".");
    let out = cmd.output().map_err(|e| anyhow::anyhow!("no se pudo abrir tar: {e}"))?;
    if !out.status.success() {
        anyhow::bail!("tar del árbol salió {}: {}", out.status, String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(destino)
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
    let proyecto_dir = format!("{}/{}", w.workspace_dir.trim_end_matches('/'), plan.id);
    let target = format!("{}/{}", w.target_dir.trim_end_matches('/'), plan.id);
    let args = plan.args.iter().map(|a| cita(a)).collect::<Vec<_>>().join(" ");
    let script = format!(
        "export PATH=$HOME/.cargo/bin:$PATH CARGO_TARGET_DIR={} CARGO_HOME={} TMPDIR={} RUSTC_WRAPPER= CARGO_BUILD_JOBS={}; mkdir -p {} {} {} {}; tar -xzf {}/src.tar.gz -C {}; cd {}; cargo {args} 2>&1",
        cita(&target), cita(&w.cargo_home), cita(&w.tmp_dir), w.jobs,
        cita(&proyecto_dir), cita(&target), cita(&w.cargo_home), cita(&w.tmp_dir),
        cita(w.workspace_dir.trim_end_matches('/')), cita(&proyecto_dir), cita(&proyecto_dir),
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

fn transmitir(mut cmd: Command) -> anyhow::Result<(i32, String)> {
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

fn dir_estado() -> PathBuf {
    crate::config::ruta_config().parent().map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."))
}

fn leer_env(tipo: &str) -> BTreeMap<String, String> {
    let nombre = sanitiza_segmento(&format!("overflow-{tipo}.env"));
    let ruta = dir_estado().join(nombre);
    let mut mapa = BTreeMap::new();
    if let Ok(texto) = std::fs::read_to_string(&ruta) {
        for linea in texto.lines() {
            if let Some((k, v)) = linea.split_once('=') { mapa.insert(k.trim().to_owned(), v.trim().to_owned()); }
        }
    }
    mapa
}

fn epoch() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }

fn registrar(w: &TrabajadorOverflow, plan: &Plan, resultado: &str, total_s: u64, boot_s: u64, bytes: u64) {
    registrar_linea(&[&epoch().to_string(), &w.id, &plan.id, &plan.args.join(" "), resultado,
        &total_s.to_string(), &boot_s.to_string(), &bytes.to_string(), "0"]);
}

fn registrar_suelto(plan: &Plan, resultado: &str, total_s: u64) {
    registrar_linea(&[&epoch().to_string(), "-", &plan.id, &plan.args.join(" "), resultado,
        &total_s.to_string(), "0", "0", "1"]);
}

fn registrar_linea(campos: &[&str]) {
    use std::io::Write;
    let ruta = dir_estado().join("overflow.log");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&ruta) {
        let _ = writeln!(f, "{}", campos.join("\t"));
    }
}

fn leer_estado() -> BTreeMap<String, (u64, u64)> {
    let mut mapa = BTreeMap::new();
    if let Ok(texto) = std::fs::read_to_string(dir_estado().join("overflow-estado.tsv")) {
        for linea in texto.lines() {
            let p: Vec<&str> = linea.split('\t').collect();
            if p.len() == 3 {
                if let (Ok(f), Ok(c)) = (p[1].parse(), p[2].parse()) { mapa.insert(p[0].to_owned(), (f, c)); }
            }
        }
    }
    mapa
}

fn guardar_estado(mapa: &BTreeMap<String, (u64, u64)>) {
    let cuerpo: Vec<String> = mapa.iter().map(|(id, (f, c))| format!("{id}\t{f}\t{c}")).collect();
    let _ = std::fs::write(dir_estado().join("overflow-estado.tsv"), cuerpo.join("\n"));
}

fn en_cooldown(id: &str) -> bool {
    leer_estado().get(id).is_some_and(|(_, hasta)| *hasta > epoch())
}

fn anota_resultado(id: &str, bien: bool) {
    let mut mapa = leer_estado();
    let (fallos, _) = mapa.get(id).copied().unwrap_or((0, 0));
    let (fallos, hasta) = if bien { (0, 0) } else {
        let f = fallos + 1;
        (f, if f >= 3 { epoch() + 7200 } else { 0 })
    };
    mapa.insert(id.to_owned(), (fallos, hasta));
    guardar_estado(&mapa);
}

struct Slot { _archivo: std::fs::File }
impl Slot {
    fn tomar(id: &str) -> Option<Slot> {
        let nombre = sanitiza_segmento(&format!("overflow-{id}.lock"));
        let ruta = dir_estado().join(nombre);
        let archivo = std::fs::OpenOptions::new().create(true).write(true).open(ruta).ok()?;
        archivo.try_lock().ok()?;
        Some(Slot { _archivo: archivo })
    }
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
    }

    #[test]
    fn escapa_solo_fuera_de_la_raiz() {
        assert!(!escapa_raiz(2, "../sentinela-core"));
        assert!(!escapa_raiz(0, "crates/sentinela-core"));
        assert!(!escapa_raiz(2, "../../dentro"));
        assert!(escapa_raiz(0, "../vecina"));
        assert!(escapa_raiz(2, "../../../vecina"));
        assert_eq!(extraer_disponible("Avail\n 12\n}"), Some(12));
        assert_eq!(extraer_disponible("Avail\n 24G"), Some(24));
        assert_eq!(extraer_disponible("sin numeros"), None);
    }
}
