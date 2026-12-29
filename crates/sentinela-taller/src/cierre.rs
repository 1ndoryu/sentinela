/*! `sentinela close`: el cierre de una tarea con contrato de sello.

[por que un contrato y no una lista de deseos] Cerrar una tarea con el árbol sucio o con la tarea
todavía en el roadmap es lo que deja el taller mintiendo al día siguiente. Se comprueba aquí, en
un solo sitio, y no en la cabeza del agente.

[por que los docs no piden sello] Un `.md` no lo analiza ninguna herramienta: pedir sello sería
pedir un compilador para editar texto. Solo el código exige sello vigente del nivel que pide el
clasificador, y la huella del sello incluye el contenido actual, así que un cambio posterior al
sello lo invalida solo.

[por que también se miran privacidad, ramas y procesos] Un cierre limpio de árbol puede dejar
datos personales en el índice, una rama a medias o un build propio comiendo el taller. Los tres son
parte de «la tarea está terminada», no del análisis de código. */

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use anyhow::{bail, Context, Result};
use sentinela_alcance::{cache, clasificador, nivel::Nivel, plan, stack::Stack, huella::Huella};

use crate::privacidad;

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
    let (docs_sucias, codigo_sucio) = sentinela_base::salud::wip::separar(&sucio);
    if !codigo_sucio.is_empty() {
        bail!("árbol sucio: comitea o descarta antes de cerrar:\n{}", sucio.trim_end());
    }
    let aviso_docs = if docs_sucias.is_empty() {
        String::new()
    } else {
        format!("; aviso: WIP de docs/roadmap sin comitear ({})", docs_sucias.join(", "))
    };

    if let Some(doc) = doc_con_tarea(&raiz, op.tarea) {
        bail!("la tarea {} sigue en {}: quítala al cerrar", op.tarea, doc);
    }

    let base = rama_base(&raiz).ok_or(NoSePudo)?;

    // Diff de la tarea. Contra `base...HEAD` mientras haya commits propios; si la rama ya está
    // en la base (todo pusheado o `main` directo), el último commit (`HEAD~1..HEAD`) es lo que
    // se está cerrando. Sin esto, cerrar sobre `main` tras comitear respondía «nada que cerrar».
    let rango = rango_de_tarea(&raiz, &base).ok_or(NoSePudo)?;

    // Privacidad de lo que este cierre mete en el repo: se miran las líneas **añadidas** por el
    // diff, no el índice (el contrato exige árbol limpio, así que el índice está vacío siempre).
    // Un token nuevo en el diff ya está comiteado: se avisa aquí, antes de cerrar la tarea.
    let añadidas: String = git(&raiz, &["diff", &rango])
        .unwrap_or_default()
        .lines()
        .filter(|l| l.starts_with('+') && !l.starts_with("+++"))
        .map(|l| format!("{}\n", l.trim_start_matches('+')))
        .collect();
    let secretos = privacidad::revisar_texto(&añadidas, &rango, &None)
        .context("no se pudo revisar privacidad")?;
    if !secretos.is_empty() {
        let detalle: Vec<String> = secretos.iter().map(privacidad::Hallazgo::como_texto).collect();
        bail!("privacidad: {} hallazgo(s) en el diff:\n{}", detalle.len(), detalle.join("\n"));
    }


    // Un proceso propio vivo (build, servidor) sobre el mismo proyecto: cerrar mientras compila
    // deja el árbol a medias para el siguiente agente.
    match crate::bloqueo::tomar(&proyecto, Duration::ZERO) {
        Ok(bloqueo) => bloqueo.soltar(),
        Err(e) => bail!("hay un proceso propio corriendo: {e}"),
    }

    let actual = git(&raiz, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default();
    let sueltas = ramas_sueltas(
        &git(&raiz, &["branch", "--no-merged", &base, "--format=%(refname:short)"]).unwrap_or_default(),
        actual.trim(),
    );
    if !sueltas.is_empty() {
        bail!("ramas sin integrar en {base}: {}; intégralas o bórralas antes de cerrar", sueltas.join(", "));
    }

    let diff = git(&raiz, &["diff", "--name-only", &rango]).ok_or(NoSePudo)?;
    let rutas: Vec<String> = diff.lines().filter(|l| !l.trim().is_empty()).map(str::to_owned).collect();
    // SG-122: las marcas legacy nuevas no entran; la via es sentinela-ok con motivo auditado.
    let legacy = marcas_legacy_nuevas(&raiz, &rango, &rutas);
    if !legacy.is_empty() {
        bail!("marcas legacy nuevas en el diff ({}): usa sentinela-ok con motivo de 15+ caracteres:\n{}",
            legacy.len(), legacy.iter().take(5).cloned().collect::<Vec<_>>().join("\n"));
    }
    // Protocolo bloqueante solo sobre lo tocado (SG-13/SG-14): lo heredado sin tocar se lista
    // en problemas pero no para este cierre. Git sucio y ramas ya salieron arriba.
    let bloquean = asuntos_que_bloquean(&crate::diagnostico::revisar(&raiz), &rutas);
    if !bloquean.is_empty() {
        let detalle: Vec<String> = bloquean.iter().map(|(c, d)| format!("[{c}] {d}")).collect();
        bail!("problemas de protocolo en lo tocado ({}):\n{}", bloquean.len(), detalle.join("\n"));
    }
    if rutas.is_empty() {
        bail!("no hay cambios respecto de {base}: no hay nada que cerrar");
    }
    let supresiones = supresiones_nuevas(
        &git(&raiz, &["diff", &rango, "--", "sentinela.toml"]).unwrap_or_default(),
    );
    // Exclusiones propias añadidas en la tarea: el cierre las enseña para que no pasen calladas.
    let exclusiones = exclusiones_nuevas(
        &rutas,
        &git(&raiz, &["diff", &rango, "--", ":(glob)**/.sentinelaignore"]).unwrap_or_default(),
    );
    // SG-129b: supresiones en codigo nuevas del diff (sentinela-ok / #[allow]): se ensenan en el resumen.
    let cod_sup = supresiones_codigo_nuevas(&raiz, &rango, &rutas);

    let stack = Stack::detectar(&raiz);
    let nivel = resolver_nivel_cierre(&raiz, &proyecto, &rutas, &rango, &stack, version);
    let resumen_base = if nivel == Nivel::Docs || nivel == Nivel::Scripts {
        let tipo = if nivel == Nivel::Docs { "documentación" } else { "scripts" };
        format!("OK (close {proyecto}: {} archivos de {tipo}, sin sello)", rutas.len())
    } else {
        resumen_con_sello(&raiz, &proyecto, &rutas, nivel, &stack, version)?
    };

    let resumen_base = format!("{resumen_base}{aviso_docs}");
    Ok(anadir_auditoria(resumen_base, &supresiones, &exclusiones, &cod_sup))
}

/// Verifica el sello vigente del nivel y arma el resumen del cierre con código.
fn resumen_con_sello(raiz: &Path, proyecto: &str, rutas: &[String], nivel: Nivel, stack: &Stack, version: &str) -> Result<String> {
    // La huella se recalcula aquí: si el código cambió después del sello, no coincide y no cubre.
    let huella = Huella::calcular(raiz, version).context("no se pudo calcular la huella")?;
    let sello = cache::leer(proyecto, &huella.valor);
    let plan = plan::calcular(raiz, proyecto, version, false, Some(nivel))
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
    let cubre_todo = nivel.etapas_analisis().iter().chain(nivel.etapas_prueba(stack))
        .all(|e| sello.cubre(*e, version));
    if !cubre_todo {
        bail!("el sello {} no cubre el nivel {}; vuelve a correr check y test", huella.corta(), nivel.etiqueta());
    }
    Ok(format!(
        "OK (close {proyecto}: {} archivos, {} {}, sello {} de {})",
        rutas.len(), nivel.etiqueta(), huella.corta(),
        sello.commit.chars().take(8).collect::<String>(), sello.registrado
    ))
}

/// SG-129b: anade al resumen del close la auditoria de supresiones/exclusiones nuevas.
fn anadir_auditoria(resumen: String, supresiones: &[String], exclusiones: &[String], cod_sup: &[String]) -> String {
    let mut salida = resumen;
    if !supresiones.is_empty() {
        salida = format!("{salida}; supresiones nuevas: {}", supresiones.join(", "));
    }
    if !exclusiones.is_empty() {
        salida = format!("{salida}; exclusiones nuevas: {}", exclusiones.join(", "));
    }
    if !cod_sup.is_empty() {
        salida = format!("{salida}; supresiones en codigo nuevas ({}): {}", cod_sup.len(),
            cod_sup.iter().take(5).cloned().collect::<Vec<_>>().join(" | "));
    }
    salida
}

/// Determina el nivel requerido al cerrar, evitando exigir `Completo` si el commit de docs ya
/// hereda un sello vigente para la huella de código (SG-3/SG-21/A1.4).
fn resolver_nivel_cierre(raiz: &Path, proyecto: &str, rutas: &[String], rango: &str, stack: &Stack, version: &str) -> Nivel {
    let nivel = clasificador::clasificar(rutas, stack, false);
    if nivel != Nivel::Docs || rango != "HEAD~1..HEAD" {
        return nivel;
    }
    let sello_ok = Huella::calcular(raiz, version).ok()
        .and_then(|h| cache::leer(proyecto, &h.valor))
        .filter(|s| s.nivel != Nivel::Docs && s.basta_para(s.nivel, stack, version));
    if let Some(s) = sello_ok {
        return s.nivel;
    }
    let reciente = clasificador::clasificar(&rutas_recientes(raiz, 10), stack, false);
    if reciente != Nivel::Docs { reciente } else { nivel }
}

/// Asuntos de problemas que bloquean este cierre (SG-13/SG-210a): los documentos vivos del
/// protocolo se evalúan siempre en disco (aunque `Agente/` y `roadmap.md` estén ignorados y no
/// salgan en el diff); el resto solo si su archivo está en el diff. La categoría git no entra:
/// sucio y ramas ya pararon arriba.
fn asuntos_que_bloquean(asuntos: &[(String, String)], rutas: &[String]) -> Vec<(String, String)> {
    asuntos.iter().filter(|(categoria, detalle)| match categoria.as_str() {
        "roadmap" => detalle.contains("falta roadmap") || detalle.contains("caracteres (tope") || detalle.contains("tarea cerrada") || rutas.iter().any(|r| r == "roadmap.md"),
        "planes" => detalle.contains("plan terminado sin archivar:") || detalle.contains("plan sin checklist:") || rutas.iter().any(|r| !r.is_empty() && detalle.contains(r.as_str())),
        "md-largo" => es_doc_protocolo(detalle) || rutas.iter().any(|r| !r.is_empty() && detalle.contains(r.as_str())),
        "bucle-hito" | "bucle-monocultivo" | "bucle-pendientes" => true,
        "carpeta-agente" => rutas.iter().any(|r| r == "Agente" || r.starts_with("Agente/") || r == "roadmap.md"),
        "excepciones" => rutas.iter().any(|r| r == "sentinela.toml"),
        "rust" => rutas.iter().any(|r| r.starts_with("target/")),
        _ => false,
    }).cloned().collect()
}

/// ¿El detalle de `md-largo` es de un documento vivo del protocolo (bitácora o plan activo)?
fn es_doc_protocolo(detalle: &str) -> bool {
    let ruta = detalle.split(':').next().unwrap_or("").trim();
    !ruta.contains("/completados/") && (ruta.starts_with("Agente/documentacion/bucle-") || ruta.starts_with("Agente/planes/"))
}

/// Archivos `.sentinelaignore` tocados y sus reglas añadidas; sin tocar ninguno, vacío.
fn exclusiones_nuevas(rutas: &[String], diff: &str) -> Vec<String> {
    let archivos: Vec<&String> = rutas
        .iter()
        .filter(|r| r.rsplit('/').next() == Some(".sentinelaignore"))
        .collect();
    if archivos.is_empty() { return Vec::new(); }
    let reglas: Vec<String> = diff.lines()
        .filter(|l| l.starts_with('+') && !l.starts_with("+++"))
        .map(|l| l.trim_start_matches('+').trim().to_owned())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    if reglas.is_empty() {
        return archivos.into_iter().cloned().collect();
    }
    reglas
}

/// Líneas añadidas al `sentinela.toml` en el diff: la lista auditable de lo que se silenció.
/// SG-122: lineas nuevas con marcas legacy (disable de la era glory-sentinel/varsense) en comentarios.
/// Exenta la maquinaria de supresiones, donde esas cadenas son el mecanismo y sus pruebas.
/// SG-129b: la maquinaria de supresiones nombra las marcas sin usarlas; exenta de la auditoria.
const EXENTOS_SUPRESION: &[&str] = &["apoyo.rs", "excepciones.rs", "cierre.rs", "hook.rs", "supresion_sin_justificacion.rs"];

fn marcas_legacy_nuevas(raiz: &Path, rango: &str, rutas: &[String]) -> Vec<String> {
    let mut salida = Vec::new();
    for ruta in rutas {
        if EXENTOS_SUPRESION.iter().any(|e| ruta.ends_with(e)) { continue; }
        let diff = git(raiz, &["diff", rango, "--", ruta]).unwrap_or_default();
        for linea in diff.lines().filter(|l| l.starts_with('+') && !l.starts_with("+++")) {
            let texto = linea.trim_start_matches('+').trim_start();
            let es_comentario = texto.starts_with("//") || texto.starts_with('*') || texto.starts_with("/*") || texto.starts_with('#');
            if es_comentario && (texto.contains("sentinel-disable") || texto.contains("varsense-disable")) {
                salida.push(format!("{ruta}: {}", texto.chars().take(100).collect::<String>()));
            }
        }
    }
    salida
}

/// SG-129b: lineas anadidas con supresion en codigo (sentinela-ok nuevo o #[allow(...)]).
/// Se reportan en el resumen del close: callar una regla debe verse, no pasar callado.
fn supresiones_codigo_nuevas(raiz: &Path, rango: &str, rutas: &[String]) -> Vec<String> {
    let mut salida = Vec::new();
    for ruta in rutas {
        if EXENTOS_SUPRESION.iter().any(|e| ruta.ends_with(e)) { continue; }
        let diff = git(raiz, &["diff", rango, "--", ruta]).unwrap_or_default();
        for linea in diff.lines().filter(|l| l.starts_with('+') && !l.starts_with("+++")) {
            let texto = linea.trim_start_matches('+').trim_start();
            if es_supresion_codigo(texto) {
                salida.push(format!("{ruta}: {}", texto.chars().take(100).collect::<String>()));
            }
        }
    }
    salida
}

/// ¿La linea anadida lleva una supresion en codigo que el close debe ensenar?
fn es_supresion_codigo(texto: &str) -> bool {
    texto.contains("sentinela-ok(") || texto.contains("#[allow(") || texto.contains("#![allow(")
}

fn supresiones_nuevas(diff: &str) -> Vec<String> {
    diff.lines()
        .filter(|l| l.starts_with('+') && !l.starts_with("+++"))
        .map(|l| l.trim_start_matches('+').trim().to_owned())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect()
}

/// Ramas que no están integradas en la base, sin contar la actual ni las de respaldo.
fn ramas_sueltas(salida: &str, actual: &str) -> Vec<String> {
    salida.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && *l != actual.trim() && !l.starts_with("rescate/"))
        .map(str::to_owned)
        .collect()
}

/// Documento (roadmap) que todavía menciona la tarea. `None` si ya no está en ninguno.
/// Id de la tarea de una línea de checklist del roadmap (`- [ ] `ID` — ...`, con o sin énfasis).
/// [por que no basta buscar la subcadena en todo el texto] El roadmap nombra tareas en prosa y tiene ids
/// que empiezan por otro (`RD-H6` y `RD-H6.6D`): con `contains` la tarea corta nunca se podía cerrar.
fn tarea_en_linea(linea: &str) -> Option<&str> {
    let l = linea.trim_start();
    let resto = l.strip_prefix("- [").or_else(|| l.strip_prefix("* ["))?;
    let resto = resto[resto.find(']')? + 1..].trim_start();
    let resto = resto.strip_prefix("**").map_or(resto, str::trim_start);
    if let Some(t) = resto.strip_prefix('`') {
        return t.split_once('`').map(|(id, _)| id.trim());
    }
    resto.split_whitespace().next().map(|t| t.trim_matches(|c: char| !c.is_alphanumeric() && c != '-' && c != '_'))
}

/// Si `tarea` sigue como tarea en un roadmap (línea de checklist con ese id exacto).
fn doc_con_tarea(raiz: &Path, tarea: &str) -> Option<String> {
    for doc in ["roadmap.md", "ROADMAP.md", "Agente/roadmap.md"] {
        let ruta = crate::ruta::dentro(raiz, doc);
        if let Ok(texto) = std::fs::read_to_string(&ruta) {
            if texto.lines().any(|l| tarea_en_linea(l) == Some(tarea)) { return Some(doc.to_owned()); }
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

/// Rutas tocadas por los ultimos `n` commits (para el nivel cuando el ultimo es docs, SG-3).
fn rutas_recientes(raiz: &Path, n: usize) -> Vec<String> {
    let salida = git(raiz, &["log", "--name-only", "--format=", &format!("-{n}"), "HEAD"]).unwrap_or_default();
    let mut rutas: Vec<String> = salida.lines().map(str::trim).filter(|l| !l.is_empty()).map(str::to_owned).collect();
    rutas.sort();
    rutas.dedup();
    rutas
}

/// Diff de la tarea: `base...HEAD` si la rama tiene commits propios; si no (ya está en la
/// base), `HEAD~1..HEAD`. `None` solo si no hay ni commits ni padre que mirar.
fn rango_de_tarea(raiz: &Path, base: &str) -> Option<String> {
    let contra_base = format!("{base}...HEAD");
    let propio = git(raiz, &["diff", "--name-only", &contra_base]).unwrap_or_default();
    if !propio.trim().is_empty() { return Some(contra_base); }
    if git(raiz, &["rev-parse", "--verify", "--quiet", "HEAD~1"]).is_some() {
        return Some("HEAD~1..HEAD".to_owned());
    }
    Some(contra_base)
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
    fn solo_bloquea_lo_tocado() {
        let asuntos = vec![
            ("roadmap".to_owned(), "sección fuera del protocolo: «Historial»".to_owned()),
            ("planes".to_owned(), "plan sin actualizar hace 9 días: Agente/planes/plan-x.md (revisar)".to_owned()),
            ("md-largo".to_owned(), "doc.md: 18001 caracteres (tope 18000)".to_owned()),
            ("git".to_owned(), "3 archivos sin commitear".to_owned()),
        ];
        assert!(asuntos_que_bloquean(&asuntos, &["src/main.rs".to_owned()]).is_empty(), "heredado sin tocar no bloquea");
        assert_eq!(asuntos_que_bloquean(&asuntos, &["roadmap.md".to_owned()]).len(), 1);
        assert_eq!(asuntos_que_bloquean(&asuntos, &["Agente/planes/plan-x.md".to_owned()]).len(), 1);
        assert_eq!(asuntos_que_bloquean(&asuntos, &["doc.md".to_owned(), "roadmap.md".to_owned()]).len(), 2);
        let sin_roadmap = vec![("roadmap".to_owned(), "falta roadmap.md".to_owned())];
        assert_eq!(asuntos_que_bloquean(&sin_roadmap, &["src/main.rs".to_owned()]).len(), 1, "sin roadmap bloquea siempre");
    }

    #[test]
    fn sg210a_documentos_vivos_bloquean_aunque_esten_ignorados() {
        let asuntos = vec![
            ("roadmap".to_owned(), "14001 caracteres (tope 14000); compacta".to_owned()),
            ("roadmap".to_owned(), "tarea cerrada `[x]` dejada en roadmap.md: muévela a Agente/completados/".to_owned()),
            ("planes".to_owned(), "plan terminado sin archivar: Agente/planes/plan-x.md (muévelo a Agente/planes/completados/)".to_owned()),
            ("planes".to_owned(), "plan sin checklist: Agente/planes/plan-y.md".to_owned()),
            ("md-largo".to_owned(), "Agente/documentacion/bucle-x-2026-12-25.md: 18001 caracteres (tope 18000); compacta".to_owned()),
            ("md-largo".to_owned(), "Agente/planes/plan-z.md: 19000 caracteres (tope 18000); compacta".to_owned()),
            ("md-largo".to_owned(), "Agente/documentacion/auditorias/vieja.md: 50000 caracteres (tope 18000); compacta".to_owned()),
            ("md-largo".to_owned(), "Agente/planes/completados/plan-viejo.md: 50000 caracteres (tope 18000); compacta".to_owned()),
        ];
        let bloquean = asuntos_que_bloquean(&asuntos, &["src/main.rs".to_owned()]);
        assert_eq!(bloquean.len(), 6, "{bloquean:?}");
        assert!(bloquean.iter().all(|(_, d)| !d.contains("vieja.md") && !d.contains("plan-viejo.md")), "{bloquean:?}");
        let con_auditoria = asuntos_que_bloquean(&asuntos, &["Agente/documentacion/auditorias/vieja.md".to_owned()]);
        assert!(con_auditoria.iter().any(|(_, d)| d.contains("vieja.md")), "la auditoría solo bloquea si se toca: {con_auditoria:?}");
    }

    #[test]
    fn sg210b_bucle_bloquea_siempre_el_cierre() {
        let asuntos = vec![
            ("bucle-hito".to_owned(), "8 vueltas sin Hito de Contraste (tope 8) en Agente/documentacion/bucle-x.md: ejecuta el hito antes de abrir otra vuelta".to_owned()),
            ("bucle-monocultivo".to_owned(), "3 vueltas seguidas en el eje `guardia-y-anti-slop` (máx. 2): cambia de eje en la próxima vuelta (Agente/documentacion/bucle-x.md)".to_owned()),
            ("bucle-pendientes".to_owned(), "SG-210 sin citar en las últimas 3 vueltas cerradas de Agente/documentacion/bucle-x.md; cita o cierra uno en la próxima vuelta".to_owned()),
        ];
        let bloquean = asuntos_que_bloquean(&asuntos, &["src/main.rs".to_owned()]);
        assert_eq!(bloquean.len(), 3, "{bloquean:?}");
    }

    #[test]
    fn sg193_carpeta_agente_bloquea_solo_si_el_diff_la_toca() {
        let asuntos = vec![("carpeta-agente".to_owned(), "Agente/: 3 archivos rastreados; saca `Agente/` del repo".to_owned())];
        assert!(asuntos_que_bloquean(&asuntos, &["src/main.rs".to_owned()]).is_empty());
        assert_eq!(asuntos_que_bloquean(&asuntos, &["Agente/x.md".to_owned()]).len(), 1);
        assert_eq!(asuntos_que_bloquean(&asuntos, &["Agente".to_owned()]).len(), 1);
        assert_eq!(asuntos_que_bloquean(&asuntos, &["roadmap.md".to_owned()]).len(), 1);
    }

    #[test]
    fn sg180_git_docs_no_bloquea_el_cierre() {
        let asuntos = vec![
            ("git-docs".to_owned(), "1 archivos de docs/roadmap sin comitear (no bloquea el cierre)".to_owned()),
            ("git".to_owned(), "1 archivos de código sin comitear (WIP real)".to_owned()),
        ];
        assert!(asuntos_que_bloquean(&asuntos, &["roadmap.md".to_owned()]).is_empty());
    }

    #[test]
    fn solo_codigo_exige_sello() {
        let pila = Stack { rust: true, front: false, ..Stack::default() };
        assert_eq!(clasificador::clasificar(&["README.md".into()], &pila, false), Nivel::Docs);
        assert_ne!(clasificador::clasificar(&["src/lib.rs".into()], &pila, false), Nivel::Docs);
    }

    #[test]
    fn sg185_un_script_de_herramientas_no_exige_sello() {
        let pila = Stack { rust: true, front: true, ..Stack::default() };
        assert_eq!(clasificador::clasificar(&["scripts/ml/correr_bench.py".into()], &pila, false), Nivel::Scripts);
        assert!(Nivel::Scripts.etapas_analisis().is_empty());
        assert!(Nivel::Scripts.etapas_prueba(&pila).is_empty());
    }

    #[test]
    fn las_supresiones_nuevas_salen_del_diff() {
        let diff = "--- a/sentinela.toml\n+++ b/sentinela.toml\n@@ -1,2 +1,3 @@\n [reglas]\n+# regla larga\n+funcion-larga = \"src/viejo.rs\"\n";
        assert_eq!(supresiones_nuevas(diff), vec!["funcion-larga = \"src/viejo.rs\"".to_owned()]);
        assert!(supresiones_nuevas("--- a/sentinela.toml\n+++ b/sentinela.toml\n").is_empty());
    }

    #[test]
    fn las_exclusiones_nuevas_salen_del_diff() {
        let rutas = vec!["src/a.rs".to_owned(), ".archivado/.sentinelaignore".to_owned()];
        let diff = "+++ b/.archivado/.sentinelaignore\n+\n+# viejo\n+";
        assert_eq!(exclusiones_nuevas(&rutas, diff), vec![".archivado/.sentinelaignore".to_owned()]);
        let diff = "+++ b/.archivado/.sentinelaignore\n+*.rs\n+# viejo\n";
        assert_eq!(exclusiones_nuevas(&rutas, diff), vec!["*.rs".to_owned()]);
        assert!(exclusiones_nuevas(&["src/a.rs".to_owned()], diff).is_empty());
    }

    /// SG-129b: sentinela-ok y #[allow(...)] nuevos se reconocen; el codigo normal no.
    #[test]
    fn sg129b_supresion_en_codigo_se_reconoce() {
        assert!(es_supresion_codigo("x(); // sentinela-ok(sql-interpolado): motivo largo suficiente"));
        assert!(es_supresion_codigo("#[allow(dead_code)]"));
        assert!(es_supresion_codigo("#![allow(clippy::all)]"));
        assert!(!es_supresion_codigo("let x = permitir();"));
        assert!(!es_supresion_codigo("// el allow de arriba es viejo"));
    }

    #[test]
    fn una_rama_suelta_se_detecta_salvo_la_actual() {
        assert_eq!(ramas_sueltas("main\nfeature/x\n", "main"), vec!["feature/x".to_owned()]);
        assert!(ramas_sueltas("main\n", "main").is_empty());
        assert!(ramas_sueltas("rescate/algo\n", "main").is_empty());
    }

    #[test]
    fn el_rango_cae_al_ultimo_commit_si_la_rama_ya_esta_en_la_base() {
        // Repo temporal: un commit en `main` ya está en la base; el diff de la tarea debe ser
        // `HEAD~1..HEAD`, no vacío (cerrar sobre main tras comitear fallaba con «nada que cerrar»).
        let dir = std::env::temp_dir().join(format!("sentinela-rango-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        if std::fs::create_dir_all(&dir).is_err() { return; }
        let git = |args: &[&str]| Command::new("git").arg("-C").arg(&dir).args(args).output();
        if git(&["init", "-q", "-b", "main"]).is_err()
            || std::fs::write(dir.join("a.md"), "uno
").is_err()
            || git(&["add", "a.md"]).is_err()
            || git(&["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "-m", "uno"]).is_err()
        {
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        // Un solo commit: no hay HEAD~1; lo que pide es un rango, no un fallo.
        assert_eq!(rango_de_tarea(&dir, "main").as_deref(), Some("main...HEAD"));
        let _ = std::fs::write(dir.join("a.md"), "dos
");
        let _ = git(&["add", "a.md"]);
        let _ = git(&["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "-m", "dos"]);
        assert_eq!(rango_de_tarea(&dir, "main").as_deref(), Some("HEAD~1..HEAD"));
        let _ = std::fs::remove_dir_all(&dir);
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

    #[test]
    fn cerrar_una_tarea_no_se_bloquea_por_prefijo_ni_por_prosa() {
        let dir = std::env::temp_dir().join(format!("sentinela-close-prefijo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        if std::fs::create_dir_all(&dir).is_err() { return; }
        let texto = "# Roadmap\n\n## Siguiente bloque\n\n- **Tras cerrar `RD-H6` sigue el frente.**\n\n## Pendientes\n\n- [ ] `RD-H6.6D` — **Partir archivos.**\n  · plan: menciona `RD-H6` en una nota.\n";
        if std::fs::write(dir.join("roadmap.md"), texto).is_err() { return; }
        assert!(doc_con_tarea(&dir, "RD-H6").is_none(), "el prefijo RD-H6.6D y la prosa no deben contar");
        assert!(doc_con_tarea(&dir, "RD-H6.6D").is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
