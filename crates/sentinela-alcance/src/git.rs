/*! Lectura de git en el portátil: rama, commit y rutas tocadas frente a `HEAD`.

[por que `git` y no la librería `gix`] Son tres consultas sobre un repo que ya existe y que el
usuario mantiene con su propio git. La librería añadiría minutos de compilación para ahorrar 40 ms.

[por que `-z`] `git diff --name-only` escapa y entrecomilla las rutas con espacios o acentos
(`"TRABAJOS CLIENTES/x.md"`); con `-z` vienen tal cual y separadas por NUL. El área tiene rutas
con espacios, así que esto no es teórico.

[por que `--relative`] El comando puede correrse desde una subcarpeta: las rutas se piden siempre
relativas a esa raíz, que es la misma que verá la 89 en su réplica del proyecto. */

use std::path::Path;
use std::process::Command;

/// Salida de una consulta de git, o `None` si git falla o no hay repo.
pub fn linea(raiz: &Path, args: &[&str]) -> Option<String> {
    let salida = Command::new("git").arg("-C").arg(raiz).args(args).output().ok()?;
    if !salida.status.success() { return None; }
    let texto = String::from_utf8_lossy(&salida.stdout).trim().to_owned();
    (!texto.is_empty()).then_some(texto)
}

/// Rutas modificadas o nuevas frente a `HEAD`, sin las que git ignora y ordenadas.
pub fn rutas_tocadas(raiz: &Path) -> Vec<String> {
    let mut rutas = de_diff(raiz, &["diff", "--name-only", "-z", "--relative", "HEAD"]);
    rutas.extend(de_diff(raiz, &["ls-files", "--others", "--exclude-standard", "-z"]));
    rutas.sort();
    rutas.dedup();
    rutas
}

fn de_diff(raiz: &Path, args: &[&str]) -> Vec<String> {
    let salida = match Command::new("git").arg("-C").arg(raiz).args(args).output() {
        Ok(s) if s.status.success() => s,
        _ => return Vec::new(),
    };
    String::from_utf8_lossy(&salida.stdout)
        .split('\0')
        .map(str::trim)
        .filter(|r| !r.is_empty())
        .map(str::to_owned)
        .collect()
}

/// ¿La carpeta es la raíz de un repo git?
pub fn es_repo(raiz: &Path) -> bool {
    linea(raiz, &["rev-parse", "--is-inside-work-tree"]).as_deref() == Some("true")
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn fuera_de_un_repo_no_hay_rutas() {
        let base = std::env::temp_dir().join("sentinela-git-fuera");
        let _ = std::fs::create_dir_all(&base);
        assert!(!es_repo(&base));
        assert!(rutas_tocadas(&base).is_empty());
        let _ = std::fs::remove_dir_all(&base);
    }
}
