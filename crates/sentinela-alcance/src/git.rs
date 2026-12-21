/*! Lectura de git en el portátil: rama, commit y rutas tocadas frente a `HEAD`.

[por que `git` y no la librería `gix`] Son tres consultas sobre un repo que ya existe y que el
usuario mantiene con su propio git. La librería añadiría minutos de compilación para ahorrar 40 ms.

[por que `-z`] `git diff --name-only` escapa y entrecomilla las rutas con espacios o acentos
(`"TRABAJOS CLIENTES/x.md"`); con `-z` vienen tal cual y separadas por NUL. El área tiene rutas
con espacios, así que esto no es teórico.

[por que `--relative`] El comando puede correrse desde una subcarpeta: las rutas se piden siempre
relativas a esa raíz, que es la misma que verá el taller en su réplica del proyecto. */

use std::path::Path;
use std::process::Command;

/// Salida de una consulta de git, o `None` si git falla o no hay repo.
pub fn linea(raiz: &Path, args: &[&str]) -> Option<String> {
    let salida = Command::new("git").arg("-C").arg(raiz).args(args).output().ok()?;
    if !salida.status.success() { return None; }
    let texto = String::from_utf8_lossy(&salida.stdout).trim().to_owned();
    (!texto.is_empty()).then_some(texto)
}

/// Rutas tocadas: el árbol de trabajo frente a `HEAD` **y** los commits de la rama frente a la base.
///
/// [por que también la rama] Un agente comitea antes de pedir el gate. Si solo se mirara el árbol
/// de trabajo, `check` respondería «docs, nada que verificar» con el código ya comiteado: un verde
/// falso que salta el análisis entero.
///
/// [por que tres puntos] `base...HEAD` compara contra el punto de divergencia: si la base avanzó,
/// esos commits ajenos no cuentan como trabajo de esta rama.
pub fn rutas_tocadas(raiz: &Path) -> Vec<String> {
    let mut rutas = de_diff(raiz, &["diff", "--name-only", "-z", "--relative", "HEAD"]);
    rutas.extend(de_diff(raiz, &["ls-files", "--others", "--exclude-standard", "-z"]));
    if let Some(base) = base(raiz) {
        let rango = format!("{base}...HEAD");
        rutas.extend(de_diff(raiz, &["diff", "--name-only", "-z", "--relative", &rango]));
    }
    // SG-21: con el arbol limpio tras commitear, el alcance vigente es lo del ultimo commit;
    // si no, check/test post-commit clasifican docs y nunca emiten el sello que close pide.
    if rutas.is_empty() {
        rutas = de_diff(raiz, &["diff-tree", "--no-commit-id", "--name-only", "-r", "-z", "HEAD"]);
    }
    rutas.sort();
    rutas.dedup();
    rutas
}

/// Rama base: `main`, `master` o la que apunte `origin/HEAD`. `None` si el repo no tiene ninguna
/// (repo recién creado): entonces solo cuenta el árbol de trabajo.
pub fn base(raiz: &Path) -> Option<String> {
    for candidata in ["main", "master"] {
        if linea(raiz, &["rev-parse", "--verify", "--quiet", &format!("refs/heads/{candidata}")]).is_some() {
            return Some(candidata.to_owned());
        }
    }
    let cabeza = linea(raiz, &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"])?;
    Some(cabeza.trim_start_matches("origin/").to_owned())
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

/// Blobs de `HEAD`: `(ruta, hash)` de cada archivo rastreado.
///
/// [por que `ls-tree`] El hash del blob es el mismo que daría `git hash-object` sobre el archivo
/// sin cambios: con él se compara un árbol de código sin leer ni un byte del contenido.
pub fn blobs_head(raiz: &Path) -> Vec<(String, String)> {
    let salida = match Command::new("git").arg("-C").arg(raiz).args(["ls-tree", "-r", "-z", "HEAD"]).output() {
        Ok(s) if s.status.success() => s,
        _ => return Vec::new(),
    };
    // Formato por entrada: `<modo> <tipo> <hash>\t<ruta>`.
    String::from_utf8_lossy(&salida.stdout)
        .split('\0')
        .filter(|e| !e.is_empty())
        .filter_map(|e| {
            let (meta, ruta) = e.split_once('\t')?;
            let hash = meta.split_whitespace().nth(2)?;
            Some((ruta.to_owned(), hash.to_owned()))
        })
        .collect()
}

/// Hash del blob que git daría a un archivo del árbol de trabajo (`--no-filters` no: se respetan
/// los filtros de `.gitattributes`, igual que en el índice).
pub fn hash_de_archivo(raiz: &Path, ruta: &str) -> Option<String> {
    linea(raiz, &["hash-object", "--", ruta])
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
