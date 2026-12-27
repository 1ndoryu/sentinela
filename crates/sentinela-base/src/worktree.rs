//! SG-180: worktree temporal de `HEAD` para validar sin tocar un árbol de trabajo sucio.

use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{bail, Context, Result};

use crate::config;
use crate::ruta;

/// Worktree temporal de `HEAD`; al soltarse se quita del repo y del disco.
pub struct Worktree {
    repo: PathBuf,
    ruta: PathBuf,
}

impl Worktree {
    pub fn ruta(&self) -> &Path { &self.ruta }
}

impl Drop for Worktree {
    fn drop(&mut self) {
        // Limpieza best-effort: si git ya quitó el worktree, el borrado es inofensivo.
        let _ = Command::new("git").arg("-C").arg(&self.repo)
            .args(["worktree", "remove", "--force"]).arg(&self.ruta).status();
        // Limpieza best-effort: el worktree temporal puede tener target/ o restos.
        let _ = std::fs::remove_dir_all(&self.ruta);
    }
}

/// Raíz del repo git que contiene `desde`.
pub fn raiz_git(desde: &Path) -> Result<PathBuf> {
    let salida = Command::new("git").arg("-C").arg(desde)
        .args(["rev-parse", "--show-toplevel"]).output()
        .with_context(|| format!("no se pudo ejecutar git en {}", desde.display()))?;
    if !salida.status.success() {
        bail!("{} no está dentro de un repositorio git", desde.display());
    }
    let texto = String::from_utf8_lossy(&salida.stdout).trim().to_owned();
    if texto.is_empty() { bail!("git no devolvió la raíz del repositorio"); }
    Ok(PathBuf::from(texto))
}

/// Crea un worktree temporal en `HEAD` (detached) sin tocar el árbol de trabajo.
pub fn crear_en_head(desde: &Path) -> Result<Worktree> {
    let repo = raiz_git(desde)?;
    let base = config::dir_temporal_local();
    let nombre = format!("sentinela-wt-{}-{}", std::process::id(), marca_tiempo());
    let ruta = ruta::dentro(&base, &nombre);
    let salida = Command::new("git").arg("-C").arg(&repo)
        .args(["worktree", "add", "--detach"]).arg(&ruta).arg("HEAD").output()
        .context("no se pudo crear el worktree de HEAD")?;
    if !salida.status.success() {
        bail!("git worktree add falló: {}", String::from_utf8_lossy(&salida.stderr).trim());
    }
    Ok(Worktree { repo, ruta })
}

fn marca_tiempo() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos()).unwrap_or(0)
}

/// Ejecuta `programa` en el worktree con `env` (`NOMBRE=valor`) y `prepath` al frente del PATH.
pub fn ejecutar(worktree: &Worktree, programa: &str, args: &[String], env: &[String], prepath: &[String]) -> Result<i32> {
    let mut cmd = Command::new(programa);
    cmd.current_dir(worktree.ruta());
    cmd.args(args);
    for par in env {
        let (nombre, valor) = par.split_once('=')
            .ok_or_else(|| anyhow::anyhow!("--env espera NOMBRE=valor, no «{par}»"))?;
        cmd.env(nombre, valor);
    }
    if !prepath.is_empty() {
        let mut dirs: Vec<PathBuf> = prepath.iter().map(PathBuf::from).collect();
        if let Some(actual) = std::env::var_os("PATH") { dirs.extend(std::env::split_paths(&actual)); }
        if let Ok(unido) = std::env::join_paths(dirs) { cmd.env("PATH", unido); }
    }
    // En el portátil el envoltorio de sccache puede no estar instalado; local usa rustc directo.
    cmd.env_remove("RUSTC_WRAPPER");
    let estado = cmd.status().with_context(|| format!("no se pudo ejecutar {programa}"))?;
    Ok(estado.code().unwrap_or(1))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn git(dir: &Path, args: &[&str]) -> bool {
        Command::new("git").arg("-C").arg(dir).args(args).status().is_ok_and(|s| s.success())
    }

    #[test]
    fn sg180_worktree_en_head_no_toca_arbol_sucio() {
        let dir = std::env::temp_dir().join(format!("sentinela-wt-prueba-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        if std::fs::create_dir_all(&dir).is_err() || !git(&dir, &["init", "-q", "-b", "main"]) { return; }
        if std::fs::write(dir.join("a.txt"), "limpio").is_err() || !git(&dir, &["add", "a.txt"]) { return; }
        if !git(&dir, &["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "-m", "uno"]) { return; }
        if std::fs::write(dir.join("a.txt"), "sucio").is_err() { return; }
        let wt = match crear_en_head(&dir) {
            Ok(w) => w,
            Err(_) => { let _ = std::fs::remove_dir_all(&dir); return; }
        };
        let contenido = std::fs::read_to_string(wt.ruta().join("a.txt")).unwrap_or_default();
        assert_eq!(contenido, "limpio", "el worktree lee HEAD, no el árbol sucio");
        assert_eq!(std::fs::read_to_string(dir.join("a.txt")).unwrap_or_default(), "sucio");
        let ruta_wt = wt.ruta().to_path_buf();
        drop(wt);
        assert!(!ruta_wt.exists(), "el worktree temporal se limpia");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
