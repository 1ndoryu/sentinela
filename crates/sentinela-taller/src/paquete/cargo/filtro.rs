/*! Avisos del filtro de `sentinela cargo test` (SG-202 P4).

[por que existe] `cargo test <filtro>` en un workspace con paquete raíz prueba solo ese paquete:
el filtro no llega a los tests de librería de los miembros (`plugin`, `wasm`…) y el comando sale
con 0 tests y código 0, que parece verde. Aquí se avisa antes (workspace con miembros) y después
(0 tests ejecutados con el filtro), sin cambiar lo que corre cargo. */

use std::path::Path;

use crate::cita::cita;
use crate::contexto::Contexto;

/// Flags que eligen objetivo: con ellos el filtro ya no es «solo el paquete raíz».
const OBJETIVO: &[&str] = &[
    "-p", "--package", "--workspace", "--all", "--exclude", "--lib", "--bin", "--bins", "--test",
    "--tests", "--bench", "--benches", "--example", "--examples", "--all-targets", "--doc",
];

/// Flags que consumen el argumento siguiente (para no confundir su valor con el filtro).
const CON_VALOR: &[&str] = &[
    "-p", "--package", "--features", "--target", "--manifest-path", "--test", "--bench", "--example",
    "--bin", "-j", "--jobs", "--profile", "--crate-type", "--exclude", "--message-format",
    "--target-dir", "-Z",
];

/// Primer argumento posicional de `cargo test` (el filtro), si lo hay.
pub fn filtro_posicional(args: &[String]) -> Option<&str> {
    if args.first().map(String::as_str) != Some("test") { return None; }
    let mut i = 1;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "--" { return args.get(i + 1).map(String::as_str); }
        if a.starts_with('-') {
            i += if CON_VALOR.contains(&a) { 2 } else { 1 };
            continue;
        }
        return Some(a);
    }
    None
}

/// ¿Los args eligen objetivo (`-p`, `--workspace`, `--lib`, `--test`…)?
fn elige_objetivo(args: &[String]) -> bool {
    args.iter().skip(1).take_while(|a| a.as_str() != "--").any(|a| {
        let s = a.as_str();
        OBJETIVO.contains(&s) || s.starts_with("--package=") || s.starts_with("--exclude=")
    })
}

/// `(paquete raíz, miembros distintos de ".")` si el `Cargo.toml` es un workspace con paquete
/// raíz cuyos miembros por defecto no incluyen a otros (si los incluyen, el filtro ya los toca).
pub fn workspace_con_raiz(raiz: &Path) -> Option<(String, Vec<String>)> {
    let texto = std::fs::read_to_string(raiz.join("Cargo.toml")).ok()?;
    let mut seccion = String::new();
    let mut nombre: Option<String> = None;
    let mut miembros: Vec<String> = Vec::new();
    let mut por_defecto: Option<Vec<String>> = None;
    for linea in texto.lines() {
        let l = linea.trim();
        if l.starts_with('[') {
            seccion = l.trim_matches(|c| c == '[' || c == ']').trim().to_owned();
            continue;
        }
        if seccion == "package" {
            if let Some(v) = valor_cadena(l, "name") { nombre = Some(v); }
        } else if seccion == "workspace" {
            if let Some(v) = valor_lista(l, "members") { miembros = v; }
            if let Some(v) = valor_lista(l, "default-members") { por_defecto = Some(v); }
        }
    }
    let nombre = nombre?;
    let otros: Vec<String> = miembros.into_iter().filter(|m| m != ".").collect();
    if otros.is_empty() { return None; }
    if por_defecto.is_some_and(|d| d.iter().any(|m| m != ".")) { return None; }
    Some((nombre, otros))
}

fn valor_cadena(linea: &str, clave: &str) -> Option<String> {
    let resto = linea.strip_prefix(clave)?.trim_start().strip_prefix('=')?.trim();
    let v = resto.trim_matches('"').trim_matches('\'');
    (!v.is_empty()).then(|| v.to_owned())
}

fn valor_lista(linea: &str, clave: &str) -> Option<Vec<String>> {
    let resto = linea.strip_prefix(clave)?.trim_start().strip_prefix('=')?.trim();
    let dentro = resto.strip_prefix('[')?.split(']').next()?;
    Some(dentro.split(',').map(|s| s.trim().trim_matches('"').trim_matches('\'').to_owned())
        .filter(|s| !s.is_empty()).collect())
}

/// Aviso previo: el filtro solo aplica al paquete raíz y el workspace tiene miembros.
pub fn aviso_workspace(raiz: &Path, args: &[String]) -> Option<String> {
    let filtro = filtro_posicional(args)?;
    if elige_objetivo(args) { return None; }
    let (nombre, miembros) = workspace_con_raiz(raiz)?;
    Some(format!(
        "sentinela cargo test: el filtro `{filtro}` solo aplica al paquete raíz `{nombre}`; el workspace tiene miembros ({}): usa `-p <crate>` o `--workspace`",
        miembros.join(", ")
    ))
}

/// Ruta del log remoto donde el tee deja la salida de un `cargo test` con filtro.
///
/// [por que lleva pid y nanosegundos] Dos `sentinela cargo test` del mismo proyecto pueden
/// coincidir (sonda de la 66 y pool a la vez): un nombre fijo haría que una invocación leyera el
/// log de la otra.
pub fn log_remoto(id: &str, args: &[String]) -> Option<String> {
    filtro_posicional(args)?;
    let seguro: String = id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    Some(format!("/tmp/sentinela-test-{seguro}-{}-{nanos}.log", std::process::id()))
}

/// Envuelve la orden remota para dejar la salida en `log` sin quitarla de la terminal.
///
/// [por que `bash -lc` alrededor] `PIPESTATUS` es de bash: el shell de login del taller podría no
/// serlo, y la orden ya viaja citada para `bash -lc` (la misma forma que usa `orden_remota`).
pub fn con_tee(orden: &str, log: Option<&str>) -> String {
    let Some(log) = log else { return orden.to_owned(); };
    let l = cita(log);
    let interno = format!("rm -f {l}; {{ {orden}; }} 2>&1 | tee {l}; exit ${{PIPESTATUS[0]}}");
    format!("bash -lc {}", cita(&interno))
}

/// Aviso posterior: todas las líneas `test result:` con 0 ejecutados y algo filtrado.
pub fn aviso_cero_tests(salida: &str, filtro: &str) -> Option<String> {
    let mut resultados = 0usize;
    let mut ejecutados = 0usize;
    let mut filtrados = 0usize;
    for linea in salida.lines() {
        let Some(resto) = linea.trim().strip_prefix("test result:") else { continue };
        resultados += 1;
        for parte in resto.split(';') {
            if let Some(n) = numero_antes(parte.trim(), "passed") { ejecutados += n; }
            if let Some(n) = numero_antes(parte.trim(), "filtered out") { filtrados += n; }
        }
    }
    if resultados == 0 || ejecutados > 0 || filtrados == 0 { return None; }
    Some(format!(
        "sentinela cargo test: 0 tests ejecutados con el filtro `{filtro}` ({filtrados} filtrados); revisa el filtro o el paquete (`-p <crate>`, `--workspace`, `--lib`)"
    ))
}

fn numero_antes(parte: &str, sufijo: &str) -> Option<usize> {
    let resto = parte.strip_suffix(sufijo)?.trim();
    resto.split_whitespace().last()?.parse().ok()
}

/// Lee el log remoto (si lo hay) y avisa si el filtro no ejecutó ningún test.
pub fn avisar_cero_tests(ctx: &Contexto, log: Option<&str>, args: &[String]) {
    let (Some(log), Some(filtro)) = (log, filtro_posicional(args)) else { return; };
    let orden = format!("cat {}", cita(log));
    let Ok(salida) = crate::transporte::correr(&ctx.ajustes.host, &orden, &[], &ctx.ajustes) else { return; };
    if let Some(aviso) = aviso_cero_tests(&salida.stdout, filtro) { eprintln!("{aviso}"); }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> { v.iter().map(|s| (*s).to_owned()).collect() }

    #[test]
    fn sg202_filtro_posicional_salta_flags_con_valor() {
        assert_eq!(filtro_posicional(&args(&["test", "pruebas::algo"])), Some("pruebas::algo"));
        assert_eq!(filtro_posicional(&args(&["test", "-p", "x", "recorte"])), Some("recorte"));
        assert_eq!(filtro_posicional(&args(&["test", "--", "recorte"])), Some("recorte"));
        assert_eq!(filtro_posicional(&args(&["test", "--lib"])), None);
        assert_eq!(filtro_posicional(&args(&["build", "recorte"])), None);
    }

    #[test]
    fn sg202_workspace_con_raiz_lee_miembros_y_respeta_default_members() {
        let dir = std::env::temp_dir().join(format!("sentinela-filtro-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).ok();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"motor\"\n\n[workspace]\nmembers = [\".\", \"plugin\", \"wasm\"]\n").ok();
        assert_eq!(workspace_con_raiz(&dir), Some(("motor".to_owned(), vec!["plugin".to_owned(), "wasm".to_owned()])));
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"motor\"\n\n[workspace]\nmembers = [\".\", \"plugin\"]\ndefault-members = [\".\", \"plugin\"]\n").ok();
        assert_eq!(workspace_con_raiz(&dir), None);
        std::fs::write(dir.join("Cargo.toml"), "[workspace]\nmembers = [\"plugin\"]\n").ok();
        assert_eq!(workspace_con_raiz(&dir), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sg202_aviso_workspace_solo_sin_objetivo() {
        let dir = std::env::temp_dir().join(format!("sentinela-filtro-aviso-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).ok();
        std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"motor\"\n\n[workspace]\nmembers = [\".\", \"plugin\"]\n").ok();
        let aviso = aviso_workspace(&dir, &args(&["test", "pruebas::algo"])).unwrap_or_default();
        assert!(aviso.contains("paquete raíz `motor`"), "{aviso}");
        assert!(aviso.contains("plugin"), "{aviso}");
        assert!(aviso_workspace(&dir, &args(&["test", "-p", "plugin", "pruebas::algo"])).is_none());
        assert!(aviso_workspace(&dir, &args(&["test", "--workspace", "pruebas::algo"])).is_none());
        assert!(aviso_workspace(&dir, &args(&["test", "--lib", "pruebas::algo"])).is_none());
        assert!(aviso_workspace(&dir, &args(&["test"])).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sg202_aviso_cero_tests_solo_si_todo_es_cero() {
        let cero = "running 0 tests\n\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 104 filtered out; finished in 0.00s\n";
        let aviso = aviso_cero_tests(cero, "recorte").unwrap_or_default();
        assert!(aviso.contains("0 tests ejecutados con el filtro `recorte`"), "{aviso}");
        assert!(aviso.contains("104 filtrados"), "{aviso}");
        let verde = "test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 0.01s\n";
        assert!(aviso_cero_tests(verde, "recorte").is_none());
        assert!(aviso_cero_tests("error: no such command", "recorte").is_none());
    }

    #[test]
    fn sg202_con_tee_y_log_remoto() {
        assert_eq!(con_tee("bash -lc 'x'", None), "bash -lc 'x'");
        let con = con_tee("bash -lc 'x'", Some("/tmp/sentinela-test-app.log"));
        assert!(con.starts_with("bash -lc 'rm -f "), "{con}");
        assert!(con.contains("tee "), "{con}");
        assert!(con.ends_with("exit ${PIPESTATUS[0]}'"), "{con}");
        let log = log_remoto("app", &args(&["test", "recorte"])).unwrap_or_default();
        assert!(log.starts_with("/tmp/sentinela-test-app-"), "{log}");
        assert!(log.ends_with(".log"), "{log}");
        assert_eq!(log_remoto("app", &args(&["build"])), None);
    }
}
