/*! Huella BLAKE3 de un estado del árbol, calculada en el portátil.

[por que en el portátil] La 89 no tiene `.git` (Mutagen lo ignora, invariante §3.1): la réplica no
sabe qué rama ni qué commit está viendo. El portátil sí, y calcular aquí cuesta milisegundos.

[por que el commit entra en la huella] Dos estados con los mismos archivos tocados y commits
distintos no son el mismo árbol: uno puede traer un cambio de `Cargo.lock` de otra rama.

[por que se hashea el contenido y no solo la lista] `git diff --name-only` no cambia cuando se
edita el mismo archivo otra vez: sin el contenido, un sello verde de hace un minuto taparía una
edición nueva. */

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::git;

/// Estado del árbol: de dónde sale y qué huella tiene.
#[derive(Debug, Clone)]
pub struct Huella {
    pub valor: String,
    pub commit: String,
    pub rama: String,
    /// Rutas tocadas (modificadas o nuevas), relativas a la raíz, como las da git.
    pub rutas: Vec<String>,
    pub raiz: PathBuf,
}

impl Huella {
    /// Huella del estado actual de `raiz` frente a `HEAD`.
    pub fn calcular(raiz: &Path, version: &str) -> Result<Self> {
        let commit = git::linea(raiz, &["rev-parse", "HEAD"]).unwrap_or_else(|| "sin-commit".to_owned());
        let rama = git::linea(raiz, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_else(|| "?".to_owned());
        let rutas = git::rutas_tocadas(raiz);
        let valor = componer(version, &commit, raiz, &rutas);
        Ok(Self { valor, commit, rama, rutas, raiz: raiz.to_path_buf() })
    }

    /// Nombre corto (12 caracteres) para la línea de salida.
    pub fn corta(&self) -> &str {
        self.valor.get(..12).unwrap_or(&self.valor)
    }
}

/// Huella = versión + commit + (ruta, contenido) de cada archivo tocado.
///
/// Un archivo borrado o ilegible aporta una marca fija: que no exista también es un estado, y dos
/// borrados del mismo nombre tienen que dar la misma huella.
fn componer(version: &str, commit: &str, raiz: &Path, rutas: &[String]) -> String {
    let mut texto = String::new();
    let _ = writeln!(texto, "sentinela {version}");
    let _ = writeln!(texto, "commit {commit}");
    for ruta in rutas {
        let marca = std::fs::read(dentro_de(raiz, ruta))
            .map(|b| blake3::hash(&b).to_hex().to_string())
            .unwrap_or_else(|_| "ausente".to_owned());
        let _ = writeln!(texto, "{ruta} {marca}");
    }
    blake3::hash(texto.as_bytes()).to_hex().to_string()
}

/// Ruta relativa unida a la base, solo si sigue dentro. Las rutas vienen de `git`, pero un repo
/// ajeno puede listar `../algo`; sin la comprobación se hashearía un archivo de fuera del proyecto.
fn dentro_de(base: &Path, relativa: &str) -> PathBuf {
    let ruta = base.join(relativa);
    let (Ok(canonica), Ok(canonica_base)) = (ruta.canonicalize(), base.canonicalize()) else {
        // No existe (borrado) o base rara: se devuelve el candidato; `read` fallará y será «ausente».
        return ruta;
    };
    if canonica.starts_with(&canonica_base) { canonica } else { base.to_path_buf() }
}

/// Huella de un árbol sin git (la 89 cuando se invoca sin `--desde-portatil`).
pub fn de_arbol(raiz: &Path, version: &str) -> Result<String> {
    let mut texto = String::new();
    let _ = writeln!(texto, "sentinela {version}");
    for ruta in recorrer(raiz)? {
        let marca = std::fs::read(dentro_de(raiz, &ruta)).map(|b| blake3::hash(&b).to_hex().to_string())
            .unwrap_or_else(|_| "ausente".to_owned());
        let _ = writeln!(texto, "{ruta} {marca}");
    }
    Ok(blake3::hash(texto.as_bytes()).to_hex().to_string())
}

/// Rutas fuente bajo `raiz`, ordenadas. Solo para el modo sin git.
fn recorrer(raiz: &Path) -> Result<Vec<String>> {
    let mut salida = Vec::new();
    let mut pendientes = vec![raiz.to_path_buf()];
    while let Some(dir) = pendientes.pop() {
        let entradas = std::fs::read_dir(&dir).with_context(|| format!("no se pudo leer {}", dir.display()))?;
        for entrada in entradas.flatten() {
            if let Some(rel) = visitar(entrada, raiz, &mut pendientes) { salida.push(rel); }
        }
    }
    salida.sort();
    Ok(salida)
}

/// Clasifica una entrada: si es carpeta la encola y devuelve `None`; si es archivo, su ruta relativa.
fn visitar(entrada: std::fs::DirEntry, raiz: &Path, pendientes: &mut Vec<PathBuf>) -> Option<String> {
    let ruta = entrada.path();
    let nombre = ruta.file_name().and_then(|n| n.to_str()).unwrap_or("");
    if nombre.starts_with('.') || matches!(nombre, "target" | "node_modules" | "dist") { return None; }
    match entrada.file_type().ok()? {
        t if t.is_dir() => { pendientes.push(ruta); None }
        t if t.is_file() => ruta.strip_prefix(raiz).ok().map(|rel| rel.to_string_lossy().replace('\\', "/")),
        _ => None,
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_misma_lista_da_la_misma_huella() {
        let base = std::env::temp_dir().join("sentinela-huella-igual");
        let _ = std::fs::create_dir_all(&base);
        let _ = std::fs::write(base.join("a.rs"), "fn a() {}");
        let uno = componer("0.1.0", "abc", &base, &["a.rs".to_owned()]);
        let dos = componer("0.1.0", "abc", &base, &["a.rs".to_owned()]);
        assert_eq!(uno, dos);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn editar_el_mismo_archivo_cambia_la_huella() {
        let base = std::env::temp_dir().join("sentinela-huella-edita");
        let _ = std::fs::create_dir_all(&base);
        let ruta = vec!["a.rs".to_owned()];
        let _ = std::fs::write(base.join("a.rs"), "fn a() {}");
        let uno = componer("0.1.0", "abc", &base, &ruta);
        let _ = std::fs::write(base.join("a.rs"), "fn a() { }");
        let dos = componer("0.1.0", "abc", &base, &ruta);
        assert_ne!(uno, dos, "sin hashear el contenido, una edición pasaría por cache hit");
        let _ = std::fs::remove_dir_all(&base);
    }
}
