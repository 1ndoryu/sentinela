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

#[doc(hidden)]
pub fn ahora() -> i64 {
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
#[doc(hidden)]
pub fn resumir(texto: &str, desde: i64) -> BTreeMap<(String, String), usize> {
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

/// SG-203: ¿los args piden el perfil `release` (el que paga LTO gordo si `Cargo.toml` lo pide)?
fn pide_release(args: &[String]) -> bool {
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--release" { return true; }
        if a == "--profile" {
            if args.get(i + 1).is_some_and(|p| p == "release") { return true; }
            i += 2;
            continue;
        }
        if a.strip_prefix("--profile=").is_some_and(|p| p == "release") { return true; }
        i += 1;
    }
    false
}

/// SG-203: ¿`[profile.release]` pide LTO gordo (`lto = "fat"` o `lto = true`)?
fn release_con_lto_fat(toml: &str) -> bool {
    let mut en_release = false;
    for linea in toml.lines() {
        let limpia = linea.split('#').next().unwrap_or("").trim();
        if limpia.starts_with('[') && limpia.ends_with(']') {
            en_release = limpia.trim_matches(|c| c == '[' || c == ']').trim() == "profile.release";
            continue;
        }
        if !en_release { continue; }
        let Some((clave, valor)) = limpia.split_once('=') else { continue; };
        if clave.trim() != "lto" { continue; }
        let v = valor.trim().trim_matches('"').trim_matches('\'').to_ascii_lowercase();
        if matches!(v.as_str(), "fat" | "true") { return true; }
    }
    false
}

/// SG-203: aviso cuando `cargo … --release` va a pagar LTO gordo (~7 min en Colab) existiendo
/// `[profile.release-rapido]`; sugiere el perfil rápido para reutilizar el target de Colab.
pub fn aviso_release_lento(raiz: &Path, args: &[String]) -> Option<String> {
    if !pide_release(args) { return None; }
    let toml = std::fs::read_to_string(raiz.join("Cargo.toml")).unwrap_or_default();
    if !toml.contains("[profile.release-rapido]") { return None; }
    if !release_con_lto_fat(&toml) { return None; }
    Some("sentinela cargo: `--release` con `lto = \"fat\"` cuesta ~7 min en Colab; usa `--profile release-rapido` (ya definido en Cargo.toml)".to_owned())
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

    #[test]
    fn sg203_aviso_release_lento_con_lto_fat_y_perfil_rapido() {
        let dir = std::env::temp_dir().join(format!("sentinela-sg203-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).ok();
        let toml = "[package]\nname = \"x\"\n[profile.release]\nlto = \"fat\"\ncodegen-units = 1\n[profile.release-rapido]\ninherits = \"release\"\nlto = false\nopt-level = 3\n";
        std::fs::write(dir.join("Cargo.toml"), toml).ok();
        let v = |s: &[&str]| s.iter().map(|x| (*x).to_owned()).collect::<Vec<String>>();
        let aviso = aviso_release_lento(&dir, &v(&["build", "--release"]));
        assert!(aviso.as_deref().is_some_and(|m| m.contains("release-rapido")), "{aviso:?}");
        assert!(aviso_release_lento(&dir, &v(&["build", "--profile", "release"])).is_some());
        assert!(aviso_release_lento(&dir, &v(&["build", "--profile=release"])).is_some());
        assert!(aviso_release_lento(&dir, &v(&["build", "--profile", "release-rapido"])).is_none());
        assert!(aviso_release_lento(&dir, &v(&["build"])).is_none());
        assert!(aviso_release_lento(&dir, &v(&["test", "--release", "filtro"])).is_some());
        std::fs::write(dir.join("Cargo.toml"), "[profile.release]\nlto = true\n[profile.release-rapido]\ninherits = \"release\"\n").ok();
        assert!(aviso_release_lento(&dir, &v(&["build", "--release"])).is_some(), "lto = true también es fat");
        std::fs::write(dir.join("Cargo.toml"), "[profile.release]\nlto = \"thin\"\n[profile.release-rapido]\ninherits = \"release\"\n").ok();
        assert!(aviso_release_lento(&dir, &v(&["build", "--release"])).is_none(), "thin no es fat");
        std::fs::write(dir.join("Cargo.toml"), "[profile.release]\nlto = \"fat\"\n").ok();
        assert!(aviso_release_lento(&dir, &v(&["build", "--release"])).is_none(), "sin release-rapido no hay aviso");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
