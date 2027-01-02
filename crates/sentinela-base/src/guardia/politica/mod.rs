/*! V201: `sentinela.policy.json`, política del proyecto que solo aprieta la guardia.

[por que tighten-only] La guardia del portátil es global (`[guardia]` en config.toml); un
proyecto puede añadir denegaciones propias (comandos que en ese repo no se tocan) sin poder
relajar nada: el archivo solo admite `bloquear` (`deny_unknown_fields`: un `permitir` o un
`desactivar` es error de lectura y se avisa) y el agente no lo edita, solo lo lee. */

use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::lectura_pura::es_lectura_pura_payload;
use super::{base, Bloqueo};

/// Nombre del archivo, en la raíz del proyecto o en una carpeta padre.
pub const NOMBRE: &str = "sentinela.policy.json";

/// Una denegación del proyecto: subcadena del comando (sin distinguir mayúsculas) y su mensaje.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Regla {
    pub patron: String,
    #[serde(default)]
    pub motivo: String,
    #[serde(default)]
    pub sugerencia: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Archivo {
    #[serde(default)]
    bloquear: Vec<Regla>,
}

/// Archivo de política que aplica a `cwd`: el primero subiendo por los padres hasta la raíz
/// del repo (carpeta con `.git`, incluida) o la raíz del sistema de archivos.
pub fn archivo(cwd: &Path) -> Option<PathBuf> {
    let mut dir = Some(cwd);
    while let Some(d) = dir {
        let candidato = d.join(NOMBRE);
        if candidato.is_file() { return Some(candidato); }
        if d.join(".git").exists() { return None; }
        dir = d.parent();
    }
    None
}

/// Reglas del proyecto para `cwd`. Un archivo inválido se avisa y se ignora (no bloquea todo).
pub fn reglas(cwd: &Path) -> Vec<Regla> {
    let Some(ruta) = archivo(cwd) else { return Vec::new(); };
    let texto = match std::fs::read_to_string(&ruta) {
        Ok(t) => t,
        Err(e) => { eprintln!("guardia: no se pudo leer {}: {e}", ruta.display()); return Vec::new(); }
    };
    match serde_json::from_str::<Archivo>(&texto) {
        Ok(a) => a.bloquear.into_iter().filter(|r| !r.patron.trim().is_empty()).collect(),
        Err(e) => {
            eprintln!("guardia: {} inválido ({e}); se ignora (solo admite \"bloquear\")", ruta.display());
            Vec::new()
        }
    }
}

/// Bloqueo por la política del proyecto (`guardia-politica`) si algún patrón está en el comando.
pub fn evaluar(comando: &[String], cwd: Option<&Path>) -> Option<Bloqueo> {
    let texto = comando.join(" ").to_lowercase();
    let regla = reglas(cwd?).into_iter().find(|r| texto.contains(&r.patron.trim().to_lowercase()))?;
    let motivo = if regla.motivo.trim().is_empty() {
        format!("bloqueado por la política del proyecto (`{NOMBRE}`)")
    } else {
        format!("{} (política del proyecto, `{NOMBRE}`)", regla.motivo.trim())
    };
    let sugerencia = if regla.sugerencia.trim().is_empty() {
        "pide a la persona que lo ejecute o que cambie la política del proyecto".to_owned()
    } else {
        regla.sugerencia.trim().to_owned()
    };
    Some(Bloqueo { regla: "guardia-politica", motivo, sugerencia })
}

/// La política solo la lee el agente: cualquier otro uso de su nombre la modificaría.
pub fn protegida(comando: &[String]) -> Option<Bloqueo> {
    let texto = comando.join(" ");
    if !texto.to_lowercase().contains(NOMBRE) { return None; }
    if es_lectura_pura_payload(&texto) || lectura_de_git(comando) { return None; }
    Some(Bloqueo {
        regla: "guardia-politica-protegida",
        motivo: format!("`{NOMBRE}` solo lo edita la persona; el agente no lo modifica"),
        sugerencia: format!("lee la política con `cat {NOMBRE}` o pide a la persona que la cambie"),
    })
}

/// `git diff|log|show|status|blame|grep|ls-files` sobre la política es lectura, no edición.
fn lectura_de_git(comando: &[String]) -> bool {
    let primero = comando.first().map(|t| base(t)).unwrap_or_default();
    let segundo = comando.get(1).map(|t| t.to_lowercase()).unwrap_or_default();
    primero == "git" && matches!(segundo.as_str(), "diff" | "log" | "show" | "status" | "blame" | "grep" | "ls-files")
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn caja(nombre: &str, politica: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sentinela-v201-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir); // limpia restos de una corrida anterior
        assert!(std::fs::create_dir_all(&dir).is_ok());
        assert!(std::fs::write(dir.join(NOMBRE), politica).is_ok());
        dir
    }

    fn tokens(v: &[&str]) -> Vec<String> { v.iter().map(|s| (*s).to_owned()).collect() }

    #[test]
    fn v201_la_politica_bloquea_por_patron_y_respeta_el_motivo() {
        let dir = caja("bloquea", r#"{"bloquear": [{"patron": "Docker RM", "motivo": "no borrar contenedores del host", "sugerencia": "coolify-manager deploy-service"}]}"#);
        let b = evaluar(&tokens(&["docker", "rm", "-f", "api"]), Some(&dir));
        assert!(b.is_some(), "el patrón debe bloquear");
        let b = b.unwrap_or(Bloqueo { regla: "", motivo: String::new(), sugerencia: String::new() });
        assert_eq!(b.regla, "guardia-politica");
        assert!(b.motivo.contains("no borrar contenedores del host") && b.motivo.contains(NOMBRE), "{}", b.motivo);
        assert_eq!(b.sugerencia, "coolify-manager deploy-service");
        assert!(evaluar(&tokens(&["git", "status"]), Some(&dir)).is_none(), "lo que no casa pasa");
        let _ = std::fs::remove_dir_all(&dir); // limpia la caja temporal de la prueba
    }

    #[test]
    fn v201_la_politica_solo_aprieta_y_un_permitir_es_error() {
        let dir = caja("aprieta", r#"{"permitir": ["git status"]}"#);
        assert!(reglas(&dir).is_empty(), "un `permitir` no se acepta");
        let floja = caja("aprieta2", r#"{"bloquear": [{"patron": "git status"}]}"#);
        let b = evaluar(&tokens(&["git", "status"]), Some(&floja));
        assert!(b.is_some(), "un comando permitido por la guardia se bloquea si el proyecto lo pide");
        assert_eq!(b.map(|x| x.regla), Some("guardia-politica"));
        let _ = std::fs::remove_dir_all(&dir); // limpia la caja temporal de la prueba
        let _ = std::fs::remove_dir_all(&floja); // limpia la caja temporal de la prueba
    }

    #[test]
    fn v201_la_politica_se_lee_pero_no_se_edita() {
        assert!(protegida(&tokens(&["rm", "sentinela.policy.json"])).is_some(), "borrarla se bloquea");
        assert!(protegida(&tokens(&["echo", "{}", ">", "sentinela.policy.json"])).is_some(), "escribirla se bloquea");
        assert!(protegida(&tokens(&["sed", "-i", "s/x/y/", "sentinela.policy.json"])).is_some(), "sed -i se bloquea");
        assert!(protegida(&tokens(&["cat", "sentinela.policy.json"])).is_none(), "leerla con cat pasa");
        assert!(protegida(&tokens(&["git", "diff", "sentinela.policy.json"])).is_none(), "git diff pasa");
        assert!(protegida(&tokens(&["git", "status"])).is_none(), "otro comando pasa");
    }
}
