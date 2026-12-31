//! SG-210c: commits sin empujar (`git-push-aviso`, `git-sin-push`, `git-sin-remoto`) y las líneas
//! informativas de estado del repo y de topes de protocolo que imprime `sentinela check`.

use std::path::Path;
use std::time::SystemTime;

use crate::salud::protocolo_area::ROADMAP;
use crate::salud::wip;

/// Aviso de `git push` pendiente desde este número de commits (`ahead`).
pub const AHEAD_AVISO: usize = 3;
/// Bloqueo por commits sin empujar desde este número (`ahead`).
pub const AHEAD_MAX: usize = 5;

/// Commits locales sin empujar. Con upstream (`@{u}`): `3 <= ahead < 5` es informativo
/// (`git-push-aviso`) y `ahead >= 5` bloquea (`git-sin-push`); sin remotos y `>= 5` commits es
/// informativo (`git-sin-remoto`). Una rama con remoto pero sin upstream no emite nada.
pub fn revisar_sync_remoto(raiz: &Path) -> Vec<(String, String)> {
    if let Some(ahead) = commits_ahead(raiz) {
        if ahead >= AHEAD_MAX {
            return vec![("git-sin-push".into(), format!(
                "{ahead} commits locales sin empujar (ahead {ahead}, tope {AHEAD_MAX}): haz `git push` antes de abrir otra vuelta"
            ))];
        }
        if ahead >= AHEAD_AVISO {
            return vec![("git-push-aviso".into(), format!(
                "{ahead} commits locales sin empujar (aviso desde {AHEAD_AVISO}): empuja pronto"
            ))];
        }
        return Vec::new();
    }
    if tiene_remotos(raiz) { return Vec::new(); }
    match commits_totales(raiz) {
        Some(total) if total >= AHEAD_MAX => vec![("git-sin-remoto".into(), format!(
            "{total} commits locales y el repo no tiene remoto: añade uno y empuja (no bloquea)"
        ))],
        _ => Vec::new(),
    }
}

/// Una línea informativa para `check` si el repo tiene WIP de código `>= 2 h`, worktree huérfano
/// `>= 12 h` o `ahead >= 5`. No cambia el código de salida de `check`. Fuera de un repo Git (sin
/// `.git` en `raiz` ni en sus ancestros) devuelve `None` sin lanzar `git` (SG-218).
pub fn aviso_estado_repo(raiz: &Path) -> Option<String> {
    if !en_repo_git(raiz) { return None; }
    let mut partes: Vec<String> = Vec::new();
    if let Some(sucio) = git(raiz, &["status", "--porcelain"]) {
        let (_docs, codigo) = wip::separar(&sucio);
        if !codigo.is_empty() {
            if let Some(edad) = wip::edad_ultimo_toque_segundos(raiz, &codigo).filter(|s| *s >= wip::UMBRAL_WIP_SEGUNDOS) {
                partes.push(format!("WIP de código >= 2 h (último toque hace {})", wip::formato_edad(edad)));
            }
        }
    }
    let worktrees = wip::worktrees_huerfanos(raiz, SystemTime::now());
    if !worktrees.is_empty() {
        partes.push(format!("{} worktree(s) huérfano(s) >= 12 h", worktrees.len()));
    }
    if let Some(ahead) = commits_ahead(raiz).filter(|n| *n >= AHEAD_MAX) {
        partes.push(format!("{ahead} commits sin push (ahead {ahead})"));
    }
    (!partes.is_empty()).then(|| format!("aviso: {}", partes.join("; ")))
}

/// SG-224: diagnósticos de protocolo que el hook `pre-commit` bloquea y `check` no evalúa (tope
/// del roadmap, `[x]` en el roadmap y `md-largo` de docs vivos). Una línea para el final de
/// `check --all`: remite a `sentinela problemas` y evita el «check verde, commit bloqueado».
pub fn aviso_topes_protocolo(raiz: &Path) -> Option<String> {
    let mut partes: Vec<String> = crate::salud::planes::revisar_roadmap(raiz).into_iter()
        .filter(|(_, d)| d.contains("caracteres (tope") || d.contains("tarea cerrada"))
        .map(|(_, d)| if d.contains("caracteres (tope") { format!("{ROADMAP}: {d}") } else { d }).collect();
    let docs = crate::salud::problemas::revisar_docs(raiz).into_iter().chain(crate::salud::problemas::revisar_docs_protocolo(raiz));
    partes.extend(docs.map(|(_, d)| d));
    if partes.is_empty() { return None; }
    let mut muestra: Vec<String> = partes.iter().take(2).map(|d| d.split(';').next().unwrap_or(d).to_owned()).collect();
    if partes.len() > muestra.len() { muestra.push(format!("y {} más", partes.len() - muestra.len())); }
    Some(format!("aviso: {} — diagnóstico de `sentinela problemas`: `check` no evalúa los topes de docs/roadmap y el hook pre-commit los bloquea", muestra.join("; ")))
}

/// ¿`raiz` está dentro de un repo Git? Mira `.git` en `raiz` y sus ancestros sin lanzar `git`.
pub fn en_repo_git(raiz: &Path) -> bool {
    let base = raiz.canonicalize().unwrap_or_else(|_| raiz.to_path_buf());
    base.ancestors().any(|a| a.join(".git").exists())
}

fn commits_ahead(raiz: &Path) -> Option<usize> {
    git(raiz, &["rev-list", "--count", "@{u}..HEAD"])?.trim().parse().ok()
}

fn commits_totales(raiz: &Path) -> Option<usize> {
    git(raiz, &["rev-list", "--count", "HEAD"])?.trim().parse().ok()
}

fn tiene_remotos(raiz: &Path) -> bool {
    git(raiz, &["remote"]).is_some_and(|s| !s.trim().is_empty())
}

fn git(raiz: &Path, args: &[&str]) -> Option<String> {
    let salida = std::process::Command::new("git").arg("-C").arg(raiz).args(args).output().ok()?;
    salida.status.success().then(|| String::from_utf8_lossy(&salida.stdout).into_owned())
}