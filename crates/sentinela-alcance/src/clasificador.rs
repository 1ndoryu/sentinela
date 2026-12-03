/*! Qué nivel de verificación merece un cambio, mirando solo sus rutas.

[por que el clasificador es puro] Recibe rutas y no toca el disco ni git: así se prueba con listas
fijas y la misma entrada da siempre la misma salida, en el portátil y en la 89.

[por que el default es `completo`] Un clasificador que se equivoca por abajo deja pasar un fallo;
uno que se equivoca por arriba cuesta minutos. Cualquier ruta que no se reconozca cae en `completo`.

[por que > 8 archivos ya es completo] Ocho cambios a la vez no son un arreglo puntual: es un bloque,
y en un bloque el ahorro de no compilar el resto no compensa el riesgo de no ver el todo. */

use crate::nivel::Nivel;
use crate::stack::Stack;

/// Tope de archivos de un cambio "rápido".
pub const TOPE_RAPIDO: usize = 8;

pub fn clasificar(rutas: &[String], stack: &Stack, forzar_completo: bool) -> Nivel {
    if forzar_completo || rutas.len() > TOPE_RAPIDO { return Nivel::Completo; }
    if rutas.is_empty() { return Nivel::Docs; }
    if rutas.iter().any(|r| es_pesado(r)) { return Nivel::Completo; }
    if rutas.iter().all(|r| es_documento(r)) { return Nivel::Docs; }
    if stack.front && rutas.iter().all(|r| es_front_local(r)) { return Nivel::FrontRapido; }
    if stack.rust && rutas.iter().all(|r| es_rust_local(r)) { return Nivel::RustRapido; }
    Nivel::Completo
}

/// Un archivo que puede cambiar el resultado de todo el proyecto.
///
/// Manifest y lockfiles cambian el grafo de dependencias; `build.rs` y `migrations/` cambian lo
/// que se genera; `tsconfig.json` cambia cómo se resuelven todos los tipos del front.
pub fn es_pesado(ruta: &str) -> bool {
    let nombre = ruta.rsplit('/').next().unwrap_or(ruta);
    const PESADOS: &[&str] = &[
        "Cargo.toml", "Cargo.lock", "build.rs", "package.json", "package-lock.json",
        "pnpm-lock.yaml", "yarn.lock", "tsconfig.json", "tauri.conf.json", "openapi.json",
    ];
    PESADOS.contains(&nombre) || ruta.starts_with("migrations/") || ruta.contains("/migrations/")
}

pub fn es_documento(ruta: &str) -> bool {
    let bajo_agente = ruta.split('/').any(|p| p == "Agente");
    let extension = ruta.rsplit('.').next().unwrap_or("");
    bajo_agente || matches!(extension, "md" | "txt" | "rst" | "adoc")
}

/// Cambio de front que no toca la configuración ni los tipos que comparte con el resto.
pub fn es_front_local(ruta: &str) -> bool {
    let extension = ruta.rsplit('.').next().unwrap_or("");
    let es_web = matches!(extension, "css" | "ts" | "tsx" | "js" | "jsx" | "mjs" | "cjs");
    let compartido = ruta.split('/').any(|p| matches!(p, "shared" | "compartido" | "types" | "tipos"));
    es_web && !compartido
}

/// `.rs` dentro de un crate, sin tocar los módulos que otros crates consumen.
pub fn es_rust_local(ruta: &str) -> bool {
    if !ruta.ends_with(".rs") { return false; }
    // Un `.rs` en la raíz del proyecto no es de ningún crate: afecta a todo.
    if !ruta.contains('/') { return false; }
    !crate_compartido(ruta)
}

/// ¿El crate que contiene la ruta lo consumen otros? Su cambio recompila y retestea a los demás.
fn crate_compartido(ruta: &str) -> bool {
    let partes: Vec<&str> = ruta.split('/').collect();
    let crate_dir = match partes.first() {
        Some(&"crates") => partes.get(1).copied().unwrap_or(""),
        Some(&"src") => "",
        _ => partes.first().copied().unwrap_or(""),
    };
    const COMPARTIDOS: &[&str] = &["core", "shared", "comun", "común", "common", "tipos", "types"];
    COMPARTIDOS.iter().any(|c| crate_dir.contains(c))
}

/// Crates tocados por las rutas: `crates/<nombre>/…` o `src/` del paquete raíz.
///
/// [por que se deduce de las rutas] Es lo único que la 89 tiene: la réplica no incluye `.git`, así que
/// no hay forma de preguntar por el diff. Y solo se prueban los crates que el cambio toca.
pub fn crates_tocados(rutas: &[String]) -> Vec<String> {
    let mut salida: Vec<String> = rutas.iter().filter_map(|r| match r.split('/').collect::<Vec<_>>().as_slice() {
        ["crates", nombre, ..] if !crate_compartido(r) => Some((*nombre).to_owned()),
        _ => None,
    }).collect();
    salida.sort();
    salida.dedup();
    salida
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn rutas(lista: &[&str]) -> Vec<String> { lista.iter().map(|s| (*s).to_owned()).collect() }
    fn stack(rust: bool, front: bool) -> Stack {
        Stack { rust, front, ..Stack::default() }
    }

    #[test]
    fn solo_documentacion_no_compila_nada() {
        let r = rutas(&["README.md", "Agente/completados/tareas-2026-12-02.md", "docs/plan.md"]);
        assert_eq!(clasificar(&r, &stack(true, true), false), Nivel::Docs);
    }

    #[test]
    fn un_manifest_es_siempre_completo() {
        assert_eq!(clasificar(&rutas(&["Cargo.lock"]), &stack(true, true), false), Nivel::Completo);
        assert_eq!(clasificar(&rutas(&["frontend/package.json"]), &stack(true, true), false), Nivel::Completo);
        assert_eq!(clasificar(&rutas(&["migrations/003.sql"]), &stack(true, true), false), Nivel::Completo);
    }

    #[test]
    fn un_rs_local_es_rust_rapido() {
        let r = rutas(&["crates/sentinela-cli/src/check.rs"]);
        assert_eq!(clasificar(&r, &stack(true, false), false), Nivel::RustRapido);
    }

    #[test]
    fn el_core_compartido_no_es_local() {
        // Todo crate depende de `sentinela-core`: un cambio ahí se prueba entero.
        let r = rutas(&["crates/sentinela-core/src/vista.rs"]);
        assert_eq!(clasificar(&r, &stack(true, false), false), Nivel::Completo);
    }

    #[test]
    fn css_suelto_es_front_rapido() {
        let r = rutas(&["frontend/src/estilos/boton.css"]);
        assert_eq!(clasificar(&r, &stack(false, true), false), Nivel::FrontRapido);
        // El mismo CSS sin front en el proyecto no tiene `tsc` que correr.
        assert_eq!(clasificar(&r, &stack(true, false), false), Nivel::Completo);
    }

    #[test]
    fn los_tipos_compartidos_del_front_no_son_locales() {
        let r = rutas(&["frontend/src/types/api.ts"]);
        assert_eq!(clasificar(&r, &stack(false, true), false), Nivel::Completo);
    }

    #[test]
    fn muchos_archivos_o_la_bandera_fuerzan_completo() {
        let muchos: Vec<String> = (0..9).map(|i| format!("crates/sentinela-cli/src/x{i}.rs")).collect();
        assert_eq!(clasificar(&muchos, &stack(true, false), false), Nivel::Completo);
        assert_eq!(clasificar(&rutas(&["crates/sentinela-cli/src/x.rs"]), &stack(true, false), true), Nivel::Completo);
    }

    #[test]
    fn los_crates_tocados_salen_de_las_rutas_y_sin_el_compartido() {
        // El core lo usan todos: su cambio ya obliga a la suite completa, no a un `-p`.
        let r = rutas(&["crates/sentinela-cli/src/a.rs", "crates/sentinela-cli/src/b.rs", "crates/sentinela-core/src/c.rs"]);
        assert_eq!(crates_tocados(&r), vec!["sentinela-cli".to_owned()]);
        assert!(crates_tocados(&rutas(&["README.md"])).is_empty());
    }

    #[test]
    fn una_ruta_desconocida_cae_en_completo() {
        assert_eq!(clasificar(&rutas(&["scripts/deploy.sh"]), &stack(true, true), false), Nivel::Completo);
    }
}
