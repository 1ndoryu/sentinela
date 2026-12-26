/*! `uso` (SG-12): cada suite completa pedida queda anotada antes de correr, y el candado
de nivel la deniega en el acto cuando el alcance real no la pide.

[por que decidir aquí y no en cada comando] El mismo contraste (nivel real del diff contra
nivel pedido) hace falta en `test`, en `alcance` y en `cargo test`; si viviera en cada uno,
divergiría en silencio. Aquí es una sola función pura (`decidir`) más el efecto (aviso,
registro y `75`). Nunca lee stdin: en segundo plano nadie pregunta, y colgar la corrida
sería peor que denegarla.

[por que `uso.log` plano y no el sello] El sello dice qué pasó en verde; esto dice qué se
pidió correr y qué se cortó. Es un registro de operaciones, como `esperas.log` de `cm-heavy`:
una línea por decisión, agregable con `sentinela uso` sin abrir sesiones. */

use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use sentinela_alcance::nivel::Nivel;

pub const DENEGADA: &str = "denegada";
pub const PERMITIDA: &str = "permitida";

/// ¿La suite completa pedida puede correr? Sin flag+motivo, solo si el alcance real ya es completo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision { Permitir, Denegar }

pub fn decidir(real: Nivel, pedido: Nivel, completa: bool, motivo: Option<&str>) -> Decision {
    if pedido < Nivel::Completo || real == Nivel::Completo { return Decision::Permitir; }
    match motivo {
        Some(m) if completa && !m.trim().is_empty() => Decision::Permitir,
        _ => Decision::Denegar,
    }
}

/// Ruta del registro; `SENTINELA_USO_LOG` lo mueve (pruebas con caja aislada).
pub fn ruta_log() -> PathBuf {
    if let Some(ruta) = std::env::var_os("SENTINELA_USO_LOG") { return PathBuf::from(ruta); }
    let casa = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    casa.join(".local").join("share").join("sentinela").join("uso.log")
}

fn ahora() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Anota una decisión. Formato TSV: época, proyecto, huella, nivel real, nivel pedido,
/// flag (0/1), motivo sin tabuladores, resultado. Mejor esfuerzo: si no se puede escribir
/// se avisa, pero no se tumba la corrida por el registro.
#[allow(clippy::too_many_arguments)]
pub fn registrar_en(ruta: &Path, proyecto: &str, huella: &str, real: Nivel, pedido: Nivel,
                   completa: bool, motivo: Option<&str>, resultado: &str) {
    let motivo: String = motivo.unwrap_or("").chars().map(|c| if c == '\t' || c == '\n' || c == '\r' { ' ' } else { c }).collect();
    let linea = format!("{}\t{proyecto}\t{huella}\t{}\t{}\t{}\t{motivo}\t{resultado}\n",
        ahora(), real.etiqueta(), pedido.etiqueta(), u8::from(completa));
    if let Some(padre) = ruta.parent() {
        if let Err(e) = std::fs::create_dir_all(padre) {
            eprintln!("sentinela: no se pudo crear {}: {e}", padre.display());
        }
    }
    let mut f = match std::fs::OpenOptions::new().create(true).append(true).open(ruta) {
        Ok(f) => f,
        Err(e) => { eprintln!("sentinela: uso.log no escribible ({}): {e}", ruta.display()); return; }
    };
    if let Err(e) = f.write_all(linea.as_bytes()) {
        eprintln!("sentinela: uso.log no escrito ({}): {e}", ruta.display());
    }
}

/// El candado: contrasta, avisa una línea, registra y deniega con `75` sin ejecutar nada.
/// Con pedido menor que completo no hace nada (ni registra): no hubo petición de suite.
#[allow(clippy::too_many_arguments)]
pub fn comprobar(proyecto: &str, huella: &str, real: Nivel, pedido: Nivel, completa: bool,
                 motivo: Option<&str>, sugerencia: &str) -> Result<(), i32> {
    if pedido < Nivel::Completo { return Ok(()); }
    let decision = decidir(real, pedido, completa, motivo);
    let resultado = match decision { Decision::Permitir => PERMITIDA, Decision::Denegar => DENEGADA };
    registrar_en(&ruta_log(), proyecto, huella, real, pedido, completa, motivo, resultado);
    match decision {
        Decision::Permitir if real == Nivel::Completo => {
            eprintln!("sentinela: suite completa justificada por el alcance real completo ({proyecto} {huella}).");
            Ok(())
        }
        Decision::Permitir => {
            eprintln!("sentinela: suite completa permitida con --completa --motivo registrado ({proyecto} {huella}, alcance real {}).", real.etiqueta());
            Ok(())
        }
        Decision::Denegar => {
            eprintln!("sentinela: BLOQUEADO(75): suite completa pedida para un cambio de alcance real {} ({proyecto} {huella}).", real.etiqueta());
            eprintln!("sentinela: recordatorio: usa `{sugerencia}`. Si de verdad hace falta la suite entera (pre-deploy), reintenta con --completa --motivo \"<motivo>\". En una sesión interactiva, pregunta a la usuaria antes de reintentar.");
            Err(75)
        }
    }
}

/// Agrega el registro desde una época dada: (proyecto, resultado) -> veces.
fn resumir(texto: &str, desde: i64) -> BTreeMap<(String, String), usize> {
    let mut conteo: BTreeMap<(String, String), usize> = BTreeMap::new();
    for linea in texto.lines() {
        let campos: Vec<&str> = linea.split('\t').collect();
        if campos.len() < 8 { continue; }
        let Ok(epoca) = campos[0].parse::<i64>() else { continue; };
        if epoca < desde { continue; }
        *conteo.entry((campos[1].to_owned(), campos[7].to_owned())).or_insert(0) += 1;
    }
    conteo
}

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

/// K2: si `cargo test -- --ignored` corre sin perfil explícito y `Cargo.toml` define
/// `[profile.release-rapido]` (`opt-level = 3`), lo inyecta automático para no ir a `opt-level=1`.
pub fn con_perfil_rapido_si_ignored(raiz: &Path, args: Vec<String>) -> Vec<String> {
    if args.first().map(String::as_str) != Some("test") { return args; }
    if !args.iter().any(|a| a == "--ignored" || a == "--include-ignored") { return args; }
    if args.iter().any(|a| a == "--profile" || a.starts_with("--profile=") || a == "--release") { return args; }
    let toml = std::fs::read_to_string(raiz.join("Cargo.toml")).unwrap_or_default();
    if !toml.contains("[profile.release-rapido]") { return args; }
    eprintln!("[sentinela -> perfil] inyectando --profile release-rapido (opt-level=3) para --ignored");
    let mut salida = Vec::with_capacity(args.len() + 2);
    salida.push(args[0].clone());
    salida.push("--profile".to_owned());
    salida.push("release-rapido".to_owned());
    salida.extend_from_slice(&args[1..]);
    salida
}

/// Ruta del registro unificado de ejecuciones por motor; `SENTINELA_MOTORES_LOG` lo redirige.
pub fn ruta_motores_log() -> PathBuf {
    if let Some(ruta) = std::env::var_os("SENTINELA_MOTORES_LOG") { return PathBuf::from(ruta); }
    let casa = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    casa.join(".local").join("share").join("sentinela").join("motores.log")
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
    let limpio: String = cmd.chars().map(|c| if matches!(c, '\t' | '\n' | '\r') { ' ' } else { c }).collect();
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
        if c[4] == "ok" { entry.ok += 1; }
        else if c[4].starts_with("error") || c[4] == "fallo" { entry.err_cmd += 1; }
        else { entry.infra += 1; }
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
    println!("{:<12} {:>4} {:>4} {:>7} {:>5} {:>7} {:>7} {:>7} {:>8}", "motor", "runs", "ok", "err_cmd", "infra", "med_s", "p95_s", "MB", "CU_est");
    for (m, mut r) in por_motor {
        r.duraciones.sort_unstable();
        let n = r.duraciones.len().max(1);
        let media = r.duraciones.iter().sum::<u64>() as f64 / n as f64;
        let p95 = r.duraciones[(n * 95 / 100).min(n - 1)];
        println!("{m:<12} {:>4} {:>4} {:>7} {:>5} {:>7.1} {:>7} {:>7.1} {:>8.3}",
            r.runs, r.ok, r.err_cmd, r.infra, media, p95, r.bytes as f64 / 1_048_576.0, r.cu);
    }
    if !top.is_empty() {
        println!("\ntop 5 comandos mas lentos:");
        for (dur, proy, m, cmd) in top {
            println!("  {dur:>4}s  {proy:<18} {m:<12} {cmd}");
        }
    }
    println!("\n{}", crate::overflow::creditos::linea_pool_desde_config());
    0
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn sin_flag_solo_pasa_si_el_alcance_real_es_completo() {
        use Nivel::*;
        assert_eq!(decidir(RustRapido, Completo, false, None), Decision::Denegar);
        assert_eq!(decidir(FrontRapido, Completo, false, Some("pre-deploy")), Decision::Denegar);
        assert_eq!(decidir(Docs, Completo, true, Some("  ")), Decision::Denegar);
        assert_eq!(decidir(RustRapido, Completo, true, Some("pre-deploy v2")), Decision::Permitir);
        assert_eq!(decidir(Completo, Completo, false, None), Decision::Permitir);
        assert_eq!(decidir(RustRapido, RustRapido, false, None), Decision::Permitir);
    }

    #[test]
    fn el_registro_se_agrega_por_proyecto_y_resultado() {
        let dir = std::env::temp_dir().join(format!("sentinela-uso-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).ok();
        let ruta = dir.join("uso.log");
        registrar_en(&ruta, "demo", "abc123", Nivel::RustRapido, Nivel::Completo, false, None, DENEGADA);
        registrar_en(&ruta, "demo", "abc123", Nivel::Completo, Nivel::Completo, false, None, PERMITIDA);
        registrar_en(&ruta, "otro", "def456", Nivel::Docs, Nivel::Completo, true, Some("motivo de prueba largo"), PERMITIDA);
        let texto = std::fs::read_to_string(&ruta).unwrap_or_default();
        let conteo = resumir(&texto, 0);
        assert_eq!(conteo.get(&("demo".to_owned(), DENEGADA.to_owned())), Some(&1));
        assert_eq!(conteo.get(&("demo".to_owned(), PERMITIDA.to_owned())), Some(&1));
        assert_eq!(conteo.get(&("otro".to_owned(), PERMITIDA.to_owned())), Some(&1));
        assert_eq!(resumir(&texto, i64::MAX).len(), 0);
        let _ = std::fs::remove_dir_all(&dir);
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
    fn inyecta_release_rapido_solo_cuando_hay_ignored_y_perfil() {
        let dir = std::env::temp_dir().join(format!("sentinela-prof-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).ok();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname=\"x\"\n[profile.release-rapido]\ninherits=\"release\"\n").ok();
        let a: Vec<String> = ["test", "rd_e3", "--", "--ignored"].iter().map(|s| (*s).to_owned()).collect();
        let res = con_perfil_rapido_si_ignored(&dir, a);
        assert_eq!(&res[..4], &["test", "--profile", "release-rapido", "rd_e3"]);
        let ya_con: Vec<String> = ["test", "--profile", "release", "rd_e3", "--", "--ignored"].iter().map(|s| (*s).to_owned()).collect();
        assert_eq!(con_perfil_rapido_si_ignored(&dir, ya_con.clone()), ya_con);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
