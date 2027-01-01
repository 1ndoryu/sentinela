/*! Qué nivel de verificación merece un cambio, mirando solo sus rutas.

[por que el clasificador es puro] Recibe rutas y no toca el disco ni git: así se prueba con listas
fijas y la misma entrada da siempre la misma salida, en el portátil y en el taller.

[por que el default es `completo`] Un clasificador que se equivoca por abajo deja pasar un fallo;
uno que se equivoca por arriba cuesta minutos. Cualquier ruta que no se reconozca cae en `completo`.

[por que > 8 archivos ya es completo] Ocho cambios a la vez no son un arreglo puntual: es un bloque,
y en un bloque el ahorro de no compilar el resto no compensa el riesgo de no ver el todo. */

use std::collections::BTreeSet;

use crate::nivel::Nivel;
use crate::stack::Stack;

/// Tope de archivos de un cambio «rápido» en el front.
pub const TOPE_RAPIDO: usize = 8;

pub fn clasificar(rutas: &[String], stack: &Stack, forzar_completo: bool) -> Nivel {
    if forzar_completo { return Nivel::Completo; }
    if rutas.is_empty() { return Nivel::Docs; }
    // Los documentos y la configuración no cuentan: ni cambian el resultado ni disparan el tope
    // de archivos. Sin esto, tocar un `.rs` y su `roadmap.md` escalaba siempre a `completo`, y un
    // `sentinela.toml` sin fuentes dejaba un nivel `completo` que `check` no podía firmar (V140).
    let codigo: Vec<&String> = rutas.iter().filter(|r| !es_documento(r) && !es_config(r)).collect();
    if codigo.is_empty() { return Nivel::Docs; }
    if codigo.iter().any(|r| es_pesado(r)) { return Nivel::Completo; }
    // SG-185: un `.py` de herramientas no es código de producto: no lo compila Rust ni lo tipa
    // `tsc`, así que no debe arrastrar `clippy + suite-completa + tsc` al cerrar.
    if codigo.iter().all(|r| es_script_herramienta(r)) { return Nivel::Scripts; }
    if stack.front && codigo.iter().all(|r| es_front_local(r)) && codigo.len() <= TOPE_RAPIDO {
        return Nivel::FrontRapido;
    }
    // Un solo crate o capa, sin manifiestos: el cambio no recompila al resto del workspace, así que
    // el número de archivos deja de importar.
    if stack.rust && codigo.iter().all(|r| es_rust_local(r)) && capas(&codigo).len() <= 1 {
        return Nivel::RustRapido;
    }
    Nivel::Completo
}

/// Capas que toca el cambio: `crates/<nombre>` o la primera carpeta (`src`, `frontend`…).
pub fn capas(rutas: &[&String]) -> BTreeSet<String> {
    rutas.iter().map(|r| {
        let partes: Vec<&str> = r.split('/').collect();
        match partes.as_slice() {
            ["crates", nombre, ..] => format!("crates/{nombre}"),
            [primera, ..] => (*primera).to_owned(),
            [] => String::new(),
        }
    }).collect()
}

/// Módulo tocado, para filtrar `cargo test`: `src/cli/check.rs` → `cli`.
///
/// Solo se devuelve cuando **todas** las rutas `.rs` caen en el mismo módulo de segundo nivel; en
/// la raíz del crate (`src/main.rs`) no hay módulo que filtrar y se prueba el paquete entero.
pub fn filtro_de_modulo(rutas: &[String]) -> Option<String> {
    let mut modulos: Vec<String> = Vec::new();
    for ruta in rutas.iter().filter(|r| r.ends_with(".rs")) {
        modulos.push(modulo_de(ruta)?);
    }
    modulos.sort();
    modulos.dedup();
    (modulos.len() == 1).then(|| modulos.remove(0))
}

/// Módulo de segundo nivel de una ruta `.rs`, si lo tiene.
fn modulo_de(ruta: &str) -> Option<String> {
    let partes: Vec<&str> = ruta.strip_suffix(".rs")?.split('/').collect();
    match partes.as_slice() {
        ["crates", _, "src", resto @ ..] | ["src", resto @ ..] if resto.len() > 1 => {
            Some(resto.first().copied().unwrap_or_default().to_owned())
        }
        _ => None,
    }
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

/// Configuración que ningún motor analiza y que no es un manifiesto pesado.
///
/// [por que no va dentro de `es_documento`] La huella debe seguir incluyéndola: editar
/// `sentinela.toml` o `.sentinelaignore` cambia el análisis y tiene que invalidar el sello.
/// Para el clasificador sí es como un documento: un cambio que solo la toca no tiene fuentes que
/// analizar y `check` no puede firmar `analisis` (V140); pedirle un sello era un falso bloqueo.
pub fn es_config(ruta: &str) -> bool {
    if es_pesado(ruta) { return false; }
    let nombre = ruta.rsplit('/').next().unwrap_or(ruta);
    const NOMBRES: &[&str] = &[
        ".sentinelaignore", ".gitignore", ".gitattributes", ".editorconfig", ".dockerignore",
        ".npmrc", ".nvmrc", ".python-version", "Dockerfile", "Makefile", "justfile",
    ];
    if NOMBRES.contains(&nombre) || nombre == ".env" || nombre.starts_with(".env.") { return true; }
    let extension = ruta.rsplit('.').next().unwrap_or("");
    matches!(extension, "toml" | "json" | "jsonl" | "yaml" | "yml" | "ini" | "cfg" | "conf" | "properties" | "env" | "lock" | "lockb")
}

/// Script de herramientas (`.py` bajo `scripts/`, `herramientas/` o `tools/`): no es código de
/// producto y no debe exigir la suite completa del proyecto (SG-185).
pub fn es_script_herramienta(ruta: &str) -> bool {
    let extension = ruta.rsplit('.').next().unwrap_or("");
    if extension != "py" { return false; }
    let primera = ruta.split('/').next().unwrap_or("");
    matches!(primera, "scripts" | "herramientas" | "tools")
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
/// [por que se deduce de las rutas] Es lo único que el taller tiene: la réplica no incluye `.git`, así que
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
    fn config_sin_fuentes_no_pide_sello() {
        // `sentinela.toml` y los ignores no son fuentes: un commit que solo los toca es docs.
        let r = rutas(&["sentinela.toml", ".sentinelaignore", "roadmap.md", "Agente/completados/tareas-2027-01-01.md"]);
        assert_eq!(clasificar(&r, &stack(true, true), false), Nivel::Docs);
        // Mezclada con código real, la config no lo vuelve más pesado ni lo saca de su nivel.
        let r = rutas(&["sentinela.toml", "crates/sentinela-cli/src/check.rs"]);
        assert_eq!(clasificar(&r, &stack(true, false), false), Nivel::RustRapido);
        // Los manifiestos y lockfiles siguen siendo pesados.
        assert_eq!(clasificar(&rutas(&["Cargo.toml", "sentinela.toml"]), &stack(true, true), false), Nivel::Completo);
        assert_eq!(clasificar(&rutas(&["Cargo.lock"]), &stack(true, true), false), Nivel::Completo);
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
    fn muchos_archivos_de_un_crate_siguen_siendo_rapidos() {
        // Un bloque local no recompila al resto: contar archivos no lo vuelve transversal.
        let muchos: Vec<String> = (0..9).map(|i| format!("crates/sentinela-cli/src/x{i}.rs")).collect();
        assert_eq!(clasificar(&muchos, &stack(true, false), false), Nivel::RustRapido);
        assert_eq!(clasificar(&rutas(&["crates/sentinela-cli/src/x.rs"]), &stack(true, false), true), Nivel::Completo);
    }

    #[test]
    fn dos_crates_sin_manifiesto_ya_son_completos() {
        let r = rutas(&["crates/sentinela-cli/src/x.rs", "crates/sentinela-infra/src/y.rs"]);
        assert_eq!(clasificar(&r, &stack(true, false), false), Nivel::Completo);
    }

    #[test]
    fn un_rs_con_su_roadmap_sigue_siendo_rust_rapido() {
        // El caso real de cerrar: código + documentación en el mismo cambio.
        let r = rutas(&["crates/sentinela-cli/src/check.rs", "roadmap.md", "Agente/completados/tareas-2026-12-13.md"]);
        assert_eq!(clasificar(&r, &stack(true, false), false), Nivel::RustRapido);
    }

    #[test]
    fn el_modulo_solo_sale_cuando_es_unico() {
        let uno = rutas(&["crates/sentinela-cli/src/cli/check.rs"]);
        assert_eq!(filtro_de_modulo(&uno), Some("cli".to_owned()));
        let dos = rutas(&["crates/sentinela-cli/src/cli/check.rs", "crates/sentinela-cli/src/mando/up.rs"]);
        assert_eq!(filtro_de_modulo(&dos), None);
        // En la raíz del crate no hay módulo: se prueba el paquete entero.
        assert_eq!(filtro_de_modulo(&rutas(&["src/main.rs"])), None);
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

    #[test]
    fn sg185_scripts_de_herramientas_no_piden_suite_completa() {
        let pila = stack(true, true);
        assert_eq!(clasificar(&rutas(&["scripts/ml/correr_bench.py"]), &pila, false), Nivel::Scripts);
        assert_eq!(clasificar(&rutas(&["herramientas/ataque.py", "scripts/89/ancla.py"]), &pila, false), Nivel::Scripts);
        assert_eq!(clasificar(&rutas(&["scripts/ml/correr_bench.py", "roadmap.md"]), &pila, false), Nivel::Scripts);
        // Un script mezclado con código de producto sí exige el nivel completo.
        assert_eq!(clasificar(&rutas(&["scripts/ml/correr_bench.py", "src/lib.rs"]), &pila, false), Nivel::Completo);
        // Un shell de transporte no se trata como script de herramientas.
        assert_eq!(clasificar(&rutas(&["scripts/colab.sh"]), &pila, false), Nivel::Completo);
    }
}
