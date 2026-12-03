/*! Qué se protege y cómo se listan los candidatos del barrido.

[por que aparte de `sweep`] Estas funciones no deciden nada: solo dicen qué nombres son datos, qué
checkouts están sucios y qué hijos son los más nuevos. El barrido las usa; separarlas deja cada
archivo con una responsabilidad y por debajo del límite de líneas que el propio gate vigila.

[por que las listas son cerradas] Un barrido que borre «lo que no reconoce» borra el trabajo de
alguien. Todo lo que aquí se marca como dato se protege con o sin antigüedad, y fuera del suelo
solo se limpian familias medidas, no cualquier cosa que aparezca. */

use std::path::{Path, PathBuf};

use crate::disco;

/// Patrones que nunca se borran. En `/var/tmp` los comprimidos también: ahí el taller deja
/// artefactos que sí valen. En `/tmp` y en las cachés un `.tar.gz` es parte de la caché.
pub fn es_dato(nombre: &str, con_archivos: bool) -> bool {
    let datos = ["dump", "sql", "sqlite", "sqlite3"];
    if datos.iter().any(|e| nombre.ends_with(&format!(".{e}"))) { return true; }
    con_archivos && ["tar", "tar.gz", "tar.xz", "tar.zst", "tgz", "gz", "xz", "zst"]
        .iter().any(|e| nombre.ends_with(&format!(".{e}")))
}

/// Familias de `/tmp` que se limpian fuera del suelo (medidas el 2026-10-19).
pub fn es_familia_conocida(nombre: &str) -> bool {
    ["wm-", "vs-", "sentinel-", "almacen-persistido-"].iter().any(|p| nombre.starts_with(p))
        || nombre == "vscode-test-cssvar"
        || nombre.ends_with("-t.log") || nombre.starts_with("gs-core")
}

pub fn hay_git() -> bool {
    std::process::Command::new("git").arg("--version").output().is_ok_and(|s| s.status.success())
}

/// Directorios (hasta 5 niveles) que contienen un archivo de datos, según la lista de patrones.
pub fn hallazgos_de_datos(raiz: &Path, con_archivos: bool) -> Vec<PathBuf> {
    let mut salida = Vec::new();
    // Un `find` con los patrones de la lista; el filtro de profundidad evita blindar un árbol
    // entero por un `.sql` de migraciones enterrado en un checkout.
    let mut orden = std::process::Command::new("find");
    orden.arg(raiz).args(["-xdev", "-maxdepth", "5", "("]);
    let mut primero = true;
    for ext in ["dump", "sql", "sqlite", "sqlite3"] {
        if !primero { orden.arg("-o"); }
        orden.args(["-name", &format!("*.{ext}")]);
        primero = false;
    }
    if con_archivos {
        for ext in ["tar", "tar.*", "tgz", "gz", "xz", "zst"] {
            orden.arg("-o").args(["-name", &format!("*.{ext}")]);
        }
    }
    orden.arg(")").args(["-printf", "%h\n"]);
    let Ok(salida_find) = orden.output() else { return salida };
    for linea in String::from_utf8_lossy(&salida_find.stdout).lines() {
        if !linea.is_empty() { salida.push(PathBuf::from(linea)); }
    }
    salida
}

/// Checkouts con cambios sin commitear (hasta 4 niveles de `.git`).
pub fn hallazgos_de_git(raiz: &Path) -> Vec<PathBuf> {
    let mut salida = Vec::new();
    let Ok(lista) = std::process::Command::new("find")
        .arg(raiz).args(["-xdev", "-maxdepth", "4", "-name", ".git", "-print"]).output() else { return salida };
    for linea in String::from_utf8_lossy(&lista.stdout).lines() {
        let Some(checkout) = Path::new(linea).parent() else { continue };
        let sucio = std::process::Command::new("git").arg("-C").arg(checkout).args(["status", "--porcelain"]).output()
            .is_ok_and(|s| s.status.success() && !s.stdout.is_empty());
        if sucio { salida.push(checkout.to_path_buf()); }
    }
    salida
}

/// Subdirectorios de `dir` sin tocar en `horas` horas (máximo 2 niveles).
pub fn hijos_viejos(dir: &Path, horas: u64) -> Vec<PathBuf> {
    let mut salida = Vec::new();
    let Ok(lista) = std::process::Command::new("find")
        .arg(dir).args(["-mindepth", "1", "-maxdepth", "2", "-type", "d",
                        "-mmin", &format!("+{}", horas * 60), "-print"]).output() else { return salida };
    for linea in String::from_utf8_lossy(&lista.stdout).lines().take(400) {
        if !linea.is_empty() { salida.push(PathBuf::from(linea)); }
    }
    salida
}

/// Todos los hijos menos los `conservar` más recientes.
pub fn mas_nuevos_sobran(dir: &Path, conservar: usize) -> Vec<PathBuf> {
    mas_nuevos_sobran_filtrado(dir, "", conservar)
}

/// Ídem, solo los que empiezan por `prefijo`.
pub fn mas_nuevos_sobran_filtrado(dir: &Path, prefijo: &str, conservar: usize) -> Vec<PathBuf> {
    let Ok(entradas) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut hijos: Vec<(u64, PathBuf)> = entradas.flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(prefijo)))
        .map(|p| (disco::ultima_escritura(&p), p))
        .collect();
    hijos.sort_by_key(|(tocado, _)| std::cmp::Reverse(*tocado));
    hijos.into_iter().skip(conservar).map(|(_, p)| p).collect()
}

/// Nombres de crate en `incremental/<crate>-<hash>`: `<crate>` es todo menos el último `-hash`.
pub fn crates_de_configuracion(dir: &Path) -> Vec<String> {
    let Ok(entradas) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut nombres: Vec<String> = entradas.flatten()
        .filter_map(|e| e.file_name().to_str().map(str::to_owned))
        .filter_map(|n| n.rsplit_once('-').map(|(c, _)| c.to_owned()))
        .collect();
    nombres.sort();
    nombres.dedup();
    nombres
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn los_datos_se_reconocen_por_extension() {
        assert!(es_dato("respaldo.sql", false));
        assert!(es_dato("bd.dump", false));
        assert!(!es_dato("paquete.tar.gz", false));
        assert!(es_dato("paquete.tar.gz", true));
        assert!(!es_dato("código.rs", true));
    }

    #[test]
    fn fuera_del_suelo_solo_se_limpian_familias_conocidas_de_tmp() {
        assert!(es_familia_conocida("wm-cache"));
        assert!(es_familia_conocida("vscode-test-cssvar"));
        assert!(!es_familia_conocida("algo-de-otro"));
    }
}
