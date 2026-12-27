/*! `sentinela privacidad [--staged|--todo|--historial]`: datos personales antes de publicar.

Todo corre en el portátil: el detector mira la copia que se va a comitear y el historial de su
repo, y la réplica del taller no tiene `.git`. Es de las pocas cosas que NO se delega allí.

[por que tres modos] `--staged` es el gate de pre-commit (lo que entraría en este commit);
`--todo`, la foto del árbol rastreado; `--historial`, lo que ya está escrito y solo se retira
reescribiendo la historia. Los tres hacen falta: un dato borrado del árbol sigue en el historial.

[por que los términos privados vienen de fuera del repo] Un detector que lleva dentro la lista de
hosts y cuentas a ocultar publica la lista. Se leen de `~/.config/sentinela/privacidad.local.toml`
y, si no existe, se sigue con las reglas genéricas: degradar, no fallar. */

mod reglas;
mod toml_simple;

use std::path::{Path, PathBuf};
use std::process::Command;

pub use reglas::{hallazgos_en_texto, Hallazgo, MARCA_IGNORAR};

/// Escanea un texto con las reglas del área (el diff de `close`, por ejemplo).
pub fn revisar_texto(texto: &str, ruta: &str, config: &Option<PathBuf>) -> anyhow::Result<Vec<Hallazgo>> {
    Ok(hallazgos_en_texto(texto, ruta, &reglas_para(config)?))
}

/// Qué se escanea.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modo {
    /// Lo que entraría en el próximo commit.
    Staged,
    /// Todo lo rastreado por git.
    Todo,
    /// Las líneas añadidas de todos los commits.
    Historial,
}

impl Modo {
    pub fn como_texto(self) -> &'static str {
        match self {
            Modo::Staged => "staged",
            Modo::Todo => "todo",
            Modo::Historial => "historial",
        }
    }
}

/// `sentinela privacidad`.
#[derive(Debug, Clone)]
pub struct Opciones {
    pub modo: Modo,
    /// Repo a escanear; por defecto, el directorio actual.
    ///
    /// [por que existe] El historial de un repo publicado se revisa sobre un clon o un mirror, que
    /// es lo que de verdad se publicó, no sobre el árbol de trabajo.
    pub raiz: Option<PathBuf>,
    /// Configuración de términos privados; por defecto, la del usuario.
    pub config: Option<PathBuf>,
}

impl Default for Opciones {
    fn default() -> Self {
        Self { modo: Modo::Staged, raiz: None, config: None }
    }
}

/// Ejecuta el escaneo y devuelve su código: 0 sin hallazgos, 1 con ellos, 2 si no se pudo.
pub fn ejecutar(op: &Opciones) -> i32 {
    match revisar(op) {
        Ok(hallazgos) => {
            if hallazgos.is_empty() {
                println!("privacidad ({}): sin datos personales", op.modo.como_texto());
                0
            } else {
                for h in &hallazgos { eprintln!("{}", h.como_texto()); }
                eprintln!("privacidad ({}): {} hallazgo(s) de datos personales", op.modo.como_texto(), hallazgos.len());
                1
            }
        }
        Err(e) => {
            eprintln!("privacidad: {e}");
            2
        }
    }
}

/// Escanea y devuelve los hallazgos.
pub fn revisar(op: &Opciones) -> anyhow::Result<Vec<Hallazgo>> {
    let raiz = op.raiz.clone().unwrap_or(std::env::current_dir()?);
    if op.modo == Modo::Historial && !es_repo_git(&raiz) {
        // Sin `.git` no hay historial: decirlo en claro en vez de que git vuelque su error.
        anyhow::bail!("{} no es un repo git; el historial se escanea con --raiz <clon o mirror>", raiz.display());
    }
    let reglas = rules(&op.config)?;
    let mut hallazgos = match op.modo {
        Modo::Historial => historial(&raiz, &reglas)?,
        Modo::Staged | Modo::Todo => arbol(&raiz, op.modo, &reglas)?,
    };
    hallazgos.sort_by(|a, b| a.ruta.cmp(&b.ruta).then_with(|| a.sitio.cmp(&b.sitio)));
    Ok(hallazgos)
}

/// Reglas genéricas + términos privados del área, para escanear texto suelto (el diff de `close`).
pub fn reglas_para(config: &Option<PathBuf>) -> anyhow::Result<Vec<reglas::Regla>> {
    rules(config)
}

/// Reglas genéricas + términos privados del área.
fn rules(config: &Option<PathBuf>) -> anyhow::Result<Vec<reglas::Regla>> {
    let mut todas = reglas::genericas()?;
    let ruta = config.clone().unwrap_or_else(privada_por_defecto);
    for termino in toml_simple::terminos(&ruta)? {
        todas.push(reglas::termino(&termino)?);
    }
    Ok(todas)
}

/// `~/.config/sentinela/privacidad.local.toml`.
pub fn privada_por_defecto() -> PathBuf {
    if let Some(ruta) = std::env::var_os("SENTINELA_PRIVACIDAD") { return PathBuf::from(ruta); }
    let casa = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))
        .map_or_else(|| PathBuf::from("."), PathBuf::from);
    casa.join(".config").join("sentinela").join("privacidad.local.toml")
}

/// `true` si `raiz` es un repo git (con árbol o desnudo, como un mirror).
fn es_repo_git(raiz: &Path) -> bool {
    Command::new("git").args(["-C", &raiz.display().to_string(), "rev-parse", "--git-dir"])
        .output().is_ok_and(|s| s.status.success())
}

/// Salida de git como lista de rutas (`-z`), sin los vacíos.
fn git_zonas(raiz: &Path, args: &[&str]) -> anyhow::Result<Vec<String>> {
    let salida = Command::new("git")
        .arg("-C").arg(raiz).args(args)
        .output()
        .map_err(|e| anyhow::anyhow!("no se pudo abrir git: {e}"))?;
    if !salida.status.success() {
        anyhow::bail!("git {}: {}", args.join(" "), String::from_utf8_lossy(&salida.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&salida.stdout).split('\0').filter(|s| !s.is_empty()).map(str::to_owned).collect())
}

/// Archivos del árbol: los rastreados o solo los preparados para el commit.
fn arbol(raiz: &Path, modo: Modo, reglas: &[reglas::Regla]) -> anyhow::Result<Vec<Hallazgo>> {
    let ficheros = match modo {
        Modo::Todo => git_zonas(raiz, &["ls-files", "-z"])?,
        // `AM`: añadidos y modificados; un borrado no tiene contenido que revisar.
        _ => git_zonas(raiz, &["diff", "--cached", "--name-only", "-z", "--diff-filter=AM"])?,
    };
    let mut hallazgos = Vec::new();
    for rel in ficheros {
        if reglas::RUTAS_EXCLUIDAS.contains(&rel.as_str()) || rel.ends_with("privacidad.local.toml") {
            continue;
        }
        let Ok(bytes) = std::fs::read(crate::ruta::dentro(raiz, &rel)) else { continue; }; // borrado en el índice
        // Un binario no es un texto: no se escanea (sería ruido y podría no ser UTF-8).
        if bytes.contains(&0) { continue; }
        hallazgos.extend(reglas::hallazgos_en_texto(&String::from_utf8_lossy(&bytes), &rel, reglas));
    }
    Ok(hallazgos)
}

/// Líneas añadidas de todo el historial (`--all`), con el commit donde aparecieron.
fn historial(raiz: &Path, reglas: &[reglas::Regla]) -> anyhow::Result<Vec<Hallazgo>> {
    let salida = Command::new("git")
        .arg("-C").arg(raiz)
        .args(["log", "--all", "-p", "-U0", "--no-color", "--format=@@COMMIT %h", "--", "."])
        .output()
        .map_err(|e| anyhow::anyhow!("no se pudo abrir git: {e}"))?;
    if !salida.status.success() {
        anyhow::bail!("git log: {}", String::from_utf8_lossy(&salida.stderr).trim());
    }
    let mut hallazgos = Vec::new();
    let (mut commit, mut ruta) = (String::new(), String::new());
    for linea in String::from_utf8_lossy(&salida.stdout).lines() {
        if let Some(resto) = linea.strip_prefix("@@COMMIT ") { commit = resto.trim().to_owned(); continue; }
        if let Some(resto) = linea.strip_prefix("+++ b/") { ruta = resto.to_owned(); continue; }
        let Some(contenido) = linea.strip_prefix('+') else { continue; };
        if linea.starts_with("+++") || reglas::RUTAS_EXCLUIDAS.contains(&ruta.as_str()) { continue; }
        for mut h in reglas::hallazgos_en_texto(contenido, &ruta, reglas) {
            h.sitio = format!("commit {commit}"); // en el historial no hay número de línea del árbol
            hallazgos.push(h);
        }
    }
    Ok(hallazgos)
}
