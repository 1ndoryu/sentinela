//! SG-204: `run --colab` cuando no hay hueco Colab: corre la línea en una caja (freestyle/instabox).
//!
//! Reutiliza el ciclo de `cajas.rs` (despertar, preflight, empaquetar, transferir, pausar) y
//! reescribe las rutas `/content` de la celda Colab a las de la caja antes de ejecutar.

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use crate::cita::cita;
use crate::contexto::Contexto;
use crate::taller::{OverflowCfg, TrabajadorOverflow};

use super::cajas::{correr_script_largo, correr_script_largo_a_fichero, despertar, pausar_despues, preflight, transferir};
use super::estado::{leer_env, sanitiza_segmento};
use super::{clasificar, empaquetar, Clase};

/// SG-204: datos de un `run --colab` que cae a una caja (sin `Plan` de cargo).
pub(super) struct RunCaja<'a> {
    pub id: &'a str,
    pub raiz: &'a Path,
    pub comando: &'a [String],
    pub salida: Option<&'a Path>,
}

/// SG-204: resultado de un `run --colab` ejecutado en una caja.
pub(super) struct ResultadoRunCaja {
    pub clase: Clase,
    pub dur_s: u64,
    pub boot_s: u64,
    pub bytes: u64,
    pub linea_max: usize,
    pub causa: String,
    /// OVFAIL: cabeceras `error…` y `--> archivo:línea` de un fallo de compilación.
    pub detalle: Vec<String>,
}

/// SG-204: rutas `/content` de la celda Colab reescritas a las de la caja; `/content/node22/bin`
/// se deja tal cual (la caja usa su propio node).
pub(super) fn reescribir_rutas_caja(linea: &str, w: &TrabajadorOverflow, seguro: &str, dir_local: &str) -> String {
    let target = format!("{}/{}", w.target_dir.trim_end_matches('/'), seguro);
    let ws = format!("{}/{}", w.workspace_dir.trim_end_matches('/'), dir_local);
    linea
        .replace(&format!("/content/target/{seguro}"), &target)
        .replace(&format!("/content/ws/{dir_local}"), &ws)
        .replace("/content/cargo", &w.cargo_home)
        .replace("/content/rustup", "$HOME/.rustup")
}

pub(super) fn ejecutar_run_en_caja(ctx: &Contexto, run: &RunCaja<'_>, w: &TrabajadorOverflow, cfg: &OverflowCfg) -> anyhow::Result<ResultadoRunCaja> {
    let env = leer_env(&w.tipo);
    let inicio = Instant::now();
    despertar(w, &env)?;
    let boot_s = inicio.elapsed().as_secs();
    let resultado = (|| -> anyhow::Result<ResultadoRunCaja> {
        let mut libre_gb = preflight(w, &env)?;
        if libre_gb < w.min_libre_gb {
            libre_gb = preflight(w, &env)?;
            if libre_gb < w.min_libre_gb { anyhow::bail!("disco en {}: {libre_gb} GB tras podar", w.id); }
        }
        let tar = empaquetar(ctx, run.id, run.raiz, &w.id)?;
        let bytes = std::fs::metadata(&tar).map(|m| m.len()).unwrap_or(0);
        let timeout_s = w.timeout_s.unwrap_or(cfg.timeout_s);
        let subido = transferir(w, &env, &tar, timeout_s);
        let _ = std::fs::remove_file(&tar); // el tar temporal ya se intento subir: si no se borra, queda en tmp y se barre solo
        subido?;
        let dir_local = run.raiz.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| run.id.to_owned());
        let seguro = sanitiza_segmento(run.id);
        let linea = reescribir_rutas_caja(&crate::cita::unir(run.comando), w, &seguro, &dir_local);
        let (codigo, cola, linea_max) = correr_remoto_linea(w, &env, &seguro, &dir_local, &linea, timeout_s, run.salida)?;
        let causa = super::preparacion::causa_en_cola(&cola);
        let detalle = super::preparacion::detalle_de_error(&cola, 12);
        Ok(ResultadoRunCaja { clase: clasificar(codigo, &cola), dur_s: inicio.elapsed().as_secs(), boot_s, bytes, linea_max, causa, detalle })
    })();
    pausar_despues(w, &env);
    resultado
}

/// SG-204: como `correr_remoto` pero corre la línea del comando (no `cargo {args}`) con el
/// entorno de la caja; con `salida` escribe la salida completa al fichero (`--out`).
#[allow(clippy::too_many_arguments)]
fn correr_remoto_linea(
    w: &TrabajadorOverflow,
    env: &BTreeMap<String, String>,
    seguro: &str,
    dir_local: &str,
    linea: &str,
    timeout_s: u64,
    salida: Option<&Path>,
) -> anyhow::Result<(i32, String, usize)> {
    let ws = w.workspace_dir.trim_end_matches('/');
    let proyecto_dir = format!("{ws}/{dir_local}");
    let target = format!("{}/{}", w.target_dir.trim_end_matches('/'), seguro);
    let script = format!(
        "export PATH={cargo_home}/bin:$PATH CARGO_TARGET_DIR={target} CARGO_HOME={cargo_home} TMPDIR={tmp} RUSTC_WRAPPER= CARGO_BUILD_JOBS={jobs}; rm -rf {proyecto}; mkdir -p {proyecto} {target} {cargo_home} {tmp}; tar -xzf {ws}/src.tar.gz -C {ws}; cd {proyecto}; {linea} 2>&1",
        cargo_home = cita(&w.cargo_home), target = cita(&target), tmp = cita(&w.tmp_dir), jobs = w.jobs,
        proyecto = cita(&proyecto_dir), ws = cita(ws),
    );
    match salida {
        Some(ruta) => {
            let (codigo, stats, cola) = correr_script_largo_a_fichero(w, env, &script, timeout_s, ruta)?;
            super::resumen_salida(ruta, &stats);
            Ok((codigo, cola, stats.linea_max))
        }
        None => {
            let (codigo, cola) = correr_script_largo(w, env, &script, timeout_s)?;
            Ok((codigo, cola, 0))
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn sg204_reescribe_rutas_content_a_caja() {
        let w = TrabajadorOverflow {
            id: "freestyle-1".into(), tipo: "freestyle".into(),
            workspace_dir: "/home/ubuntu/ws".into(), target_dir: "/home/ubuntu/targets".into(),
            cargo_home: "/home/ubuntu/.cargo".into(), ..Default::default()
        };
        let linea = "cargo build --target-dir /content/target/mi-proy && ls /content/ws/mi-proy && /content/cargo/bin/cargo --version && cat /content/rustup/settings.toml && ls /content/node22/bin";
        let out = reescribir_rutas_caja(linea, &w, "mi-proy", "mi-proy");
        assert!(out.contains("--target-dir /home/ubuntu/targets/mi-proy"), "{out}");
        assert!(out.contains("ls /home/ubuntu/ws/mi-proy"), "{out}");
        assert!(out.contains("/home/ubuntu/.cargo/bin/cargo"), "{out}");
        assert!(out.contains("cat $HOME/.rustup/settings.toml"), "{out}");
        assert!(out.contains("ls /content/node22/bin"), "node22 se deja: {out}");
        assert!(!out.contains("/content/target"), "{out}");
        assert!(!out.contains("/content/ws"), "{out}");
        assert!(!out.contains("/content/cargo"), "{out}");
        assert!(!out.contains("/content/rustup"), "{out}");
        let ib = TrabajadorOverflow {
            id: "instabox-1".into(), tipo: "instabox".into(),
            workspace_dir: "/data/workspace/".into(), target_dir: "/data/targets/".into(),
            cargo_home: "/data/home/.cargo".into(), ..Default::default()
        };
        let out = reescribir_rutas_caja("cd /content/ws/otro && echo /content/target/otro/x", &ib, "otro", "otro");
        assert_eq!(out, "cd /data/workspace/otro && echo /data/targets/otro/x");
    }
}
