//! SG-123 (P0-8): hash de build de las fuentes de reglas del motor.
//!
//! El sello se firma contra una huella del codigo analizado; si las reglas cambian (reinstalando
//! un sentinela nuevo) la huella debe cambiar aunque el codigo del proyecto no se toque. Este
//! build.rs hashea los fuentes de `sentinela-core/src` (reglas, apoyo, excepciones, motor) con
//! FNV-1a y lo publica como `SENTINELA_BUILD_HASH`; `huella` lo mezcla en su valor.

use std::path::{Path, PathBuf};

fn mezclar(hash: &mut u64, byte: u8) {
    *hash ^= u64::from(byte);
    *hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
}

fn recolectar(dir: &Path, salida: &mut Vec<PathBuf>) {
    let Ok(entradas) = std::fs::read_dir(dir) else { return };
    for entrada in entradas.flatten() {
        let ruta = entrada.path();
        if ruta.is_dir() {
            recolectar(&ruta, salida);
        } else if ruta.extension().is_some_and(|e| e == "rs") {
            salida.push(ruta);
        }
    }
}

fn main() {
    let manifiesto = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let src = manifiesto.join("../sentinela-core/src");
    println!("cargo:rerun-if-changed={}", src.display());
    let mut rutas = Vec::new();
    recolectar(&src, &mut rutas);
    rutas.sort();
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for ruta in &rutas {
        for b in ruta.to_string_lossy().bytes() { mezclar(&mut hash, b); }
        if let Ok(bytes) = std::fs::read(ruta) {
            for b in bytes { mezclar(&mut hash, b); }
        }
    }
    println!("cargo:rustc-env=SENTINELA_BUILD_HASH={hash:016x}");
}
