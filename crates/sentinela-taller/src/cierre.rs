/*! `sentinela close`: el cierre de una tarea con contrato de sello.

[por que un contrato y no una lista de deseos] Cerrar una tarea con el árbol sucio o con la tarea
todavía en el roadmap es lo que deja el taller mintiendo al día siguiente. Se comprueba aquí, en
un solo sitio, y no en la cabeza del agente.

[por que los docs no piden sello] Un `.md` no lo analiza ninguna herramienta: pedir sello sería
pedir un compilador para editar texto. Solo el código exige sello vigente del nivel que pide el
clasificador, y la huella del sello incluye el contenido actual, así que un cambio posterior al
sello lo invalida solo. */

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};
use sentinela_alcance::{cache, clasificador, nivel::Nivel, plan, stack::Stack, huella::Huella};

pub struct Opciones<'a> {
    /// Id del proyecto; sin él se usa el nombre de la carpeta.
    pub id: Option<&'a str>,
    /// Id de la tarea del plan, tal cual aparece en `roadmap.md`.
    pub tarea: &'a str,
    /// Carpeta desde la que se cierra; se sube a la raíz del repositorio.
    pub raiz: PathBuf,
}

/// Códigos: `0` cerrado, `1` el contrato no se cumple, `2` no se pudo comprobar.
pub fn ejecutar(op: &Opciones) -> i32 {
    match cerrar(op) {
        Ok(mensaje) => {
            println!("{mensaje}");
            0
        }
        Err(e) => {
            eprintln!("sentinela: {e}");
            if e.downcast_ref::<NoSePudo>().is_some() { 2 } else { 1 }
        }
    }
}

/// Marca un error de entorno (no de contrato): se traduce a `2`.
#[derive(Debug)]
struct NoSePudo;
impl std::fmt::Display for NoSePudo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "no se pudo comprobar") }
}
impl std::error::Error for NoSePudo {}

fn cerrar(op: &Opciones) -> Result<String> {
    let version = env!("CARGO_PKG_VERSION");
    let raiz = raiz_git(&op.raiz).ok_or(NoSePudo)?;
    let proyecto = op.id.map(str::to_owned).unwrap_or_else(|| nombre(&raiz));

    let sucio = git(&raiz, &["status", "--porcelain"]).ok_or(NoSePudo)?;
    if !sucio.trim().is_empty() {
        bail!("árbol sucio: comitea o descarta antes de cerrar:\n{}", sucio.trim_end());
    }

    if let Some(doc) = doc_con_tarea(&raiz, op.tarea) {
        bail!("la tarea {} sigue en {}: quítala al cerrar", op.tarea, doc);
    }

    let base = rama_base(&raiz).ok_or(NoSePudo)?;
    let diff = git(&raiz, &["diff", "--name-only", &format!("{base}...HEAD")]).ok_or(NoSePudo)?;
    let rutas: Vec<String> = diff.lines().filter(|l| !l.trim().is_empty()).map(str::to_owned).collect();
    if rutas.is_empty() {
        bail!("no hay cambios respecto de {base}: no hay nada que cerrar");
    }

    let stack = Stack::detectar(&raiz);
    let nivel = clasificador::clasificar(&rutas, &stack, false);
    if nivel == Nivel::Docs {
        return Ok(format!("OK (close {proyecto}: {} archivos de documentación, sin sello)", rutas.len()));
    }

    // La huella se recalcula aquí: si el código cambió después del sello, no coincide y no cubre.
    let huella = Huella::calcular(&raiz, version).context("no se pudo calcular la huella")?;
    let sello = cache::leer(&proyecto, &huella.valor);
    let plan = plan::calcular(&raiz, &proyecto, version, false, Some(nivel))
        .context("no se pudo calcular el plan")?;
    let Some(sello) = sello else {
        bail!(
            "sin sello para el estado actual ({} {}): corre `sentinela check` y `sentinela test`",
            nivel.etiqueta(),
            huella.corta()
        );
    };
    if !plan.cache_hit() {
        bail!("sello incompleto ({}): faltan {}; corre `sentinela check` y `sentinela test`",
            huella.corta(), plan.resumen());
    }
    let cubre_todo = nivel.etapas_analisis().iter().chain(nivel.etapas_prueba(&stack))
        .all(|e| sello.cubre(*e, version));
    if !cubre_todo {
        bail!("el sello {} no cubre el nivel {}; vuelve a correr check y test", huella.corta(), nivel.etiqueta());
    }

    Ok(format!(
        "OK (close {proyecto}: {} archivos, {} {}, sello {} de {})",
        rutas.len(), nivel.etiqueta(), huella.corta(), sello.commit.chars().take(8).collect::<String>(), sello.registrado
    ))
}

/// Documento (roadmap) que todavía menciona la tarea. `None` si ya no está en ninguno.
fn doc_con_tarea(raiz: &Path, tarea: &str) -> Option<String> {
    for doc in ["roadmap.md", "ROADMAP.md", "Agente/roadmap.md"] {
        let ruta = crate::ruta::dentro(raiz, doc);
        if let Ok(texto) = std::fs::read_to_string(&ruta) {
            if texto.contains(tarea) { return Some(doc.to_owned()); }
        }
    }
    None
}

fn nombre(raiz: &Path) -> String {
    raiz.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "proyecto".to_owned())
}

/// Raíz del repositorio desde cualquier subcarpeta.
fn raiz_git(desde: &Path) -> Option<PathBuf> {
    let salida = Command::new("git").arg("-C").arg(desde).args(["rev-parse", "--show-toplevel"])
        .output().ok()?;
    if !salida.status.success() { return None; }
    let texto = String::from_utf8(salida.stdout).ok()?;
    let ruta = PathBuf::from(texto.trim());
    ruta.is_dir().then_some(ruta)
}

/// Rama principal: `main`, `master` o la que declare el remoto.
fn rama_base(raiz: &Path) -> Option<String> {
    for candidata in ["main", "master"] {
        let existe = Command::new("git").arg("-C").arg(raiz)
            .args(["rev-parse", "--verify", "--quiet", &format!("refs/heads/{candidata}")])
            .output().ok()?;
        if existe.status.success() { return Some(candidata.to_owned()); }
    }
    let remoto = git(raiz, &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"])?;
    remoto.trim().rsplit('/').next().map(str::to_owned)
}

fn git(raiz: &Path, args: &[&str]) -> Option<String> {
    let salida = Command::new("git").arg("-C").arg(raiz).args(args).output().ok()?;
    if !salida.status.success() { return None; }
    String::from_utf8(salida.stdout).ok()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn solo_codigo_exige_sello() {
        let pila = Stack { rust: true, front: false, ..Stack::default() };
        assert_eq!(clasificador::clasificar(&["README.md".into()], &pila, false), Nivel::Docs);
        assert_ne!(clasificador::clasificar(&["src/lib.rs".into()], &pila, false), Nivel::Docs);
    }

    #[test]
    fn una_tarea_quitada_del_roadmap_no_se_encuentra() {
        let dir = std::env::temp_dir().join(format!("sentinela-close-{}", std::process::id()));
        if std::fs::create_dir_all(&dir).is_err() || std::fs::write(dir.join("roadmap.md"), "- [x] `S9`\n").is_err() {
            return; // sin disco no hay nada que comprobar; el resto de la suite ya lo cubre
        }
        assert!(doc_con_tarea(&dir, "S9").is_some());
        assert!(doc_con_tarea(&dir, "S7").is_none());
        std::fs::remove_dir_all(&dir).ok();
    }
}
