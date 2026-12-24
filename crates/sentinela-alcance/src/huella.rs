/*! Huella BLAKE3 del árbol de **código**, calculada en el portátil.

[por que en el portátil] El taller no tiene `.git` (Mutagen lo ignora, invariante §3.1): la réplica no
sabe qué rama ni qué commit está viendo. El portátil sí, y calcular aquí cuesta milisegundos.

[por que el árbol de blobs y no el commit] El sello tiene que sobrevivir a `git commit` y a los
cambios en docs: pasar `sentinela check` → editar `roadmap.md` o `Agente/` → commitear → `sentinela
close` no puede volver a compilar. `HEAD` cambia en ese commit; el mapa de blobs de código, no.
Cualquier edición de código sí lo cambia (`git hash-object` del archivo).

[por que se excluyen los documentos] Un `.md` no alimenta el compilador ni el motor de reglas. Si
entrara en la huella, escribir el roadmap invalidaría un sello verde y volvería la doble ejecución
que `S2` vino a quitar. */

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::clasificador::es_documento;
use crate::git;

/// SG-123: hash de las fuentes de reglas inyectado por build.rs (cambia al cambiar reglas).
pub const BUILD_HASH: &str = match option_env!("SENTINELA_BUILD_HASH") { Some(h) => h, None => "" };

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
        let valor = componer(version, raiz, &rutas);
        Ok(Self { valor, commit, rama, rutas, raiz: raiz.to_path_buf() })
    }

    /// Nombre corto (12 caracteres) para la línea de salida.
    pub fn corta(&self) -> &str {
        let corte = self.valor.char_indices().nth(12).map_or(self.valor.len(), |(i, _)| i);
        &self.valor[..corte]
    }
}

/// Huella = versión + mapa ordenado `ruta hash` del código rastreado, con lo tocado al día.
///
/// Un archivo borrado desaparece del mapa; un archivo nuevo se añade con su blob. Así el resultado
/// solo depende del contenido de código, no de cuántos commits haya por encima.
fn componer(version: &str, raiz: &Path, rutas: &[String]) -> String {
    let mut mapa: BTreeMap<String, String> = git::blobs_head(raiz).into_iter()
        .filter(|(ruta, _)| !es_documento(ruta))
        .collect();
    for ruta in rutas.iter().filter(|r| !es_documento(r)) {
        match git::hash_de_archivo(raiz, ruta) {
            Some(hash) => { mapa.insert(ruta.clone(), hash); }
            // Sin hash el archivo no existe (borrado): deja de contar.
            None => { mapa.remove(ruta); }
        }
    }
    let mut texto = String::new();
    // Escribir en un String no toca disco: en la practica no puede fallar.
    let _ = writeln!(texto, "sentinela {version} build {BUILD_HASH}");
    for (ruta, hash) in &mapa {
        let _ = writeln!(texto, "{ruta} {hash}"); // en memoria: no toca disco
    }
    blake3::hash(texto.as_bytes()).to_hex().to_string()
}

/// Huella de un árbol sin git (el taller cuando se invoca sin `--alcance`).
///
/// [por que recorre el disco] Allí no hay `ls-tree`; el coste se paga una vez y el resultado solo
/// se usa para sellar una corrida completa, no en el camino rápido.
pub fn de_arbol(raiz: &Path, version: &str) -> Result<String> {
    let mut texto = String::new();
    // Escribir en un String no toca disco: en la practica no puede fallar.
    let _ = writeln!(texto, "sentinela {version} build {BUILD_HASH}");
    for ruta in recorrer(raiz)? {
        if es_documento(&ruta) { continue; }
        let marca = std::fs::read(dentro_de(raiz, &ruta)).map(|b| blake3::hash(&b).to_hex().to_string())
            .unwrap_or_else(|_| "ausente".to_owned());
        let _ = writeln!(texto, "{ruta} {marca}"); // en memoria: no toca disco
    }
    Ok(blake3::hash(texto.as_bytes()).to_hex().to_string())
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

/// Rutas fuente bajo `raiz`, ordenadas. Solo para el modo sin git.
fn recorrer(raiz: &Path) -> Result<Vec<String>> {
    let mut salida = Vec::new();
    let mut pendientes = vec![raiz.to_path_buf()];
    while let Some(dir) = pendientes.pop() {
        let entradas = std::fs::read_dir(&dir)
            .map_err(|e| anyhow::anyhow!("no se pudo leer {}: {e}", dir.display()))?;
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
    // `.sentinelaignore` también entra en la huella: editarlo cambia el análisis que saldría.
    if (nombre.starts_with('.') && nombre != ".sentinelaignore")
        || matches!(nombre, "target" | "node_modules" | "dist")
    {
        return None;
    }
    match entrada.file_type().ok()? {
        t if t.is_dir() => { pendientes.push(ruta); None }
        t if t.is_file() => ruta.strip_prefix(raiz).ok().map(|rel| rel.to_string_lossy().replace('\\', "/")),
        _ => None,
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::process::Command;

    /// Repo temporal con un commit inicial; `None` si no hay git (la prueba no puede juzgar).
    fn repo(nombre: &str) -> Option<PathBuf> {
        let base = std::env::temp_dir().join(format!("sentinela-huella-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("src")).ok()?;
        std::fs::write(base.join("src/a.rs"), "fn a() {}\n").ok()?;
        std::fs::write(base.join("roadmap.md"), "# roadmap\n").ok()?;
        for args in [vec!["init", "-q"], vec!["add", "-A"], vec!["commit", "-qm", "base"]] {
            let estado = Command::new("git").arg("-C").arg(&base)
                .args(["-c", "user.email=t@t", "-c", "user.name=t"]).args(&args).status().ok()?;
            if !estado.success() { return None; }
        }
        Some(base)
    }

    /// SG-123: el build hash de las reglas entra en la huella; sin el, un sello viejo valdria tras reinstalar.
    #[test]
    fn sg123_el_build_hash_entra_en_la_huella() {
        assert!(!BUILD_HASH.is_empty(), "build.rs debe inyectar SENTINELA_BUILD_HASH");
        let Some(base) = repo("buildhash") else { return; };
        let con_hash = componer("0.1.0", &base, &[]);
        let sin_hash = {
            let mapa: std::collections::BTreeMap<String, String> = crate::git::blobs_head(&base).into_iter()
                .filter(|(ruta, _)| !crate::clasificador::es_documento(ruta)).collect();
            let mut texto = String::new();
            let _ = std::fmt::Write::write_str(&mut texto, "sentinela 0.1.0\n");
            for (ruta, hash) in &mapa { let _ = std::fmt::Write::write_str(&mut texto, &format!("{ruta} {hash}\n")); }
            blake3::hash(texto.as_bytes()).to_hex().to_string()
        };
        assert_ne!(con_hash, sin_hash, "la huella debe mezclar el BUILD_HASH");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn la_huella_misma_lista_da_el_mismo_valor() {
        let Some(base) = repo("igual") else { return; };
        let uno = componer("0.1.0", &base, &["src/a.rs".to_owned()]);
        let dos = componer("0.1.0", &base, &["src/a.rs".to_owned()]);
        assert_eq!(uno, dos);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn editar_el_codigo_cambia_la_huella() {
        let Some(base) = repo("edita") else { return; };
        let antes = componer("0.1.0", &base, &["src/a.rs".to_owned()]);
        let _ = std::fs::write(base.join("src/a.rs"), "fn a() { }\n");
        let despues = componer("0.1.0", &base, &["src/a.rs".to_owned()]);
        assert_ne!(antes, despues, "sin hashear el contenido, una edición pasaría por cache hit");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn borrar_un_archivo_de_codigo_cambia_la_huella() {
        let Some(base) = repo("borra") else { return; };
        let _ = std::fs::write(base.join("src/b.rs"), "fn b() {}\n");
        let _ = Command::new("git").arg("-C").arg(&base)
            .args(["-c", "user.email=t@t", "-c", "user.name=t", "add", "-A"]).status();
        let _ = Command::new("git").arg("-C").arg(&base)
            .args(["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-qm", "b"]).status();
        let antes = componer("0.1.0", &base, &[]);
        let _ = std::fs::remove_file(base.join("src/b.rs"));
        let despues = componer("0.1.0", &base, &["src/b.rs".to_owned()]);
        assert_ne!(antes, despues, "un borrado sin cambio de huella pasaría por verde");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn editar_docs_y_commitear_no_cambia_la_huella() {
        let Some(base) = repo("docs") else { return; };
        let _ = std::fs::write(base.join("src/a.rs"), "fn a() { 1; }\n");
        let antes = componer("0.1.0", &base, &["src/a.rs".to_owned()]);
        // Lo que hace el agente al cerrar: escribir el roadmap y commitear.
        let _ = std::fs::write(base.join("roadmap.md"), "# roadmap\n\n- [x] hecho\n");
        let _ = Command::new("git").arg("-C").arg(&base)
            .args(["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-qam", "docs"])
            .status();
        let despues = componer("0.1.0", &base, &["src/a.rs".to_owned()]);
        assert_eq!(antes, despues, "commitear docs no puede invalidar un sello verde");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn editar_sentinelaignore_cambia_la_huella() {
        let Some(base) = repo("ignore") else { return };
        std::fs::write(base.join(".sentinelaignore"), "legacy/\n").ok();
        let antes = componer("0.1.0", &base, &[".sentinelaignore".to_owned()]);
        std::fs::write(base.join(".sentinelaignore"), "legacy/\notro/\n").ok();
        let despues = componer("0.1.0", &base, &[".sentinelaignore".to_owned()]);
        assert_ne!(antes, despues, "editar una exclusión cambia el análisis y debe invalidar el sello");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn sin_repo_no_se_inventa_una_huella() {
        let base = std::env::temp_dir().join(format!("sentinela-huella-sin-git-{}", std::process::id()));
        let _ = std::fs::create_dir_all(base.join("src"));
        let _ = std::fs::write(base.join("src/a.rs"), "fn a() {}\n");
        // Sin `HEAD` el mapa está vacío: la huella es la de la versión, no una inventada por archivo.
        let uno = componer("0.1.0", &base, &[]);
        let dos = componer("0.1.0", &base, &[]);
        assert_eq!(uno, dos);
        let _ = std::fs::remove_dir_all(&base);
    }
}
