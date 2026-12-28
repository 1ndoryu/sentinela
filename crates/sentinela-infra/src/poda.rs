/*! Recortes de targets que el barrido hace antes del techo global.

[por que aparte de `sweep`] Cada recorte tiene su propio criterio de qué se deja —`debug/deps` no se
toca, el incremental conserva dos sesiones— y la decisión de si se puede borrar sigue pasando por
`Barrido::borrar`. Aquí solo se eligen los candidatos; el candado, el mapa y las protecciones no se
leen desde este módulo.

[por que el incremental se poda por límite y no por antigüedad] Cargo lo regenera solo; mirar el
mtime dejaría vivo lo que más espacio ocupa y ya no sirve. Se conservan las dos configuraciones y
sesiones más nuevas de cada crate, que es lo que reutiliza el siguiente build. */

use std::path::Path;

use crate::{disco, proteccion};

/// Recorta lo que Cargo regenera solo antes de que el techo global decida (19AA-11).
pub(super) fn recortar_proyectos(
    raiz: &Path,
    max_proyecto_gb: u64,
    max_proyecto_h: u64,
    borrar: &mut dyn FnMut(&Path, &str),
) {
    let tope = max_proyecto_gb * 1_073_741_824;
    let Ok(entradas) = std::fs::read_dir(raiz) else { return };
    let proyectos: Vec<_> = entradas.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    for proyecto in proyectos {
        if disco::tamano(&proyecto) <= tope { continue; }
        // `debug/deps` se deja: tirarlo obliga a recompilar todas las dependencias.
        for sub in ["debug/incremental", "debug/build"] {
            // sentinela-ok(path-join-sin-canonicalize): `sub` es el literal del bucle, no una ruta de fuera
            let dir = proyecto.join(sub);
            if !dir.is_dir() { continue; }
            for ant in proteccion::hijos_viejos(&dir, max_proyecto_h) {
                borrar(&ant, &format!("tope por proyecto {max_proyecto_gb} GB"));
            }
        }
    }
}

/// En `debug/incremental` se conservan las 2 configuraciones y sesiones más recientes.
///
/// Devuelve los bytes liberados. Con `simular` no borra y devuelve `0`.
pub(super) fn podar_incremental(raiz: &Path, simular: bool, log: &mut dyn FnMut(&str)) -> u64 {
    if simular {
        log("dry-run: se podarían las sesiones y configuraciones viejas de debug/incremental");
        return 0;
    }
    let Ok(entradas) = std::fs::read_dir(raiz) else { return 0 };
    let mut liberado = 0;
    for proyecto in entradas.flatten().map(|e| e.path()) {
        let inc = proyecto.join("debug/incremental");
        if !inc.is_dir() { continue; }
        let antes = disco::tamano(&inc);
        // Sesiones dentro de cada configuración: sobra todo menos las 2 más nuevas.
        if let Ok(configs) = std::fs::read_dir(&inc) {
            for config in configs.flatten().map(|e| e.path()) {
                for viejo in proteccion::mas_nuevos_sobran(&config, 2) { let _ = std::fs::remove_dir_all(viejo); } // poda best-effort: si no se puede borrar, se reintenta en la próxima pasada
            }
        }
        // Configuraciones por crate: `<crate>-<hash>`, se quedan las 2 más nuevas de cada crate.
        for crate_ in proteccion::crates_de_configuracion(&inc) {
            for viejo in proteccion::mas_nuevos_sobran_filtrado(&inc, &crate_, 2) {
                let _ = std::fs::remove_dir_all(viejo); // poda best-effort: un fallo de borrado no detiene la limpieza
            }
        }
        let despues = disco::tamano(&inc);
        liberado += antes.saturating_sub(despues);
    }
    liberado
}
