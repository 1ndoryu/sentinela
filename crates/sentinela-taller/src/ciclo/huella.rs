/*! Huellas de 'up' (SG-63): qué fuente produciría el binario/dist que ya está publicado.

[por que dos huellas y no el mtime] Mutagen toca fechas al sincronizar y un 'stop'+'up' sin cambios
recompilaba igual: la condición de salto tiene que ser el contenido. Se hashea por archivo
(ruta + sha256) y el resumen hashea la lista, así un árbol grande no se carga entero en memoria.
[por que la versión de rustc entra en la del Rust] El binario publicado lo hizo el rustc de la 66;
si ese toolchain cambia, la misma fuente ya no produce el mismo binario y hay que recompilar. */

use std::path::{Path, PathBuf};

use crate::transporte;

/// Directorios que nunca cuentan: son salida, no fuente, y pueden ser enormes.
const EXCLUIDAS: &[&str] = &["target", "node_modules", ".git", "dist"];

/// Huella del Rust: manifiestos, '*.rs' de 'src/' y 'crates/', 'build.rs' de cualquier nivel,
/// 'migrations/', '.sqlx/' y 'templates/', más la versión de rustc que compiló lo publicado.
pub fn huella_rust(raiz: &Path, rustc: &str) -> String {
    let mut archivos = Vec::new();
    recolectar(raiz, raiz, &mut archivos);
    archivos.retain(|rel| es_fuente_rust(rel));
    resumen(raiz, &archivos, &format!("rustc={rustc}"))
}

/// Huella del front: todo lo que hay bajo el padre del 'dist' salvo el propio 'dist' (es la
/// salida), más el env efectivo con el que se construye.
pub fn huella_front(raiz: &Path, dist: &str, env_efectivo: &str) -> String {
    let base = Path::new(dist).parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let dist_limpio = dist.trim_end_matches('/');
    let mut archivos = Vec::new();
    recolectar(&raiz.join(base), raiz, &mut archivos);
    archivos.retain(|rel| {
        let r = rel.to_string_lossy().replace('\\', "/");
        !r.starts_with(&format!("{dist_limpio}/")) && r != dist_limpio
    });
    resumen(raiz, &archivos, &format!("env={env_efectivo}"))
}

fn es_fuente_rust(rel: &Path) -> bool {
    let texto = rel.to_string_lossy().replace('\\', "/");
    if texto == "Cargo.toml" || texto == "Cargo.lock" { return true; }
    if rel.file_name().is_some_and(|n| n == "build.rs") { return true; }
    let es_rs = rel.extension().is_some_and(|e| e == "rs");
    (es_rs && (texto.starts_with("src/") || texto.starts_with("crates/")))
        || texto.starts_with("migrations/")
        || texto.starts_with(".sqlx/")
        || texto.starts_with("templates/")
}

/// Junta las rutas relativas de todos los archivos bajo 'dir' (salvo las excluidas), ordenadas.
fn recolectar(dir: &Path, raiz: &Path, salida: &mut Vec<PathBuf>) {
    let Ok(entradas) = std::fs::read_dir(dir) else { return };
    let mut vistos: Vec<_> = entradas.flatten().collect();
    vistos.sort_by_key(|e| e.file_name());
    for entrada in vistos {
        let ruta = entrada.path();
        let nombre = entrada.file_name().to_string_lossy().into_owned();
        if EXCLUIDAS.contains(&nombre.as_str()) { continue; }
        if ruta.is_dir() {
            recolectar(&ruta, raiz, salida);
        } else if let Ok(rel) = ruta.strip_prefix(raiz) {
            salida.push(rel.to_path_buf());
        }
    }
}

/// 'sha256' de la lista 'ruta' + sha256(archivo) más una línea propia (rustc o env).
fn resumen(raiz: &Path, archivos: &[PathBuf], propio: &str) -> String {
    let base = raiz.canonicalize().unwrap_or_else(|_| raiz.to_path_buf());
    let mut texto = format!("{propio}\n");
    for rel in archivos {
        let ok = transporte::sha256_local(&base.join(rel)).unwrap_or_default();
        texto.push_str(&rel.to_string_lossy().replace('\\', "/"));
        texto.push('\0');
        texto.push_str(&ok);
        texto.push('\n');
    }
    transporte::bytes_a_hex(&transporte::sha256(texto.as_bytes()))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn caja(nombre: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sentinela-huella-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    #[test]
    fn la_huella_rust_cambia_con_la_fuente_y_no_con_el_target() {
        let dir = caja("rust");
        let _ = std::fs::create_dir_all(dir.join("src"));
        let _ = std::fs::create_dir_all(dir.join("target/debug"));
        let _ = std::fs::write(dir.join("Cargo.toml"), "[package]\n");
        let _ = std::fs::write(dir.join("src/main.rs"), "fn main() {}\n");
        let _ = std::fs::write(dir.join("target/debug/bin"), "salida");
        let antes = huella_rust(&dir, "rustc 1.0");
        let _ = std::fs::write(dir.join("target/debug/bin"), "otra salida");
        assert_eq!(huella_rust(&dir, "rustc 1.0"), antes, "la salida no es fuente");
        let _ = std::fs::write(dir.join("src/main.rs"), "fn main() { println!(); }\n");
        assert_ne!(huella_rust(&dir, "rustc 1.0"), antes, "cambiar la fuente cambia la huella");
        assert_ne!(huella_rust(&dir, "rustc 2.0"), antes, "cambiar el rustc también");
    }

    #[test]
    fn la_huella_front_ignora_el_dist_y_escucha_al_env() {
        let dir = caja("front");
        let _ = std::fs::create_dir_all(dir.join("frontend/src"));
        let _ = std::fs::create_dir_all(dir.join("frontend/dist"));
        let _ = std::fs::write(dir.join("frontend/src/app.ts"), "1");
        let _ = std::fs::write(dir.join("frontend/dist/index.html"), "<html>v1");
        let antes = huella_front(&dir, "frontend/dist", "NODE_ENV=prod");
        let _ = std::fs::write(dir.join("frontend/dist/index.html"), "<html>v2");
        assert_eq!(huella_front(&dir, "frontend/dist", "NODE_ENV=prod"), antes, "el dist es la salida");
        assert_ne!(huella_front(&dir, "frontend/dist", "NODE_ENV=dev"), antes, "el env efectivo cuenta");
    }
}
