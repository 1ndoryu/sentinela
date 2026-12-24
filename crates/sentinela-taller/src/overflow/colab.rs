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
use crate::taller::TrabajadorOverflow;

use super::Clase;
use super::colab_cli::ssh_taller;
use super::preparacion::{base64_ascii, extraer_marcador_i32, extraer_marcador_u64};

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
    let script = script_dev66(&ctx.ajustes.dir_remoto, &dir_local, hermanas, exclusiones, w, plan, timeout_s, stall_efectivo(plan.stall_s, stall_cfg));
    let mut cmd = ssh_taller(&ctx.ajustes.host);
    cmd.arg(format!("bash -lc {} 2>&1", cita(&script)));
    let (codigo, cola) = super::transmitir(cmd)?;
    super::creditos::guardar_colab_si_presente(&cola);
    let total_s = inicio.elapsed().as_secs();
    let bytes = extraer_marcador_u64(&cola, "__SENTINELA_COLAB_BYTES__=").unwrap_or(0);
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

fn clasificar_salida_colab(codigo: i32, cola: &str) -> Clase {
    // SG-105: Allocation refused cierra con RC=0 sin correr el comando: es infra, no verde.
    if cola.contains("Allocation refused") { return Clase::Infra; }
    if let Some(rc) = extraer_marcador_i32(cola, "__SENTINELA_COLAB_RC__=") {
        return if rc == 0 { Clase::Codigo(0) } else { super::clasificar(rc, cola) };
    }
    // SG-47: sin marcador, la celda remota nunca terminó el comando (p. ej. `Allocation
    // refused` al pedir una sesión de más); el `colab usage` final no debe contar como éxito.
    let _ = codigo;
    if super::es_cuota_agotada(cola) {
        Clase::CuotaAgotada
    } else {
        Clase::Infra
    }
}

/// A0.3: ejecuta un comando arbitrario (`sentinela run --colab -- ...`) sobre árbol local en Colab Pro (8 vCPU).
pub fn correr_run_en_colab(
    ctx: &Contexto,
    id: &str,
    raiz: &std::path::Path,
    comando: &[String],
    salida: Option<&std::path::Path>,
) -> i32 {
    // SG-131: las sesiones vivas se consultan una vez para todo el reintento entre workers.
    let vivas = super::colab_cli::nombres_sesiones_vivas(&ctx.ajustes);
    correr_run_en_colab_int(ctx, id, raiz, comando, salida, &vivas, Vec::new())
}

/// SG-131: un intento de `run --colab` en un worker; ante infra y con otro viable, reintenta ahi.
fn correr_run_en_colab_int(
    ctx: &Contexto,
    id: &str,
    raiz: &std::path::Path,
    comando: &[String],
    salida: Option<&std::path::Path>,
    vivas: &Option<Vec<String>>,
    probados: Vec<String>,
) -> i32 {
    if !transporte::host_permitido(&ctx.ajustes.host, &ctx.ajustes.host) {
        eprintln!("sentinela run --colab: host '{}' no permitido", ctx.ajustes.host);
        return 2;
    }
    let dir_local = raiz.file_name().map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| id.to_owned());
    let mut excl: Vec<String> = super::EXCLUSIONES_FIJAS.iter().map(|s| (*s).to_owned()).collect();
    for p in ctx.taller.ignores(id) { excl.push(p.trim_matches('/').to_owned()); }
    let hermanas = super::hermanas_de(raiz);
    let mut colab_ws: Vec<TrabajadorOverflow> = ctx.taller.overflow.trabajadores.iter().filter(|w| w.tipo == "colab").cloned().collect();
    if colab_ws.is_empty() { colab_ws.push(TrabajadorOverflow { id: "colab-1".into(), tipo: "colab".into(), maquina: SESION_DEFECTO.into(), jobs: 8, ..Default::default() }); }
    colab_ws.sort_by_key(|w| w.prioridad);
    // SG-51: afinidad: prefiere la ultima sesion Colab de este proyecto (target caliente).
    if let Some(pref) = super::estado::ultimo_worker_colab_de(id) {
        if let Some(pos) = colab_ws.iter().position(|w| w.id == pref) { let w = colab_ws.remove(pos); colab_ws.insert(0, w); }
    }
    // SG-47: pool de hasta 6 sesiones: espera un slot libre (máx. 300 s) y lo retiene hasta el fin.
    let limite = Instant::now() + Duration::from_secs(300);
    let mut elegido = None;
    while elegido.is_none() {
        for w in &colab_ws {
            if probados.iter().any(|p| p == &w.id) || !super::colab_cli::sesion_viva_ok(w, vivas) { continue; }
            if let Some(slot) = super::estado::Slot::tomar_con_dueno(&w.id, id, "colab") { elegido = Some((w.clone(), slot)); break; }
        }
        if elegido.is_none() {
            if Instant::now() >= limite { break; }
            std::thread::sleep(Duration::from_secs(2));
        }
    }
    let Some((colab_w, _slot)) = elegido else {
        eprintln!("sentinela run --colab: todas las sesiones Colab del pool ocupadas tras 300 s de espera; reintenta en unos minutos");
        return 75;
    };
    // SG-68 REV-10: se respeta el `timeout_s` configurado tal cual (sin suelo de 3600).
    let timeout_s = colab_w.timeout_s.unwrap_or(ctx.taller.overflow.timeout_s);
    let seguro = super::estado::sanitiza_segmento(id);
    let linea = super::preparacion::reescribir_rutas_target(&crate::cita::unir(comando), &seguro);
    let remoto = script_colab_shell(id, &dir_local, colab_w.jobs, "", "", &linea);
    // SG-58: la capa `ref` (varios MB) solo se sube si el comando la menciona.
    let menciona_ref = comando.iter().any(|a| a == "ref" || a.contains("ref/"));
    let dest = DestinoColab { dir_remoto: &ctx.ajustes.dir_remoto, id, dir_local: &dir_local, hermanas: &hermanas, exclusiones: &excl, servir_ref: excl.iter().any(|p| p.trim_matches('/') == "ref") && menciona_ref };
    let script = script_dev66_con(&dest, &colab_w, &remoto, timeout_s, stall_efectivo(None, ctx.taller.overflow.stall_s));
    let mut cmd = ssh_taller(&ctx.ajustes.host);
    cmd.arg(format!("bash -lc {} 2>&1", cita(&script)));
    let inicio = Instant::now();
    eprintln!("[sentinela -> {} (colab) | run --colab | 0 bytes SSD]", colab_w.id);
    let mut linea_max_salida = 0usize;
    let (codigo, cola) = match salida {
        Some(ruta) => match super::transmitir_a_fichero(cmd, ruta, true) { Ok((c, s, cola)) => { linea_max_salida = s.linea_max; super::resumen_salida(ruta, &s); (c, cola) } Err(_) => return 2 },
        None => match super::transmitir(cmd) { Ok(v) => v, Err(_) => return 2 },
    };
    super::creditos::guardar_colab_si_presente(&cola);
    let dur = inicio.elapsed().as_secs();
    let boot_s = extraer_marcador_u64(&cola, "__SENTINELA_COLAB_BOOT__=").unwrap_or(0);
    let bytes = extraer_marcador_u64(&cola, "__SENTINELA_COLAB_BYTES__=").unwrap_or(0);
    let upload_s = extraer_marcador_u64(&cola, "__SENTINELA_COLAB_UPLOAD_S__=").unwrap_or(0);
    let cache_s = extraer_marcador_u64(&cola, "__SENTINELA_COLAB_CACHE_S__=").unwrap_or(0);
    registrar_glibc_vm(&colab_w.id, id, &cola);
    let clase = clasificar_salida_colab(codigo, &cola);
    // SG-95: el resultado de run --colab lleva la causa (npm infra sin texto era indiagnosticable).
    let base_run = match &clase { Clase::Codigo(0) => "ejecutado".to_owned(), Clase::Codigo(n) => format!("error:{n}:{}", super::preparacion::causa_en_cola(&cola)), Clase::Infra => format!("infra:{}", super::preparacion::causa_en_cola(&cola)), Clase::CuotaAgotada => "cuota-agotada".to_owned() };
    let resultado_run = if linea_max_salida > 1_000_000 { format!("{base_run}:aviso-salida-grande:linea_max={linea_max_salida}") } else { base_run };
    super::estado::registrar_run(&colab_w, id, comando, &resultado_run, super::estado::TelemetriaColab { total_s: dur, boot_s, bytes, upload_s, cache_s });
    // SG-131: el infra de run abre cooldown (como el despacho) y, si queda otro worker viable,
    // se reintenta alli en vez de devolver 1 con el pool entero disponible.
    if matches!(clase, Clase::Infra) {
        super::estado::anota_resultado(&colab_w.id, false, ctx.taller.overflow.cooldown_fallos, ctx.taller.overflow.cooldown_s);
        if super::colab_cli::hay_otro_worker_viable(&colab_ws, &probados, &colab_w.id, vivas) {
            eprintln!("sentinela run --colab: {} fallo por infraestructura; reintento en el siguiente worker", colab_w.id);
            let mut probados = probados;
            probados.push(colab_w.id.clone());
            return correr_run_en_colab_int(ctx, id, raiz, comando, salida, vivas, probados);
        }
    }
    let res = match clase {
        Clase::Codigo(0) => { crate::uso::registrar_motor(&colab_w.id, id, &comando.join(" "), "ok", dur, 0, 0, (dur as f64) * CU_POR_HORA / 3600.0); 0 }
        Clase::Codigo(n) => { crate::uso::registrar_motor(&colab_w.id, id, &comando.join(" "), &format!("error:{n}"), dur, 0, 0, (dur as f64) * CU_POR_HORA / 3600.0); n }
        Clase::CuotaAgotada => { crate::uso::registrar_motor(&colab_w.id, id, &comando.join(" "), "cuota-agotada", dur, 0, 0, 0.0); 75 }
        Clase::Infra => { crate::uso::registrar_motor(&colab_w.id, id, &comando.join(" "), "infra", dur, 0, 0, (dur as f64) * CU_POR_HORA / 3600.0); 1 }
    };
    res
}


// Destino, trabajador y plan ya vienen agrupados; partir la firma escondería el contrato de la plantilla (SG-76).
#[allow(clippy::too_many_arguments)]
fn script_dev66(
    dir_remoto: &str,
    dir_local: &str,
    hermanas: &[String],
    exclusiones: &[String],
    w: &TrabajadorOverflow,
    plan: &Plan,
    timeout_s: u64,
    stall_s: u64,
) -> String {
    let remoto = script_colab_remoto(&plan.id, dir_local, w.jobs, plan);
    let servir_ref = exclusiones.iter().any(|p| p.trim_matches('/') == "ref") && !matches!(plan.args.first().map(String::as_str), Some("check" | "clippy" | "build"));
    let dest = DestinoColab { dir_remoto, id: &plan.id, dir_local, hermanas, exclusiones, servir_ref };
    script_dev66_con(&dest, w, &remoto, timeout_s, stall_s)
}

struct DestinoColab<'a> {
    dir_remoto: &'a str,
    id: &'a str,
    dir_local: &'a str,
    hermanas: &'a [String],
    exclusiones: &'a [String],
    servir_ref: bool,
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
        format!("REFTAR=\"/tmp/sentinela-colab-ref-{id_s}_$$.tar.gz\"; if [ -d {ref_abs} ]; then tar -cf - --sort=name --directory={} {ref_rel} | gzip -n > \"$REFTAR\"; RSHA=$(sha256sum \"$REFTAR\" | cut -d' ' -f1); echo \"__SENTINELA_COLAB_REF_SHA__=$RSHA\"; R0=$(date +%s); SUBER=1; if [ -f \"$BASE/colab-ref-{ses_lock}.sha\" ] && [ \"$(cat \"$BASE/colab-ref-{ses_lock}.sha\")\" = \"$RSHA\" ]; then SUBER=0; fi; RB=$(stat -c%s \"$REFTAR\"); if [ \"$SUBER\" = 1 ] && [ \"$RB\" -ge 5242880 ]; then printf \"!bash -lc 'test -f /content/.sentinela-ref-%s.ok && echo SENTINELA_REF_OK'\\n\" \"$RSHA\" | timeout 120 colab exec -s {ses} --timeout 0 2>/dev/null | grep -q SENTINELA_REF_OK && SUBER=0; fi; if [ \"$SUBER\" = 1 ]; then if ! colab upload -s {ses} \"$REFTAR\" /content/ref.tar.gz >/dev/null 2>&1; then crear && colab upload -s {ses} \"$REFTAR\" /content/ref.tar.gz >/dev/null 2>&1; fi; fi; echo \"__SENTINELA_COLAB_REF_S__=$(( $(date +%s) - R0 ))\"; echo \"$RSHA\" > \"$BASE/colab-ref-{ses_lock}.sha\"; rm -f \"$REFTAR\"; fi; ", cita(dest.dir_remoto), id_s = super::estado::sanitiza_segmento(dest.id), ses_lock = super::estado::sanitiza_segmento(sesion), ses = cita(sesion))
    } else { String::new() };
    // SG-72 REV-16/37: la plantilla `dev66` vive en `scripts/colab-dev66.sh` con marcadores `%%…%%`.
    let plantilla = include_str!("../../../../scripts/colab-dev66.sh");
    plantilla
        .replace("%%ENV_COLAB%%", &format!("{ENV_COLAB} SENTINELA_COLAB_STALL_S={stall_s}"))
        .replace("%%DIR_REMOTO%%", &cita(dest.dir_remoto))
        .replace("%%excl%%", &excl)
        .replace("%%tops_txt%%", &tops_txt)
        .replace("%%capa_ref%%", &capa_ref)
        .replace("%%timeout_s%%", &timeout_s.to_string())
        .replace("%%b64%%", &cita(&b64_remoto))
        .replace("%%id_s%%", &super::estado::sanitiza_segmento(dest.id))
        .replace("%%ses%%", &cita(sesion))
        .replace("%%ses_lock%%", &super::estado::sanitiza_segmento(sesion))
        .to_owned()
}

/// Script puro ejecutado dentro de la VM Colab (8 vCPU / 50 GiB RAM, nunca GPU).
pub(crate) fn script_colab_remoto(id: &str, dir_local: &str, jobs: u64, plan: &Plan) -> String {
    let es_xwin = plan.args.iter().any(|a| a == "xwin" || a.contains("x86_64-pc-windows"));
    let sqlx = if plan.raiz.join(".sqlx").is_dir() { "export SQLX_OFFLINE=true; " } else { "" };
    let args = plan.args.iter().map(|a| cita(a)).collect::<Vec<_>>().join(" ");
        // SG-72 REV-30: `lld`/`llvm`/`clang` vienen de apt de la imagen Ubuntu 24.04 de la VM (sin pin: la imagen manda); Node, rustup y cargo-xwin van fijados con sha/version arriba/abajo.
    let xwin_setup = if es_xwin {
        "if [ ! -x /content/cargo/bin/cargo-xwin ]; then \
           apt-get update -qq >/dev/null 2>&1 || sudo apt-get update -qq >/dev/null 2>&1; \
           apt-get install -y -qq --no-install-recommends lld llvm clang >/dev/null 2>&1 || sudo apt-get install -y -qq --no-install-recommends lld llvm clang >/dev/null 2>&1; \
           rustup target add x86_64-pc-windows-msvc >/dev/null 2>&1; \
           cargo install --locked cargo-xwin --version 0.25.0 >/dev/null 2>&1; \
         fi; export XWIN_CACHE_DIR=/content/xwin-cache; "
    } else {
        // SG-65: en Colab tambien ld.lld en builds Linux (xwin usa su propio enlazador arriba).
        "command -v ld.lld >/dev/null 2>&1 && export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS=\"-C link-arg=-fuse-ld=lld\"; "
    };
    let clippy_setup = if plan.args.iter().take(2).any(|a| a == "clippy") {
        "rustup component add clippy >/dev/null 2>&1 || /content/cargo/bin/rustup component add clippy >/dev/null 2>&1 || true; "
    } else { "" };
    // SG-95: targets del plan (wasm32 siempre) instalados una vez por VM, sin red si ya estan.
    let targets_setup = super::preparacion::targets_de_plan(&plan.args).iter().map(|t| format!("rustup target list --installed 2>/dev/null | grep -qx {t} || rustup target add {t} >/dev/null 2>&1 || true; ")).collect::<String>();
    script_colab_shell(id, dir_local, jobs, &format!("{xwin_setup}{clippy_setup}{targets_setup}"), sqlx, &format!("cargo {args}"))
}

fn script_colab_shell(id: &str, dir_local: &str, jobs: u64, xwin_setup: &str, sqlx: &str, cmd_linea: &str) -> String {
    let seguro = super::estado::sanitiza_segmento(id);
    let dir = dir_local.replace('\'', "");
    format!("!bash -lc {}", cita(&format!("{}{}", celda_preambulo(&seguro, jobs, xwin_setup, sqlx), celda_cierre(&dir, cmd_linea))))
}

fn celda_preambulo(seguro: &str, jobs: u64, xwin_setup: &str, sqlx: &str) -> String {
    format!(
            "set -o pipefail; mkdir -p /content/cargo /content/rustup /content/target /content/ws /tmp; \
             export CARGO_HOME=/content/cargo RUSTUP_HOME=/content/rustup \
                    PATH=/content/target/{seguro}/release-rapido:/content/target/{seguro}/release:/content/node22/bin:/content/cargo/bin:$PATH \
                    CARGO_TARGET_DIR=/content/target/{seguro} TMPDIR=/tmp RUSTC_WRAPPER= CARGO_BUILD_JOBS={jobs} \
                    NO_COLOR=1 CARGO_TERM_PROGRESS_WHEN=never CARGO_PROFILE_DEV_DEBUG=line-tables-only CARGO_INCREMENTAL=0; \
             {bootstrap}\
             echo \"[colab-prep] xwin/sqlx\"; {xwin_setup}{sqlx}"
        , bootstrap = celda_bootstrap()
    )
}

fn celda_bootstrap() -> String {
             "echo \"[colab-prep] base\"; \
             echo \"[colab-prep] node\"; if [ ! -x /content/node22/bin/node ] && ! command -v node >/dev/null 2>&1; then mkdir -p /content/node22; curl -sL https://nodejs.org/dist/v22.14.0/node-v22.14.0-linux-x64.tar.gz -o /tmp/node22.tar.gz && echo \"9d942932535988091034dc94cc5f42b6dc8784d6366df3a36c4c9ccb3996f0c2  /tmp/node22.tar.gz\" | sha256sum -c - >/dev/null && tar -xzf /tmp/node22.tar.gz -C /content/node22 --strip-components=1; fi; \
             echo \"[colab-prep] rustup\"; if [ ! -x /content/cargo/bin/cargo ]; then \
               if [ -f /content/drive/MyDrive/sentinela-colab/cargo-cache.tar ]; then \
                 tar -xf /content/drive/MyDrive/sentinela-colab/cargo-cache.tar -C /content >/dev/null 2>&1 || true; \
               fi; \
               if [ ! -x /content/cargo/bin/cargo ]; then \
                 curl -sSf https://sh.rustup.rs | sh -s -- -y --no-modify-path --profile minimal --default-toolchain 1.96.0 >/dev/null 2>&1; \
               fi; \
             fi;".to_owned()
}

fn celda_cierre(dir: &str, cmd_linea: &str) -> String {
    format!(
             "echo \"[colab-prep] src\"; SHA_R=$(sha256sum /content/src.tar.gz 2>/dev/null | cut -d' ' -f1); if [ -n \"$SHA_R\" ] && [ -f \"/content/.sentinela-src-$SHA_R.ok\" ] && [ -d \"/content/ws/{dir}\" ]; then echo \"__SENTINELA_COLAB_SRC_CACHE__=1\"; else rm -rf /content/ws/{dir}; tar -xzf /content/src.tar.gz -C /content/ws && touch \"/content/.sentinela-src-$SHA_R.ok\"; fi; \
             echo \"[colab-prep] ref\"; if [ -f /content/ref.tar.gz ]; then RSHA_R=$(sha256sum /content/ref.tar.gz 2>/dev/null | cut -d' ' -f1); if [ -n \"$RSHA_R\" ] && {{ [ ! -f \"/content/.sentinela-ref-$RSHA_R.ok\" ] || [ ! -d \"/content/ws/{dir}/ref\" ]; }}; then rm -rf /content/ws/{dir}/ref; tar -xzf /content/ref.tar.gz -C /content/ws && touch \"/content/.sentinela-ref-$RSHA_R.ok\" && echo \"__SENTINELA_COLAB_REF_EXTRACT__=1\"; fi; fi; \
             echo \"__SENTINELA_COLAB_GLIBC__=$(ldd --version 2>/dev/null | head -1)\"; \
             echo \"[colab-prep] cmd\"; cd /content/ws/{dir} && {{ {cmd_linea} & CMD_PID=$!; ( while kill -0 $CMD_PID 2>/dev/null; do sleep 30; echo \"[colab] vivo: el comando sigue ($SECONDSs)\"; done ) & LATIDO=$!; wait $CMD_PID; RC=$?; kill $LATIDO 2>/dev/null; echo \"__SENTINELA_COLAB_RC__=$RC\"; }}"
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
mod pruebas {

    #[test]
    fn sg72_plantilla_dev66_pasa_bash_n() {
        let ruta = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../scripts/colab-dev66.sh");
        assert!(ruta.is_file(), "falta la plantilla en {} (include_str! la necesita al compilar)", ruta.display());
        if let Ok(salida) = std::process::Command::new("bash").args(["-n"]).arg(&ruta).output() {
            assert!(salida.status.success(), "bash -n {}: {}", ruta.display(), String::from_utf8_lossy(&salida.stderr));
        }
    }



    #[test]
    fn sg71_sesiones_desde_config() {
        let mut w = TrabajadorOverflow { tipo: "colab".into(), maquina: "taller-cpu-x".into(), ..Default::default() };
        assert_eq!(super::sesiones_desde(&[w.clone()]), vec!["taller-cpu-x".to_owned()]);
        w.maquina = String::new();
        assert!(super::sesiones_desde(&[w]).is_empty(), "sin maquina no hay sesion");
        let otro = TrabajadorOverflow { tipo: "freestyle".into(), maquina: "fs-1".into(), ..Default::default() };
        assert!(super::sesiones_desde(&[otro]).is_empty(), "solo colab");
    }

    #[test]
    fn sg76_celda_con_preambulo_latido_y_stall_configurable() {
        let celda = super::script_colab_shell("x", "x", 8, "", "", "sleep 5");
        let plantilla = std::fs::read_to_string(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../scripts/colab-dev66.sh")).unwrap_or_default();
        assert!(plantilla.contains("PYTHONUNBUFFERED=1 stdbuf -oL -eL"), "sin buffering en colab exec");
        assert!(plantilla.contains("tail -c +$((EMIT+1))"), "streaming real en vivo desde $LOG");
        assert!(celda.contains("[colab-prep] cmd"), "preambulo por etapas: {celda}");
        assert!(celda.contains("[colab] vivo: el comando sigue"), "latido de 0 % CPU: {celda}");
        assert!(celda.contains("kill -0 $CMD_PID"), "el latido muere con el comando: {celda}");
        assert_eq!(super::stall_desde_env(Some("300")), Some(300));
        assert_eq!(super::stall_desde_env(Some("0")), None);
        assert_eq!(super::stall_desde_env(None), None);
    }

    #[test]
    fn sg68_timeout_configurado_y_glibc_en_vivo() {
        let w = crate::taller::TrabajadorOverflow { maquina: "taller-cpu".to_owned(), ..Default::default() };
        let dest = super::DestinoColab { dir_remoto: "/home/dev/taller", id: "x", dir_local: "x", hermanas: &[], exclusiones: &[], servir_ref: false };
        let script = super::script_dev66_con(&dest, &w, "true", 1200, 240);
        assert!(script.contains("SENTINELA_COLAB_STALL_S=240"), "stall_s de config llega a la plantilla: {script}");
        assert!(script.contains("timeout 1200 colab exec"), "sin suelo de 3600: respeta timeout_s=1200");
        let celda = super::script_colab_shell("x", "x", 8, "", "", "true");
        assert!(celda.contains("__SENTINELA_COLAB_GLIBC__="), "la celda reporta su glibc en vivo");
        assert_eq!(super::glibc_vm_de("__SENTINELA_COLAB_GLIBC__=ldd (Ubuntu GLIBC 2.39-0ubuntu8.13) 2.39"), Some((2, 39)));
        assert!(celda.contains("9d942932535988091034dc94cc5f42b6dc8784d6366df3a36c4c9ccb3996f0c2"), "Node con sha256 verificado");
        assert!(celda.contains("--default-toolchain 1.96.0"), "rustup fijado a la toolchain de la 66");
        let xwin = super::script_colab_remoto("replica-sonido", "replica-sonido", 8, &plan_demo(&["xwin", "build"]));
        assert!(xwin.contains("cargo install --locked cargo-xwin --version 0.25.0"), "cargo-xwin fijado: {xwin}");
    }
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
            semilla: None, stall_s: None,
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
        assert!(sx.contains("NO_COLOR=1"));
        assert_eq!(
            crate::overflow::preparacion::reescribir_rutas_target("/var/tmp/glory-target/replica-sonido_main/release-rapido/replica-sonido copiar", "replica-sonido"),
            "/content/target/replica-sonido/release-rapido/replica-sonido copiar"
        );
    }

    #[test]
    fn clippy_en_colab_instala_el_componente_solo_si_se_pide() {
        let con = script_colab_remoto("sentinela", "sentinela", 8, &plan_demo(&["clippy", "--all-targets", "--", "-D", "warnings"]));
        assert!(con.contains("rustup component add clippy"));
        let sin = script_colab_remoto("sentinela", "sentinela", 8, &plan_demo(&["check"]));
        assert!(!sin.contains("rustup component add clippy"));
    }

    #[test]
    fn script_colab_serializa_creacion_con_candado() {
        let w = TrabajadorOverflow { id: "colab-1".into(), tipo: "colab".into(), jobs: 8, ..Default::default() };
        let dest = DestinoColab { dir_remoto: "~/taller", id: "replica-sonido", dir_local: "replica-sonido", hermanas: &[], exclusiones: &[], servir_ref: false };
        let s = script_dev66_con(&dest, &w, "echo ok", 60, 240);
        assert!(s.contains("colab-crear-taller-cpu.lock"));
        assert!(s.contains("flock 9"));
        assert!(s.contains("crear() {"));
        let w2 = TrabajadorOverflow { id: "colab-2".into(), tipo: "colab".into(), maquina: "taller-cpu-2".into(), jobs: 8, ..Default::default() };
        let s2 = script_dev66_con(&dest, &w2, "echo ok", 60, 240);
        assert!(s2.contains("colab-crear-taller-cpu-2.lock"));
        assert!(s2.contains("'taller-cpu-2'"));
    }

    #[test]
    fn sg51_tar_determinista_y_subida_saltable_por_hash() {
        let w = TrabajadorOverflow { id: "colab-1".into(), tipo: "colab".into(), jobs: 8, ..Default::default() };
        let dest = DestinoColab { dir_remoto: "~/taller", id: "replica-sonido", dir_local: "replica-sonido", hermanas: &[], exclusiones: &[], servir_ref: false };
        let s = script_dev66_con(&dest, &w, "echo ok", 60, 240);
        assert!(s.contains("-c --sort=name"));
        assert!(s.contains("sha256sum"));
        assert!(s.contains(".sentinela-src-"));
        assert!(s.contains("__SENTINELA_COLAB_UPLOAD_S__="));
        let remoto = script_colab_remoto("replica-sonido", "replica-sonido", 8, &plan_demo(&["check"]));
        assert!(remoto.contains("__SENTINELA_COLAB_SRC_CACHE__=1"));
    }

    #[test]
    fn sg52_sin_cache_cargo_tras_medicion_fase0() {
        // Fase 0 (2026-12-23): t_fetch ~2 s (sentinela) frente a ~120 s de subir
        // la cache de 346 MB por sesion fría; ninguna capa supera 2x su subida.
        let w = TrabajadorOverflow { id: "colab-1".into(), tipo: "colab".into(), jobs: 8, ..Default::default() };
        let dest = DestinoColab { dir_remoto: "~/taller", id: "replica-sonido", dir_local: "replica-sonido", hermanas: &[], exclusiones: &[], servir_ref: false };
        let s = script_dev66_con(&dest, &w, "echo ok", 60, 240);
        assert!(!s.contains("CACHE_TAR"));
        assert!(!s.contains("colab-cache"));
        assert!(!s.contains(".sentinela-cargo-"));
        let remoto = script_colab_remoto("replica-sonido", "replica-sonido", 8, &plan_demo(&["check"]));
        assert!(!remoto.contains("/content/cargo-cache.tar.gz"));
        assert!(!remoto.contains("CSHA_R"));
        assert!(remoto.contains("/content/node22/bin/node"));
        let excl_ref = vec!["ref".to_owned()];
        let dest_ref = DestinoColab { dir_remoto: "~/taller", id: "replica-sonido", dir_local: "replica-sonido", hermanas: &[], exclusiones: &excl_ref, servir_ref: true };
        let sref = script_dev66_con(&dest_ref, &w, "echo ok", 60, 240);
        assert!(sref.contains("/content/ref.tar.gz") && sref.contains(".sentinela-ref-") && sref.contains("colab-ref-"), "falta la capa ref");
        assert!(!s.contains("ref.tar.gz"), "sin servir_ref no debe subir ref");
        assert!(remoto.contains("__SENTINELA_COLAB_REF_EXTRACT__=1"));
        assert!(remoto.contains("[ ! -d \"/content/ws/replica-sonido/ref\" ]"), "SG-143: ref debe re-extraerse si falta el directorio aunque el .ok siga");
    }

    #[test]
    fn detener_apaga_todas_las_sesiones_del_pool() {
        let pool: Vec<String> = ["taller-cpu", "taller-cpu-2", "taller-cpu-3", "taller-cpu-4", "taller-cpu-5", "taller-cpu-6"].iter().map(|s| s.to_string()).collect();
        let s = super::super::colab_cli::script_detener_taller(&pool);
        for n in ["taller-cpu", "taller-cpu-2", "taller-cpu-3", "taller-cpu-4", "taller-cpu-5", "taller-cpu-6"] {
            assert!(s.contains(n), "falta {n}");
        }
        assert!(s.contains("colab stop -s"));
        assert!(s.contains("colab usage"));
    }

    #[test]
    fn limpiar_huerfanas_usa_la_api_de_colab_solo_con_endpoints_sin_sesion_local() {
        let s = super::super::colab_cli::script_limpiar_huerfanas();
        assert!(s.contains("sync_sessions"));
        assert!(s.contains("state.client.unassign"));
        assert!(s.contains("not in k"));
        assert!(s.contains("colab usage"));
    }

    #[test]
    fn fallo_de_cargo_con_saldo_normal_no_es_cuota_agotada() {
        let fixture = include_str!("../../tests/fixtures/colab_falso_cuota.txt");
        assert_eq!(clasificar_salida_colab(0, fixture), Clase::Codigo(101));
        let sin_marca = fixture.replace("__SENTINELA_COLAB_RC__=101\n", "");
        assert_eq!(clasificar_salida_colab(1, &sin_marca), Clase::Infra);
        assert_eq!(clasificar_salida_colab(0, &sin_marca), Clase::Infra);
        assert_eq!(clasificar_salida_colab(0, "[colab] Allocation refused (precondition failed)"), Clase::Infra);
        // SG-105: ni con RC=0 (la plantilla cierra sin correr el comando si Google rechaza la asignacion).
        assert_eq!(clasificar_salida_colab(0, "[colab] Allocation refused\n__SENTINELA_COLAB_RC__=0"), Clase::Infra);
        let real = "error: build\n__SENTINELA_COLAB_RC__=1\nQuota exceeded: compute units exhausted";
        assert_eq!(clasificar_salida_colab(1, real), Clase::CuotaAgotada);
    }

    #[test]
    fn extrae_marcadores_de_salida_colab() {
        let log = "compilando...\n__SENTINELA_COLAB_BYTES__=12345\n__SENTINELA_COLAB_RC__=0\n";
        assert_eq!(extraer_marcador_u64(log, "__SENTINELA_COLAB_BYTES__="), Some(12345));
        assert_eq!(extraer_marcador_i32(log, "__SENTINELA_COLAB_RC__="), Some(0));
        assert_eq!(extraer_marcador_i32("Connection was lost", "__SENTINELA_COLAB_RC__="), None);
    }
}
