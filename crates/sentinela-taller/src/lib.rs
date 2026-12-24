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
pub fn reglas(json: bool, para_agentes: bool) -> anyhow::Result<()> {
    if para_agentes {
        println!("{}", hoja_para_agentes());
        return Ok(());
    }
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


/// SG-128: hoja compacta de reglas para agentes (≤3k tokens), generada de las reglas reales.
/// Una linea por regla: nombre (familia): que detecta -> como se arregla.
pub fn hoja_para_agentes() -> String {
    let mut filas: Vec<(String, String, String, String)> = sentinela_core::reglas::TODAS.iter()
        .map(|r| (r.nombre().to_owned(), format!("{:?}", r.familia()), r.descripcion().to_owned(),
            sentinela_core::sugerencias::de(r.nombre()).to_owned()))
        .collect();
    filas.extend(sentinela_core::reglas::DE_ARBOL.iter().map(|n| (
        (*n).to_owned(), "Arbol".to_owned(),
        sentinela_core::reglas::descripcion_de_arbol(n).to_owned(),
        sentinela_core::sugerencias::de(n).to_owned())));
    filas.sort();
    let mut salida = String::from("# sentinela: reglas del gate (nombre (familia): detecta -> arreglo)\n");
    for (nombre, familia, descripcion, sugerencia) in &filas {
        salida.push_str(&format!("{nombre} ({familia}): {descripcion} -> {sugerencia}\n"));
    }
    salida
}


/// SG-128: snippets malo/bueno minimos (de los fixtures) para `explicar`; vacios se omiten.
fn lineas_snippet(nombre: &str) -> Vec<String> {
    let Some((malo, bueno)) = sentinela_core::snippets::de(nombre) else { return Vec::new() };
    let mut salida = Vec::new();
    if !malo.is_empty() { salida.push(format!("Mal:      {malo}")); }
    if !bueno.is_empty() { salida.push(format!("Bien:     {bueno}")); }
    salida
}

/// SG-128: los mismos snippets como campos extra del JSON de `explicar`.
fn snippet_json(nombre: &str) -> serde_json::Value {
    match sentinela_core::snippets::de(nombre) {
        Some((malo, bueno)) => serde_json::json!({ "malo": malo, "bueno": bueno }),
        None => serde_json::json!({}),
    }
}

/// `sentinela explicar <regla>`: qué detecta la regla y cómo se arregla.
pub fn explicar(regla: &str, json: bool) -> anyhow::Result<()> {
    let buscar = |nombre: &str| sentinela_core::reglas::TODAS.iter().find(|r| r.nombre() == nombre);
    let encontrada = buscar(regla).or_else(|| buscar(&format!("{regla}-rs")));
    if encontrada.is_none() && sentinela_core::reglas::DE_ARBOL.contains(&regla) {
        let sugerencia = sentinela_core::sugerencias::de(regla);
        if json {
            let mut salida = serde_json::json!({
                "regla": regla,
                "familia": "Arbol",
                "descripcion": sentinela_core::reglas::descripcion_de_arbol(regla),
                "sugerencia": sugerencia,
            });
            if let Some(obj) = salida.as_object_mut() { obj.extend(snippet_json(regla).as_object().cloned().unwrap_or_default()); }
            println!("{}", salida);
        } else {
            println!("{}\nDetecta:  {}\nArreglo:  {}", regla,
                sentinela_core::reglas::descripcion_de_arbol(regla), sugerencia);
            for linea in lineas_snippet(regla) { println!("{linea}"); }
        }
        return Ok(());
    }
    let Some(regla) = encontrada else {
        anyhow::bail!("regla desconocida: {regla}\nLista completa en `sentinela reglas`");
    };
    let sugerencia = sentinela_core::sugerencias::de(regla.nombre());
    if json {
        let mut salida = serde_json::json!({
            "regla": regla.nombre(),
            "familia": format!("{:?}", regla.familia()),
            "descripcion": regla.descripcion(),
            "sugerencia": sugerencia,
        });
        if let Some(obj) = salida.as_object_mut() { obj.extend(snippet_json(regla.nombre()).as_object().cloned().unwrap_or_default()); }
        println!("{}", salida);
    } else {
        println!("{}\nDetecta:  {}\nArreglo:  {}", regla.nombre(), regla.descripcion(), sugerencia);
        for linea in lineas_snippet(regla.nombre()) { println!("{linea}"); }
    }
    Ok(())
}

pub use mapa::{artefactos, duenos, puertos, sondas};
pub use paquete::{base, bd, binario, cargo, cli_exe, comandos};
pub use sistema::{config_migrar, entorno, estado, estado_linea, guardia, host, mutagen, procesos, rutas, transporte, tunel};

#[cfg(test)]
mod pruebas_hoja {
    /// SG-128: la hoja cabe en ~3k tokens (estimacion chars/4) y nombra todas las reglas.
    #[test]
    fn sg128_la_hoja_cabe_en_3k_tokens() {
        let hoja = super::hoja_para_agentes();
        assert!(hoja.len() / 4 <= 3000, "tokens aprox: {}", hoja.len() / 4);
        for regla in sentinela_core::reglas::TODAS.iter().map(|r| r.nombre())
            .chain(sentinela_core::reglas::DE_ARBOL.iter().copied())
        {
            assert!(hoja.contains(regla), "falta {regla} en la hoja");
        }
    }
}
