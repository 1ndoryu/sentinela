/*! Rutas remotas de un proyecto: réplica, logs y target.

[por que los logs viven fuera de la réplica] Mutagen es `one-way-replica`: borra en la VPS principal todo lo
que no exista en el portátil. Un log escrito allí desaparece en la siguiente sincronización, y con
él la única prueba de por qué falló un arranque. `~/taller/_logs/<id>` está fuera y no viaja.

[por que el target lleva la rama] Dos ramas del mismo proyecto compilan contra el mismo directorio
y se pisarían los artefactos; además `cm-sweep` poda por proyecto y rama. */

use crate::config::Ajustes;

/// Las tres rutas que usa un arranque.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rutas {
    pub dir_remoto: String,
    pub dir_logs: String,
    pub target: String,
}

/// Slug de rama para el target: minúsculas, `[a-z0-9-]`, nunca vacío.
pub fn slug_rama(rama: &str) -> String {
    let mut salida = String::with_capacity(rama.len());
    let mut guion = false;
    for c in rama.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() { salida.push(c); guion = false; }
        else if !guion && !salida.is_empty() { salida.push('-'); guion = true; }
    }
    let limpio = salida.trim_end_matches('-');
    if limpio.is_empty() { "main".to_owned() } else { limpio.to_owned() }
}

/// Rutas de un proyecto en una rama.
pub fn de(ajustes: &Ajustes, proyecto: &str, rama: &str) -> Rutas {
    let base = ajustes.dir_remoto.trim_end_matches('/');
    Rutas {
        dir_remoto: format!("{base}/{proyecto}"),
        dir_logs: format!("{base}/_logs/{proyecto}"),
        target: format!("{}/{proyecto}_{}", ajustes.target_base.trim_end_matches('/'), slug_rama(rama)),
    }
}

/// Log local del túnel: en `.local/share`, fuera de `cm-sweep` y de la réplica.
pub fn log_local(proyecto: &str, etiqueta: &str) -> std::path::PathBuf {
    crate::ruta::dentro(&crate::estado::dir_estado(), format!("{}-{etiqueta}.log", crate::mutagen::slug(proyecto)))
}

/// Rama actual del proyecto local, si hay repositorio. Sin git (o sin rama) se usa `main`.
///
/// [por que no se pregunta al taller] La réplica no lleva `.git` (§3.1): allí no hay rama que leer.
pub fn rama_local(raiz: &std::path::Path) -> String {
    let salida = std::process::Command::new("git")
        .args(["-C", &raiz.display().to_string(), "rev-parse", "--abbrev-ref", "HEAD"])
        .output();
    salida.ok()
        .filter(|s| s.status.success())
        .map(|s| String::from_utf8_lossy(&s.stdout).trim().to_owned())
        .filter(|r| !r.is_empty() && r != "HEAD")
        .unwrap_or_else(|| "main".to_owned())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn ajustes() -> Ajustes {
        Ajustes {
            lugar: "taller".into(), host: "dev66".into(), modo: "cohospedado".into(), dir_remoto: "/home/dev/taller/".into(),
            target_base: "/var/tmp/glory-target/".into(), lock: "cm-heavy".into(),
        }
    }

    #[test]
    fn el_target_lleva_proyecto_y_rama() {
        let r = de(&ajustes(), "MN-Inmobiliaria", "feat/Tarifas 2");
        assert_eq!(r.dir_remoto, "/home/dev/taller/MN-Inmobiliaria");
        assert_eq!(r.dir_logs, "/home/dev/taller/_logs/MN-Inmobiliaria");
        assert_eq!(r.target, "/var/tmp/glory-target/MN-Inmobiliaria_feat-tarifas-2");
    }

    #[test]
    fn una_rama_rara_no_deja_el_target_vacio() {
        assert_eq!(slug_rama(""), "main");
        assert_eq!(slug_rama("///"), "main");
        assert_eq!(slug_rama("-x-"), "x");
    }
}
