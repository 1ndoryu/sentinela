//! Cada regla se prueba contra sus testigos: `tests/fixtures/<regla>/malo.*` debe dispararla y
//! `bueno.*` no.
//!
//! [por que por archivo y no un árbol entero] Una regla que solo funciona en el árbol completo
//! esconde la que no funciona sola. El motor analiza un archivo igual que en una pasada real
//! (`Vista` + reglas), así que el testigo mide el mismo camino que producción.
//!
//! [por que los fixtures no se autovigilan] `descubrir::es_tecnico` salta `tests/fixtures`: el
//! código malo de los testigos es intencionado y no debe contar como deuda del repo.

use std::error::Error;
use std::path::{Path, PathBuf};

use sentinela_core::descubrir::Descubierto;
use sentinela_core::lenguaje::Lenguaje;
use sentinela_core::motor;
use sentinela_core::reglas::TODAS;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join("fixtures")
}

/// Testigos de una regla que estén en disco, en orden estable.
///
/// [por que recursivo] Una regla que depende de la ruta (`handler-accede-bd-rs` mira `/handlers/`)
/// necesita colocar el testigo dentro de la carpeta que la dispara.
fn testigos(regla: &str) -> Vec<PathBuf> {
    let mut rutas = Vec::new();
    let mut pendientes = vec![fixtures().join(regla)];
    while let Some(dir) = pendientes.pop() {
        let Ok(entradas) = std::fs::read_dir(&dir) else { continue };
        for e in entradas.flatten() {
            let p = e.path();
            if p.is_dir() { pendientes.push(p); } else { rutas.push(p); }
        }
    }
    rutas.sort();
    rutas
}

/// Hallazgos de esta regla en el testigo (los de otras reglas no cuentan: un testigo es de una).
fn analizar(ruta: &Path, regla: &str) -> Result<usize, Box<dyn Error>> {
    let bytes = std::fs::metadata(ruta)?.len();
    let raiz = fixtures();
    let rel = ruta.strip_prefix(&raiz)?.to_string_lossy().replace('\\', "/");
    let archivo = Descubierto { ruta: rel, absoluta: ruta.to_path_buf(), bytes };
    let resultado = motor::correr(&raiz, vec![archivo]);
    Ok(resultado.hallazgos.iter().filter(|h| h.regla == regla).count())
}

/// Qué espera un testigo: `malo*` dispara, `bueno*` no.
///
/// [por que también cuenta el directorio] Algunas reglas dependen del nombre del archivo
/// (`mixed-barrel-logic` solo mira `index.*`), así que el testigo vive en `malo/index.ts`.
fn espera_hallazgo(ruta: &Path) -> Option<bool> {
    let nombre = ruta.file_name()?.to_str()?;
    let carpeta = ruta.parent()?.file_name()?.to_str()?;
    let etiqueta = if nombre.starts_with("malo") || carpeta == "malo" {
        "malo"
    } else if nombre.starts_with("bueno") || carpeta == "bueno" {
        "bueno"
    } else {
        nombre
    };
    if etiqueta.starts_with("malo") { Some(true) } else if etiqueta.starts_with("bueno") { Some(false) } else { None }
}

#[test]
fn cada_regla_tiene_testigos_y_se_comportan() -> Result<(), Box<dyn Error>> {
    let mut sin_testigos: Vec<&str> = Vec::new();
    let mut fallos: Vec<String> = Vec::new();

    for regla in TODAS {
        let nombre = regla.nombre();
        // Las que solo existen por árbol no se pueden probar con un archivo suelto.
        if matches!(nombre, "directorio-abarrotado" | "higiene-cargo" | "codigo-duplicado-workspace") {
            continue;
        }
        let testigos = testigos(nombre);
        if testigos.is_empty() {
            sin_testigos.push(nombre);
            continue;
        }
        for ruta in &testigos {
            let Some(espera) = espera_hallazgo(ruta) else { continue };
            let encontrados = analizar(ruta, nombre)?;
            let dispara = encontrados > 0;
            if dispara != espera {
                let archivo = ruta.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                fallos.push(format!(
                    "{nombre}: {archivo} debía {} y dio {encontrados} hallazgos",
                    if espera { "disparar" } else { "callar" }
                ));
            }
        }
    }

    assert!(sin_testigos.is_empty(), "reglas sin testigos: {sin_testigos:?}");
    assert!(fallos.is_empty(), "{}", fallos.join("\n"));
    Ok(())
}

#[test]
fn ningun_testigo_queda_sin_nombre_valido() -> Result<(), Box<dyn Error>> {
    let mut sueltos: Vec<String> = Vec::new();
    for dir in std::fs::read_dir(fixtures())?.flatten() {
        for ruta in testigos(&dir.file_name().to_string_lossy()) {
            if espera_hallazgo(&ruta).is_none() {
                sueltos.push(ruta.to_string_lossy().into_owned());
            }
        }
    }
    assert!(sueltos.is_empty(), "testigos sin prefijo malo/bueno: {sueltos:?}");
    Ok(())
}

/// El testigo tiene que acabar en un lenguaje fuente; si no, la prueba mide otro lenguaje en
/// silencio (un `.sh` que el motor no conoce nunca dispararía nada).
#[test]
fn los_testigos_son_lenguaje_fuente() -> Result<(), Box<dyn Error>> {
    let mut mal: Vec<String> = Vec::new();
    for dir in std::fs::read_dir(fixtures())?.flatten() {
        for ruta in testigos(&dir.file_name().to_string_lossy()) {
            let lenguaje = Lenguaje::de(&ruta);
            if !lenguaje.es_fuente() {
                mal.push(format!("{}: extensión {lenguaje:?} no es fuente", ruta.display()));
            }
        }
    }
    assert!(mal.is_empty(), "{}", mal.join("\n"));
    Ok(())
}
