/*! Mando del taller: transporte al taller, arranques, artefactos y cierre.
//!
//! [por que hay tres carpetas y re-exports] `sistema`, `paquete` y `mapa` separan por responsabilidad
//! (la regla `directorio-abarrotado` pide 12 archivos por carpeta como máximo). Los `pub use` de
//! abajo conservan las rutas históricas (`crate::transporte`), así que mover un archivo no obliga a
//! tocar a sus consumidores.
*/
pub mod audit;
pub mod cierre;
pub mod cita;
pub mod ciclo;
pub mod config;
pub mod contexto;
pub mod escritorio;
pub mod ficha;
pub mod gestion;
pub mod instalacion;
pub mod mapa;
pub mod overflow;
pub mod paquete;
pub mod privacidad;
pub mod ram;
pub mod ruta;
pub mod sistema;
pub mod taller;
pub mod uso;

// Rutas históricas de los módulos que viven en `gestion/`.
pub use gestion::{bloqueo, diagnostico, hook, proyectos};

/// `sentinela reglas`: la lista de reglas con su familia, para elegir qué explicar.
pub fn reglas(json: bool) -> anyhow::Result<()> {
    let mut filas: Vec<(&str, String, &str)> = sentinela_core::reglas::TODAS
        .iter()
        .map(|r| (r.nombre(), format!("{:?}", r.familia()), r.descripcion()))
        .collect();
    // Las de árbol también bloquean: sin ellas el catálogo ocultaba reglas enteras (SG-54).
    filas.extend(sentinela_core::reglas::DE_ARBOL.iter()
        .map(|n| (*n, "Arbol".to_owned(), sentinela_core::reglas::descripcion_de_arbol(n))));
    filas.sort_by(|a, b| a.0.cmp(b.0));
    if json {
        let lista: Vec<serde_json::Value> = filas.iter()
            .map(|(n, f, d)| serde_json::json!({ "regla": n, "familia": f, "descripcion": d }))
            .collect();
        println!("{}", serde_json::to_string_pretty(&lista)?);
        return Ok(());
    }
    for (nombre, familia, descripcion) in filas {
        println!("{nombre:<34} {familia:<10} {descripcion}");
    }
    println!();
    println!("Exclusiones: que quita cada una (SG-7)");
    println!("  sentinela ignore (ignorados.json)  el proyecto sale de la gestion y de los barridos");
    println!("  [proyectos_ignorados] en config    ids fuera de los barridos");
    println!("  .sentinelaignore por carpeta       rutas dentro del proyecto fuera del analisis (en la raiz, vacio no vale)");
    println!("  sentinela.toml por archivo         calla reglas concretas con motivo");
    println!("  sync.ignorar en config             solo Mutagen: no viaja a la replica; no excluye del analisis");
    println!("  sinEscanear = true en la ficha     fuera de los barridos, sigue en la gestion (status/up)");
    Ok(())
}

/// `sentinela explicar <regla>`: qué detecta la regla y cómo se arregla.
pub fn explicar(regla: &str, json: bool) -> anyhow::Result<()> {
    let buscar = |nombre: &str| sentinela_core::reglas::TODAS.iter().find(|r| r.nombre() == nombre);
    let encontrada = buscar(regla).or_else(|| buscar(&format!("{regla}-rs")));
    if encontrada.is_none() && sentinela_core::reglas::DE_ARBOL.contains(&regla) {
        let sugerencia = sentinela_core::sugerencias::de(regla);
        if json {
            println!("{}", serde_json::json!({
                "regla": regla,
                "familia": "Arbol",
                "descripcion": sentinela_core::reglas::descripcion_de_arbol(regla),
                "sugerencia": sugerencia,
            }));
        } else {
            println!("{}\nDetecta:  {}\nArreglo:  {}", regla,
                sentinela_core::reglas::descripcion_de_arbol(regla), sugerencia);
        }
        return Ok(());
    }
    let Some(regla) = encontrada else {
        anyhow::bail!("regla desconocida: {regla}\nLista completa en `sentinela reglas`");
    };
    let sugerencia = sentinela_core::sugerencias::de(regla.nombre());
    if json {
        println!("{}", serde_json::json!({
            "regla": regla.nombre(),
            "familia": format!("{:?}", regla.familia()),
            "descripcion": regla.descripcion(),
            "sugerencia": sugerencia,
        }));
    } else {
        println!("{}\nDetecta:  {}\nArreglo:  {}", regla.nombre(), regla.descripcion(), sugerencia);
    }
    Ok(())
}

pub use mapa::{artefactos, duenos, puertos, sondas};
pub use paquete::{base, bd, binario, cargo, cli_exe, comandos};
pub use sistema::{config_migrar, entorno, estado, estado_linea, guardia, host, mutagen, procesos, rutas, transporte, tunel};
