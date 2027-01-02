/*! `uso` del taller: auditoría de suites completas y telemetría por motor.

La decisión y el registro de suites viven en `sentinela_base::uso`; aquí quedan los comandos
que leen `uso.log`/`motores.log` y la telemetría de ejecuciones por motor. */

use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;

use sentinela_base::uso::{ahora, resumir};

pub use sentinela_base::uso::{
    aviso_release_lento, comprobar, con_perfil_rapido_si_ignored, decidir, registrar_en, ruta_log, Decision,
    DENEGADA, PERMITIDA,
};

/// `sentinela uso [--horas N] [--motores]`: auditoría de suites completas y telemetría por motor.
pub fn ejecutar(horas: Option<u64>, motores: bool) -> i32 {
    if motores { return ejecutar_motores(horas); }
    let ruta = ruta_log();
    let texto = match std::fs::read_to_string(&ruta) {
        Ok(t) => t,
        Err(_) => { println!("sin registros en {} todavía", ruta.display()); return 0; }
    };
    let desde = horas.map(|h| ahora().saturating_sub((h * 3600) as i64)).unwrap_or(i64::MIN);
    let conteo = resumir(&texto, desde);
    let mut total = 0usize;
    for ((proyecto, resultado), n) in &conteo {
        println!("{proyecto} {resultado} {n}");
        total += n;
    }
    println!("total {total}");
    println!("\n{}", crate::overflow::creditos::linea_pool_desde_config());
    0
}

/// Ruta del registro unificado de ejecuciones por motor; `SENTINELA_MOTORES_LOG` lo redirige.
pub fn ruta_motores_log() -> PathBuf {
    if let Some(ruta) = std::env::var_os("SENTINELA_MOTORES_LOG") { return PathBuf::from(ruta); }
    let casa = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    casa.join(".local").join("share").join("sentinela").join("motores.log")
}

/// V202: un campo TSV no puede llevar tabulador ni salto de linea (la causa del infra puede traerlos).
fn limpia_campo(s: &str) -> String {
    s.chars().map(|c| if matches!(c, '\t' | '\n' | '\r') { ' ' } else { c }).collect()
}

/// V202: resultado de motores.log para un `infra`, con su causa visible en una linea acotada.
pub fn res_infra(msg: &str) -> String {
    let causa: String = msg.chars().map(|c| if c.is_control() { ' ' } else { c }).take(160).collect();
    format!("infra:{}", causa.trim())
}

/// Registra cualquier corrida (`R:`, `66`, `colab-1`, `freestyle-1`, `instabox-1`) en `motores.log`.
#[allow(clippy::too_many_arguments)]
pub fn registrar_motor(
    motor: &str,
    proyecto: &str,
    cmd: &str,
    resultado: &str,
    duracion_s: u64,
    boot_s: u64,
    bytes: u64,
    cu_estimado: f64,
) {
    let limpio = limpia_campo(cmd);
    let resultado = limpia_campo(resultado);
    let linea = format!(
        "{}\t{motor}\t{proyecto}\t{limpio}\t{resultado}\t{duracion_s}\t{boot_s}\t{bytes}\t{cu_estimado:.4}\n",
        ahora()
    );
    let ruta = ruta_motores_log();
    if let Some(padre) = ruta.parent() {
        if let Err(e) = std::fs::create_dir_all(padre) {
            eprintln!("sentinela: no se pudo crear {}: {e}", padre.display());
        }
    }
    match std::fs::OpenOptions::new().create(true).append(true).open(&ruta) {
        Ok(mut f) => {
            if let Err(e) = f.write_all(linea.as_bytes()) {
                eprintln!("sentinela: motores.log no escrito ({}): {e}", ruta.display());
            }
        }
        Err(e) => eprintln!("sentinela: motores.log no escribible ({}): {e}", ruta.display()),
    }
}

#[derive(Default)]
struct ResumenMotor {
    runs: usize,
    ok: usize,
    err_cmd: usize,
    infra: usize,
    reencolado: usize,
    cuota: usize,
    duraciones: Vec<u64>,
    bytes: u64,
    cu: f64,
}

type TopLento = (u64, String, String, String);
type ResumenMotores = (BTreeMap<String, ResumenMotor>, Vec<TopLento>);

fn motor_agrupado(motor: &str) -> String {
    if motor.starts_with("github-actions-") { "github-actions".to_owned() }
    else if motor == "taller-66" { "66".to_owned() }
    else { motor.to_owned() }
}

fn resumir_motores(texto: &str, desde: i64) -> ResumenMotores {
    let mut por_motor: BTreeMap<String, ResumenMotor> = BTreeMap::new();
    let mut top: Vec<TopLento> = Vec::new();
    for linea in texto.lines() {
        let c: Vec<&str> = linea.split('\t').collect();
        if c.len() < 9 { continue; }
        let Ok(ep) = c[0].parse::<i64>() else { continue; };
        if ep < desde { continue; }
        // SG-169: `iniciado` es una fila de arranque que luego se cierra con `ok`/`error`.
        if c[4] == "iniciado" { continue; }
        let dur = c[5].parse::<u64>().unwrap_or(0);
        let motor = motor_agrupado(c[1]);
        let entry = por_motor.entry(motor.clone()).or_default();
        entry.runs += 1;
        match c[4] {
            "ok" => entry.ok += 1,
            "reencolado" => entry.reencolado += 1,
            r if r.starts_with("cuota") => entry.cuota += 1,
            r if r.starts_with("error") || r == "fallo" => entry.err_cmd += 1,
            _ => entry.infra += 1,
        }
        entry.duraciones.push(dur);
        entry.bytes = entry.bytes.saturating_add(c[7].parse::<u64>().unwrap_or(0));
        entry.cu += c[8].parse::<f64>().unwrap_or(0.0);
        top.push((dur, c[2].to_owned(), motor, c[3].to_owned()));
    }
    top.sort_by_key(|a| std::cmp::Reverse(a.0));
    top.truncate(5);
    (por_motor, top)
}

fn ejecutar_motores(horas: Option<u64>) -> i32 {
    let ruta = ruta_motores_log();
    let Ok(texto) = std::fs::read_to_string(&ruta) else {
        println!("sin registros en {} todavía", ruta.display());
        return 0;
    };
    let desde = horas.map(|h| ahora().saturating_sub((h * 3600) as i64)).unwrap_or(i64::MIN);
    let (por_motor, top) = resumir_motores(&texto, desde);
    if por_motor.is_empty() { println!("sin corridas en el rango pedido"); return 0; }
    println!("{:<12} {:>4} {:>4} {:>7} {:>5} {:>8} {:>5} {:>7} {:>7} {:>7} {:>8}", "motor", "runs", "ok", "err_cmd", "infra", "reencol", "cuota", "med_s", "p95_s", "MB", "CU_est");
    for (m, mut r) in por_motor {
        r.duraciones.sort_unstable();
        let n = r.duraciones.len().max(1);
        let media = r.duraciones.iter().sum::<u64>() as f64 / n as f64;
        let p95 = r.duraciones[(n * 95 / 100).min(n - 1)];
        println!("{m:<12} {:>4} {:>4} {:>7} {:>5} {:>8} {:>5} {:>7.1} {:>7} {:>7.1} {:>8.3}",
            r.runs, r.ok, r.err_cmd, r.infra, r.reencolado, r.cuota, media, p95, r.bytes as f64 / 1_048_576.0, r.cu);
    }
    if !top.is_empty() {
        println!("\ntop 5 comandos mas lentos:");
        for (dur, proy, m, cmd) in top {
            println!("  {dur:>4}s  {proy:<18} {m:<12} {cmd}");
        }
    }
    println!("\n{}", crate::gestion::kaggle::linea_uso());
    println!("\n{}", crate::overflow::creditos::linea_pool_desde_config());
    0
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn v202_limpia_campo_quita_tabuladores_y_saltos() {
        assert_eq!(limpia_campo("infra:fallo\tgrave\nlinea\r"), "infra:fallo grave linea ");
        assert_eq!(limpia_campo("ok"), "ok");
        assert_eq!(res_infra("disco en freestyle-1: 1 GB tras podar\n"), "infra:disco en freestyle-1: 1 GB tras podar");
    }

    #[test]
    fn resume_motores_y_top_lentos() {
        let muestra = "100\tR:\tsentinela\tcheck\tok\t1\t0\t0\t0.0000\n\
                       200\tcolab-1\treplica-sonido\ttest --ignored\tok\t338\t4\t1048576\t0.0244\n\
                       300\tfreestyle-1\tpulso-vst\tclippy\tinfra\t45\t10\t524288\t0.0000\n\
                       350\tfreestyle-1\tpulso-vst\tcheck\terror:101\t12\t0\t0\t0.0000\n\
                       360\t66\tsentinela\tup\tiniciado\t0\t0\t0\t0.0000\n";
        let (res, top) = resumir_motores(muestra, 0);
        assert_eq!(res.get("colab-1").map(|r| r.ok), Some(1));
        let f = res.get("freestyle-1").expect("freestyle-1");
        assert_eq!((f.runs, f.ok, f.err_cmd, f.infra), (2, 0, 1, 1));
        assert!(!res.contains_key("66"), "iniciado no cuenta como corrida");
        assert_eq!(top.first().map(|t| t.0), Some(338));
    }

    #[test]
    fn agrupa_github_actions_por_prefijo() {
        let muestra = "100\tgithub-actions-111\tsentinela\tself-install\tok\t7\t0\t1048576\t0.0000\n\
                       200\tgithub-actions-222\tsentinela\tself-install\tok\t15\t0\t2097152\t0.0000\n\
                       300\tgithub-actions-111\tsentinela\tself-install\tinfra\t9\t0\t524288\t0.0000\n\
                       400\tR:\tsentinela\tcheck\tok\t1\t0\t0\t0.0000\n";
        let (res, top) = resumir_motores(muestra, 0);
        let g = res.get("github-actions").expect("grupo github-actions");
        assert_eq!((g.runs, g.ok, g.err_cmd, g.infra), (3, 2, 0, 1));
        assert_eq!(g.bytes, 3_670_016);
        assert_eq!(res.len(), 2);
        assert!(res.keys().all(|k| !k.starts_with("github-actions-")));
        assert!(top.iter().all(|t| t.2 != "github-actions-111" && t.2 != "github-actions-222"));
    }

    #[test]
    fn sg169_unifica_taller_66_y_separa_err_cmd_de_infra() {
        let muestra = "100\ttaller-66\tsentinela\tself-install\tok\t7\t0\t0\t0.0000\n\
                       200\t66\tsentinela\tcheck\terror:101\t3\t0\t0\t0.0000\n\
                       300\t66\tsentinela\tcheck\tinfra\t4\t0\t0\t0.0000\n";
        let (res, _) = resumir_motores(muestra, 0);
        let m = res.get("66").expect("66 agrupado");
        assert_eq!((m.runs, m.ok, m.err_cmd, m.infra), (3, 1, 1, 1));
        assert!(!res.contains_key("taller-66"));
    }

    #[test]
    fn v59_separa_reencolado_y_cuota_de_infra() {
        let muestra = "100\tpool\tsentinela\tcheck\treencolado\t5\t0\t0\t0.0000\n\
                       200\tcolab-1\tsentinela\tcheck\tcuota-agotada\t3\t0\t0\t0.0000\n\
                       300\tcolab-1\tsentinela\tcheck\tinfra:Allocation refused\t4\t0\t0\t0.0000\n\
                       400\tcolab-1\tsentinela\tcheck\tinfra\t2\t0\t0\t0.0000\n";
        let (res, _) = resumir_motores(muestra, 0);
        let p = res.get("pool").expect("pool");
        assert_eq!((p.runs, p.ok, p.err_cmd, p.infra, p.reencolado, p.cuota), (1, 0, 0, 0, 1, 0));
        let c = res.get("colab-1").expect("colab-1");
        assert_eq!((c.runs, c.ok, c.err_cmd, c.infra, c.reencolado, c.cuota), (3, 0, 0, 2, 0, 1));
    }
}
