//! Trabajador efímero Colab Pro CPU High-RAM (`colab-1`, prioridad 0, K1–K3).
//!
//! Empaqueta y sube desde `dev66` (fuera de `cm-heavy`, 0 bytes al SSD del portátil), mantiene
//! `/content` caliente en NVMe (bootstrap idempotente + caché opcional en Drive) y clasifica
//! cortes de websocket como `Infra` con 1 reintento antes de caer a Freestyle/Instabox/66.

use std::process::Command;
use std::time::Instant;

use crate::cita::cita;
use crate::contexto::Contexto;
use crate::paquete::cargo::Plan;
use crate::sistema::transporte;
use crate::taller::TrabajadorOverflow;

use super::Clase;

pub const CU_POR_HORA: f64 = 0.26;
const SESION_DEFECTO: &str = "taller-cpu";
const ENV_COLAB: &str = "export PATH=\"$HOME/.local/bin:$HOME/.cargo/bin:$PATH\" PYTHON_KEYRING_BACKEND=keyrings.alt.file.PlaintextKeyring";

pub(crate) fn ejecutar_en_colab(
    ctx: &Contexto,
    plan: &Plan,
    w: &TrabajadorOverflow,
    exclusiones: &[String],
    hermanas: &[String],
    timeout_s: u64,
) -> anyhow::Result<(Clase, u64, u64, u64)> {
    let inicio = Instant::now();
    if !transporte::host_permitido(&ctx.ajustes.host, &ctx.ajustes.host) {
        anyhow::bail!("host '{}' no permitido para Colab", ctx.ajustes.host);
    }
    let dir_local = plan.raiz.file_name().map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| plan.id.clone());
    let script = script_dev66(&ctx.ajustes.dir_remoto, &dir_local, hermanas, exclusiones, w, plan, timeout_s);
    let mut cmd = ssh_taller(&ctx.ajustes.host);
    cmd.arg(format!("bash -lc {} 2>&1", cita(&script)));
    let (codigo, cola) = super::transmitir(cmd)?;
    super::creditos::guardar_colab_si_presente(&cola);
    let total_s = inicio.elapsed().as_secs();
    let bytes = extraer_marcador_u64(&cola, "__SENTINELA_COLAB_BYTES__=").unwrap_or(0);
    let boot_s = extraer_marcador_u64(&cola, "__SENTINELA_COLAB_BOOT__=").unwrap_or(0);
    if let Some(rc) = extraer_marcador_i32(&cola, "__SENTINELA_COLAB_RC__=") {
        let clase = if rc == 0 { Clase::Codigo(0) } else { super::clasificar(rc, &cola) };
        return Ok((clase, total_s, boot_s, bytes));
    }
    let clase = if codigo == 0 {
        Clase::Codigo(0)
    } else if super::es_cuota_agotada(&cola) {
        Clase::CuotaAgotada
    } else {
        Clase::Infra
    };
    Ok((clase, total_s, boot_s, bytes))
}

fn script_dev66(
    dir_remoto: &str,
    dir_local: &str,
    hermanas: &[String],
    exclusiones: &[String],
    w: &TrabajadorOverflow,
    plan: &Plan,
    timeout_s: u64,
) -> String {
    let sesion = if w.maquina.is_empty() { SESION_DEFECTO } else { w.maquina.as_str() };
    let mut excl = String::new();
    for p in exclusiones {
        excl.push_str(&format!(" --exclude={}", cita(p)));
    }
    let mut tops = vec![cita(dir_local)];
    for h in hermanas { tops.push(cita(h)); }
    let tops_txt = tops.join(" ");
    let remoto = script_colab_remoto(&plan.id, dir_local, w.jobs, plan);
    let b64_remoto = base64_ascii(remoto.as_bytes());
    format!(
        "set -e; {ENV_COLAB}; \
         command -v colab >/dev/null 2>&1 || {{ echo 'falta colab CLI en dev66'; exit 125; }}; \
         test -f \"$HOME/.local/share/python_keyring/keyring_pass.cfg\" || {{ echo 'colab sin OAuth en dev66'; exit 125; }}; \
         BASE=\"$HOME/.local/share/sentinela\"; mkdir -p \"$BASE/colab-trabajos\"; \
         MARCA=\"$BASE/colab-trabajos/job_$$\"; date +%s > \"$MARCA\"; date +%s > \"$BASE/colab-actividad.ts\"; \
         TAR=\"/tmp/sentinela-colab-{id_s}_$$.tar.gz\"; SCR=\"/tmp/sentinela-colab-{id_s}_$$.sh\"; \
         LOG=\"/tmp/sentinela-colab-{id_s}_$$.log\"; \
         trap 'rm -f \"$MARCA\" \"$TAR\" \"$SCR\" \"$LOG\"; date +%s > \"$BASE/colab-actividad.ts\"' EXIT; \
         tar -czf \"$TAR\"{excl} -C {} {tops_txt}; \
         echo \"__SENTINELA_COLAB_BYTES__=$(wc -c < \"$TAR\" | tr -d ' ')\"; \
         B0=$(date +%s); \
         (! colab status -s {ses} 2>&1 | grep -qiE 'not found|error' || colab new -s {ses} --high-mem); \
         echo \"__SENTINELA_COLAB_BOOT__=$(($(date +%s)-B0))\"; \
         colab upload -s {ses} \"$TAR\" /content/src.tar.gz >/dev/null 2>&1; \
         rm -f \"$TAR\"; \
         printf '%s' {b64} | base64 -d > \"$SCR\"; \
         correr_celda() {{ cat \"$SCR\" | timeout {timeout_s} colab exec -s {ses} --timeout 0; }}; \
         correr_celda 2>&1 | tee \"$LOG\" || true; \
         if ! grep -q '__SENTINELA_COLAB_RC__=' \"$LOG\"; then \
           if ! colab status -s {ses} 2>&1 | grep -qiE 'not found|error'; then \
             echo 'colab: reconectando websocket (reintento 1/1)...' >&2; \
             correr_celda 2>&1 | tee \"$LOG\" || true; \
           fi; \
         fi; \
         colab usage 2>/dev/null || true",
        cita(dir_remoto),
        id_s = super::estado::sanitiza_segmento(&plan.id),
        ses = cita(sesion),
        b64 = cita(&b64_remoto),
    )
}

/// Script puro ejecutado dentro de la VM Colab (8 vCPU / 50 GiB RAM, nunca GPU).
pub(crate) fn script_colab_remoto(id: &str, dir_local: &str, jobs: u64, plan: &Plan) -> String {
    let es_xwin = plan.args.iter().any(|a| a == "xwin" || a.contains("x86_64-pc-windows"));
    let sqlx = if plan.raiz.join(".sqlx").is_dir() { "export SQLX_OFFLINE=true; " } else { "" };
    let args = plan.args.iter().map(|a| cita(a)).collect::<Vec<_>>().join(" ");
    let xwin_setup = if es_xwin {
        "if [ ! -x /content/cargo/bin/cargo-xwin ]; then \
           apt-get update -qq >/dev/null 2>&1 || sudo apt-get update -qq >/dev/null 2>&1; \
           apt-get install -y -qq --no-install-recommends lld llvm clang >/dev/null 2>&1 || sudo apt-get install -y -qq --no-install-recommends lld llvm clang >/dev/null 2>&1; \
           rustup target add x86_64-pc-windows-msvc >/dev/null 2>&1; \
           cargo install --locked cargo-xwin >/dev/null 2>&1; \
         fi; export XWIN_CACHE_DIR=/content/xwin-cache; "
    } else { "" };
    let seguro = super::estado::sanitiza_segmento(id);
    format!(
        "!bash -lc {}",
        cita(&format!(
            "set -o pipefail; mkdir -p /content/cargo /content/rustup /content/target /content/ws /tmp; \
             export CARGO_HOME=/content/cargo RUSTUP_HOME=/content/rustup PATH=/content/cargo/bin:$PATH \
                    CARGO_TARGET_DIR=/content/target/{seguro} TMPDIR=/tmp RUSTC_WRAPPER= CARGO_BUILD_JOBS={jobs}; \
             if [ ! -x /content/cargo/bin/cargo ]; then \
               if [ -f /content/drive/MyDrive/sentinela-colab/cargo-cache.tar ]; then \
                 tar -xf /content/drive/MyDrive/sentinela-colab/cargo-cache.tar -C /content >/dev/null 2>&1 || true; \
               fi; \
               if [ ! -x /content/cargo/bin/cargo ]; then \
                 curl -sSf https://sh.rustup.rs | sh -s -- -y --no-modify-path --profile minimal --default-toolchain stable >/dev/null 2>&1; \
               fi; \
             fi; \
             {xwin_setup}{sqlx}\
             rm -rf /content/ws/{dir}; tar -xzf /content/src.tar.gz -C /content/ws; \
             cd /content/ws/{dir} && cargo {args}; RC=$?; echo \"__SENTINELA_COLAB_RC__=$RC\"",
            dir = dir_local.replace('\'', ""),
        ))
    )
}

/// `sentinela colab up|status|stop`: gestión directa de la sesión `taller-cpu` en `dev66`.
pub fn ejecutar_cli(accion: &str) -> i32 {
    let Ok(ajustes) = crate::config::ajustes() else {
        eprintln!("sentinela colab: sin config.toml");
        return 2;
    };
    if !transporte::host_permitido(&ajustes.host, &ajustes.host) {
        eprintln!("sentinela colab: host '{}' no permitido", ajustes.host);
        return 2;
    }
    let orden = match accion {
        "up" => format!(
            "bash -lc {}",
            cita(&format!(
                "{ENV_COLAB}; mkdir -p \"$HOME/.local/share/sentinela\"; \
                 (! colab status -s {SESION_DEFECTO} 2>&1 | grep -qiE 'not found|error' || colab new -s {SESION_DEFECTO} --high-mem); \
                 date +%s > \"$HOME/.local/share/sentinela/colab-actividad.ts\"; \
                 colab status -s {SESION_DEFECTO}; colab usage"
            ))
        ),
        "status" => format!(
            "bash -lc {}",
            cita(&format!(
                "{ENV_COLAB}; test -f \"$HOME/.local/share/python_keyring/keyring_pass.cfg\" && echo 'keyring: ok' || echo 'keyring: falta'; \
                 colab sessions; colab usage"
            ))
        ),
        "stop" => format!(
            "bash -lc {}",
            cita(&format!(
                "{ENV_COLAB}; colab stop -s {SESION_DEFECTO} || true; \
                 rm -f \"$HOME/.local/share/sentinela/colab-actividad.ts\"; \
                 colab usage"
            ))
        ),
        _ => {
            eprintln!("sentinela colab: usa up | status | stop");
            return 64;
        }
    };
    let mut cmd = ssh_taller(&ajustes.host);
    cmd.arg(&orden);
    let Ok((codigo, cola)) = super::transmitir(cmd) else {
        return transporte::correr_heredando(&ajustes, &orden).unwrap_or(1);
    };
    super::creditos::guardar_colab_si_presente(&cola);
    codigo
}

fn ssh_taller(host: &str) -> Command {
    let mut cmd = Command::new(transporte::cliente());
    cmd.args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=20", host]);
    cmd
}

pub(crate) fn extraer_marcador_i32(texto: &str, prefijo: &str) -> Option<i32> {
    texto.lines().rev().find_map(|l| l.trim().strip_prefix(prefijo)?.trim().parse::<i32>().ok())
}

pub(crate) fn extraer_marcador_u64(texto: &str, prefijo: &str) -> Option<u64> {
    texto.lines().rev().find_map(|l| l.trim().strip_prefix(prefijo)?.trim().parse::<u64>().ok())
}

fn base64_ascii(datos: &[u8]) -> String {
    const TAB: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(datos.len().div_ceil(3) * 4);
    for c in datos.chunks(3) {
        let b0 = c[0] as usize;
        let b1 = *c.get(1).unwrap_or(&0) as usize;
        let b2 = *c.get(2).unwrap_or(&0) as usize;
        s.push(TAB[b0 >> 2] as char);
        s.push(TAB[((b0 & 3) << 4) | (b1 >> 4)] as char);
        s.push(if c.len() > 1 { TAB[((b1 & 15) << 2) | (b2 >> 6)] as char } else { '=' });
        s.push(if c.len() > 2 { TAB[b2 & 63] as char } else { '=' });
    }
    s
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
        semilla: None,
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use crate::rutas::Rutas;
    use std::path::PathBuf;

    fn plan_demo(args: &[&str]) -> Plan {
        Plan {
            id: "replica-sonido".into(),
            raiz: PathBuf::from("/tmp/replica-sonido"),
            rutas: Rutas { dir_remoto: String::new(), dir_logs: String::new(), target: String::new() },
            args: args.iter().map(|s| (*s).to_owned()).collect(),
            env: Vec::new(),
            prepath: Vec::new(),
            nombre_bd: None,
            base_bd: None,
            semilla: None,
        }
    }

    #[test]
    fn script_remoto_no_usa_gpu_y_fija_nvme() {
        let p = plan_demo(&["test", "--profile", "release-rapido", "rd_e3", "--", "--ignored"]);
        let s = script_colab_remoto("replica-sonido", "replica-sonido", 8, &p);
        assert!(s.contains("CARGO_TARGET_DIR=/content/target/replica-sonido"));
        assert!(s.contains("CARGO_BUILD_JOBS=8"));
        assert!(!s.contains("--gpu"));
        let sx = script_colab_remoto("sentinela", "sentinela", 8, &plan_demo(&["xwin", "build"]));
        assert!(sx.contains("cargo-xwin"));
    }

    #[test]
    fn extrae_marcadores_de_salida_colab() {
        let log = "compilando...\n__SENTINELA_COLAB_BYTES__=12345\n__SENTINELA_COLAB_RC__=0\n";
        assert_eq!(extraer_marcador_u64(log, "__SENTINELA_COLAB_BYTES__="), Some(12345));
        assert_eq!(extraer_marcador_i32(log, "__SENTINELA_COLAB_RC__="), Some(0));
        assert_eq!(extraer_marcador_i32("Connection was lost", "__SENTINELA_COLAB_RC__="), None);
    }
}
