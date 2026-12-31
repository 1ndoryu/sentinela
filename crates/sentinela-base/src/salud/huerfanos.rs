/*! Barrido de huérfanos git de un proyecto: WIP de código `>= 2 h`, ramas y worktrees `>= 12 h`.

[por que aquí] `problemas.rs` llegó a su tope (`archivo-enorme`); este bloque solo usa `wip` y `git`. */

use std::path::Path;
use std::time::SystemTime;

use anyhow::{bail, Result};

use super::wip;

fn git(raiz: &Path, args: &[&str]) -> Result<String> {
    let salida = std::process::Command::new("git").arg("-C").arg(raiz).args(args).output()?;
    if !salida.status.success() { bail!("git {:?} falló", args); }
    Ok(String::from_utf8_lossy(&salida.stdout).into_owned())
}

/// Hallazgo de WIP de código parado (`>= 2 h` desde el último toque).
fn hallazgo_wip_huerfano(edad: Option<u64>) -> Option<(String, String)> {
    let seg = edad.filter(|s| *s >= wip::UMBRAL_WIP_SEGUNDOS)?;
    Some(("git".into(), format!("WIP de código >= 2 h (último toque hace {}): listo para adoptar/terminar o rescate/", wip::formato_edad(seg))))
}

/// Hallazgos de WIP/ramas/worktrees; `solo_huerfanos` omite el WIP activo y las ramas activas.
pub fn revisar_git_huerfanos(raiz: &Path, ahora: SystemTime, solo_huerfanos: bool) -> Vec<(String, String)> {
    // V158: las tres consultas son independientes. En serie son 5 `git` por proyecto (~1 s cada uno
    // con OneDrive en el portátil) y el barrido de `doctor`/`problemas --todos` cae a la mitad.
    let (sucio, ramas_base, worktrees) = std::thread::scope(|s| {
        let h_sucio = s.spawn(|| git(raiz, &["status", "--porcelain"]).ok());
        let h_ramas = s.spawn(|| base_y_ramas(raiz, ahora));
        let h_worktrees = s.spawn(|| wip::worktrees_huerfanos(raiz, ahora));
        (
            h_sucio.join().unwrap_or(None),
            h_ramas.join().unwrap_or(None),
            h_worktrees.join().unwrap_or_default(),
        )
    });
    let mut salida = Vec::new();
    if let Some(sucio) = sucio {
        let (docs, codigo) = wip::separar(&sucio);
        if !solo_huerfanos && !docs.is_empty() {
            salida.push(("git-docs".into(),
                format!("{} archivos de docs/roadmap sin comitear (no bloquea el cierre)", docs.len())));
        }
        if !codigo.is_empty() {
            let edad = wip::edad_ultimo_toque_segundos(raiz, &codigo);
            if solo_huerfanos {
                if let Some(h) = hallazgo_wip_huerfano(edad) { salida.push(h); }
            } else {
                let sufijo = hallazgo_wip_huerfano(edad).map(|(_, d)| format!("; {d}")).unwrap_or_default();
                salida.push(("git".into(), format!("{} archivos de código sin comitear (WIP real){sufijo}", codigo.len())));
            }
        }
    }
    if let Some((base, ramas)) = ramas_base {
        let activas: Vec<&wip::RamaSinIntegrar> = ramas.iter().filter(|r| !r.huerfana()).collect();
        let huerfanas: Vec<&wip::RamaSinIntegrar> = ramas.iter().filter(|r| r.huerfana()).collect();
        if !solo_huerfanos && !activas.is_empty() {
            let detalle = activas.iter().map(|r| format!("{} ({})", r.nombre, wip::formato_edad(r.edad_segundos))).collect::<Vec<_>>().join(", ");
            salida.push(("git".into(), format!("ramas sin integrar en {base} (activas < 12 h): {detalle}")));
        }
        if !huerfanas.is_empty() {
            let detalle = huerfanas.iter().map(|r| format!("{} ({})", r.nombre, wip::formato_edad(r.edad_segundos))).collect::<Vec<_>>().join(", ");
            salida.push(("git".into(), format!("ramas huérfanas sin integrar en {base} (>= 12 h: integrar o archivar con git bundle y borrar): {detalle}")));
        }
    }
    if !worktrees.is_empty() {
        let detalle = worktrees.iter().map(|w| {
            let rama = w.rama.as_deref().map(|r| format!(" [{r}]")).unwrap_or_default();
            format!("{}{} ({})", w.ruta, rama, wip::formato_edad(w.edad_segundos))
        }).collect::<Vec<_>>().join(", ");
        salida.push(("git".into(), format!("worktrees huérfanos (>= 12 h: integrar o archivar con git bundle y borrar): {detalle}")));
    }
    salida
}

/// Base y ramas sin integrar: camino rápido de 2 consultas o el completo (`rama_base` + `ramas_sin_integrar`).
fn base_y_ramas(raiz: &Path, ahora: SystemTime) -> Option<(String, Vec<wip::RamaSinIntegrar>)> {
    if let Some(rapido) = wip::ramas_sin_integrar_rapido(raiz, ahora) { return Some(rapido); }
    let base = wip::rama_base(raiz)?;
    let ramas = wip::ramas_sin_integrar(raiz, &base, ahora);
    Some((base, ramas))
}
