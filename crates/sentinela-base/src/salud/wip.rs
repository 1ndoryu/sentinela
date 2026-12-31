//! SG-180/SG-184: WIP de docs/roadmap, WIP de código y ramas/worktrees huérfanos.

use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::salud::protocolo_area::{CARPETA_AGENTE_BARRA, ROADMAP};

/// Umbral de WIP de código parado: `>= 2 h` sin último toque.
pub const UMBRAL_WIP_SEGUNDOS: u64 = 2 * 3600;
/// Umbral de rama o worktree huérfano: `>= 12 h` sin actividad.
pub const UMBRAL_RAMA_SEGUNDOS: u64 = 12 * 3600;

/// Rama local sin integrar en la base, con la antigüedad de su último commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RamaSinIntegrar {
    pub nombre: String,
    pub edad_segundos: u64,
}

impl RamaSinIntegrar {
    /// ¿Lleva `>= 12 h` sin integrarse? Entonces toca integrarla o archivarla con `git bundle`.
    pub fn huerfana(&self) -> bool { self.edad_segundos >= UMBRAL_RAMA_SEGUNDOS }
}

/// Worktree vinculado (no el principal) con `>= 12 h` sin actividad.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeHuerfano {
    pub ruta: String,
    pub rama: Option<String>,
    pub edad_segundos: u64,
}

/// ¿La ruta es docs/roadmap que no bloquea el cierre?
pub fn es_docs(ruta: &str) -> bool {
    let r = ruta.replace('\\', "/");
    r == ROADMAP || r.starts_with(CARPETA_AGENTE_BARRA)
}

/// Rutas de `git status --porcelain` (una por línea), resolviendo renombrados.
pub fn rutas(porcelain: &str) -> Vec<String> {
    porcelain.lines().filter_map(|linea| {
        let resto = linea.get(3..)?.trim();
        if resto.is_empty() { return None; }
        let ruta = resto.split(" -> ").last().unwrap_or(resto);
        Some(ruta.trim_matches('"').replace('\\', "/"))
    }).collect()
}

/// Separa `(docs, codigo)` según las rutas sucias.
pub fn separar(porcelain: &str) -> (Vec<String>, Vec<String>) {
    let mut docs = Vec::new();
    let mut codigo = Vec::new();
    for r in rutas(porcelain) {
        if es_docs(&r) { docs.push(r); } else { codigo.push(r); }
    }
    (docs, codigo)
}

/// Segundos desde el último toque (el archivo sucio más reciente); `None` si no se puede leer.
///
/// SG-184: antes se tomaba el archivo más viejo y un WIP mixto (uno de hace 3 h y otro de hace
/// 5 min) se marcaba como huérfano. El último toque es el mínimo de las edades, no el máximo.
pub fn edad_ultimo_toque_segundos(raiz: &Path, rutas: &[String]) -> Option<u64> {
    let ahora = SystemTime::now();
    let base = std::fs::canonicalize(raiz).ok();
    let mut min: Option<u64> = None;
    for r in rutas {
        let Ok(ruta) = std::fs::canonicalize(raiz.join(r)) else { continue; };
        if base.as_ref().is_none_or(|b| !ruta.starts_with(b)) { continue; }
        let Ok(meta) = std::fs::metadata(&ruta) else { continue; };
        let Ok(modificado) = meta.modified() else { continue; };
        let Ok(edad) = ahora.duration_since(modificado) else { continue; };
        let segundos = edad.as_secs();
        min = Some(min.map_or(segundos, |m| m.min(segundos)));
    }
    min
}

/// Compatibilidad: horas del último toque (redondeo hacia abajo).
pub fn edad_max_horas(raiz: &Path, rutas: &[String]) -> Option<u64> {
    edad_ultimo_toque_segundos(raiz, rutas).map(|s| s / 3600)
}

/// Formato compacto de una edad en segundos (`2h 05m`, `13h 00m`, `45m`).
pub fn formato_edad(segundos: u64) -> String {
    if segundos >= 3600 {
        format!("{}h {:02}m", segundos / 3600, (segundos % 3600) / 60)
    } else {
        format!("{}m", segundos / 60)
    }
}

fn git_salida(raiz: &Path, args: &[&str]) -> Option<String> {
    let salida = Command::new("git").arg("-C").arg(raiz).args(args).output().ok()?;
    salida.status.success().then(|| String::from_utf8_lossy(&salida.stdout).into_owned())
}

/// Rama base real: la del remoto `origin/HEAD` si existe; si no, `main` o `master`.
pub fn rama_base(raiz: &Path) -> Option<String> {
    if let Some(remoto) = git_salida(raiz, &["symbolic-ref", "--short", "refs/remotes/origin/HEAD"]) {
        let s = remoto.trim();
        if let Some(base) = s.rsplit('/').next().filter(|b| !b.is_empty()) {
            if git_salida(raiz, &["rev-parse", "--verify", "--quiet", &format!("refs/heads/{base}")]).is_some() {
                return Some(base.to_owned());
            }
            if git_salida(raiz, &["rev-parse", "--verify", "--quiet", &format!("refs/remotes/origin/{base}")]).is_some() {
                return Some(format!("origin/{base}"));
            }
        }
    }
    for candidata in ["main", "master"] {
        if git_salida(raiz, &["rev-parse", "--verify", "--quiet", &format!("refs/heads/{candidata}")]).is_some() {
            return Some(candidata.to_owned());
        }
    }
    None
}

/// Ramas locales no integradas en `base`, con la antigüedad de su último commit.
pub fn ramas_sin_integrar(raiz: &Path, base: &str, ahora: SystemTime) -> Vec<RamaSinIntegrar> {
    ramas_no_integradas(raiz, base, ahora).unwrap_or_default()
}

/// V158: base y ramas sin integrar en 2 consultas cuando hay `origin/HEAD`
/// (`rev-parse --abbrev-ref origin/HEAD` + `for-each-ref --no-merged=<base>`). `None` si no hay
/// `origin/HEAD` o si la base no resuelve (rama local ausente): el llamador usa el camino completo.
pub fn ramas_sin_integrar_rapido(raiz: &Path, ahora: SystemTime) -> Option<(String, Vec<RamaSinIntegrar>)> {
    let remoto = git_salida(raiz, &["rev-parse", "--abbrev-ref", "origin/HEAD"])?;
    let base = remoto.trim().strip_prefix("origin/")?.to_owned();
    if base.is_empty() { return None; }
    let ramas = ramas_no_integradas(raiz, &base, ahora)?;
    Some((base, ramas))
}

/// `None` si `git for-each-ref` falla (p. ej. base sin rama local que resolver).
fn ramas_no_integradas(raiz: &Path, base: &str, ahora: SystemTime) -> Option<Vec<RamaSinIntegrar>> {
    let formato = "--format=%(refname:short)%09%(committerdate:unix)";
    let filtro = format!("--no-merged={base}");
    let salida = git_salida(raiz, &["for-each-ref", &filtro, formato, "refs/heads"])?;
    let ahora_s = ahora.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut ramas: Vec<RamaSinIntegrar> = salida.lines().filter_map(|linea| {
        let (nombre, ts) = linea.split_once('\t')?;
        let ts: u64 = ts.trim().parse().ok()?;
        let nombre = nombre.trim();
        if nombre.is_empty() { return None; }
        Some(RamaSinIntegrar { nombre: nombre.to_owned(), edad_segundos: ahora_s.saturating_sub(ts) })
    }).collect();
    ramas.sort_by(|a, b| b.edad_segundos.cmp(&a.edad_segundos).then_with(|| a.nombre.cmp(&b.nombre)));
    Some(ramas)
}

/// Worktrees vinculados (no el principal) con `>= 12 h` sin actividad y sin cambios sucios.
pub fn worktrees_huerfanos(raiz: &Path, ahora: SystemTime) -> Vec<WorktreeHuerfano> {
    let salida = git_salida(raiz, &["worktree", "list", "--porcelain"]).unwrap_or_default();
    let ahora_s = ahora.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let mut bloques: Vec<Vec<&str>> = Vec::new();
    let mut actual: Vec<&str> = Vec::new();
    for linea in salida.lines() {
        if linea.trim().is_empty() {
            if !actual.is_empty() { bloques.push(std::mem::take(&mut actual)); }
        } else {
            actual.push(linea);
        }
    }
    if !actual.is_empty() { bloques.push(actual); }
    let mut salida = Vec::new();
    for (indice, bloque) in bloques.iter().enumerate() {
        if indice == 0 { continue; }
        let mut ruta = None;
        let mut rama = None;
        let mut es_bare = false;
        for linea in bloque {
            if let Some(p) = linea.strip_prefix("worktree ") { ruta = Some(p.trim().to_owned()); }
            else if let Some(r) = linea.strip_prefix("branch refs/heads/") { rama = Some(r.trim().to_owned()); }
            else if linea.trim() == "bare" { es_bare = true; }
        }
        if es_bare { continue; }
        let Some(ruta) = ruta else { continue; };
        let dir = Path::new(&ruta);
        if !dir.is_dir() { continue; }
        if git_salida(dir, &["status", "--porcelain"]).is_some_and(|s| !s.trim().is_empty()) { continue; }
        let Some(ts) = git_salida(dir, &["log", "-1", "--format=%ct"]).and_then(|s| s.trim().parse::<u64>().ok()) else { continue; };
        let edad = ahora_s.saturating_sub(ts);
        if edad >= UMBRAL_RAMA_SEGUNDOS {
            salida.push(WorktreeHuerfano { ruta, rama, edad_segundos: edad });
        }
    }
    salida.sort_by(|a, b| b.edad_segundos.cmp(&a.edad_segundos).then_with(|| a.ruta.cmp(&b.ruta)));
    salida
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::time::Duration;

    fn fijar_edad(ruta: &Path, segundos: u64) -> bool {
        let Ok(archivo) = std::fs::OpenOptions::new().write(true).open(ruta) else { return false; };
        let Ok(ahora) = SystemTime::now().duration_since(UNIX_EPOCH) else { return false; };
        let tiempo = UNIX_EPOCH + Duration::from_secs(ahora.as_secs().saturating_sub(segundos));
        archivo.set_modified(tiempo).is_ok()
    }

    fn git(dir: &Path, args: &[&str], fecha: Option<u64>) -> bool {
        let mut cmd = Command::new("git");
        cmd.arg("-C").arg(dir).args(args);
        if let Some(ts) = fecha {
            let fecha = format!("@{ts} +0000");
            cmd.env("GIT_AUTHOR_DATE", &fecha).env("GIT_COMMITTER_DATE", &fecha);
        }
        cmd.status().is_ok_and(|s| s.success())
    }

    fn repo(nombre: &str) -> Option<std::path::PathBuf> {
        let dir = std::env::temp_dir().join(format!("sentinela-wip-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        if std::fs::create_dir_all(&dir).is_err() { return None; }
        if !git(&dir, &["init", "-q", "-b", "main"], None) { return None; }
        if !git(&dir, &["config", "user.email", "t@t"], None) || !git(&dir, &["config", "user.name", "t"], None) { return None; }
        Some(dir)
    }

    fn ahora_s() -> u64 {
        SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
    }

    #[test]
    fn sg180_separa_docs_de_codigo() {
        let sucio = " M roadmap.md\n?? Agente/documentacion/bucle-x.md\n M crates/sentinela-base/src/lib.rs\n?? scripts/bench/x.py\n";
        let (docs, codigo) = separar(sucio);
        assert_eq!(docs, vec!["roadmap.md", "Agente/documentacion/bucle-x.md"]);
        assert_eq!(codigo, vec!["crates/sentinela-base/src/lib.rs", "scripts/bench/x.py"]);
    }

    #[test]
    fn sg180_renombrado_toma_la_ruta_nueva() {
        let (docs, codigo) = separar("R  Agente/viejo.md -> Agente/nuevo.md\nR  a.rs -> b.rs\n");
        assert_eq!(docs, vec!["Agente/nuevo.md"]);
        assert_eq!(codigo, vec!["b.rs"]);
    }

    #[test]
    fn sg180_edad_ignora_rutas_inexistentes() {
        let raiz = std::env::temp_dir();
        assert_eq!(edad_max_horas(&raiz, &["no-existe-sentinela-sg180.rs".into()]), None);
    }

    #[test]
    fn sg184_edad_ultimo_toque_usa_el_mas_reciente() {
        let dir = std::env::temp_dir().join(format!("sentinela-wip-edad-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        if std::fs::create_dir_all(&dir).is_err() { return; }
        let viejo = dir.join("viejo.rs");
        let nuevo = dir.join("nuevo.rs");
        if std::fs::write(&viejo, "viejo").is_err() || std::fs::write(&nuevo, "nuevo").is_err() { return; }
        if !fijar_edad(&viejo, 3 * 3600) || !fijar_edad(&nuevo, 5 * 60) { let _ = std::fs::remove_dir_all(&dir); return; }
        let rutas = vec!["viejo.rs".to_owned(), "nuevo.rs".to_owned()];
        let mixto = edad_ultimo_toque_segundos(&dir, &rutas);
        assert!(mixto.is_some_and(|s| s < 600), "el último toque es el reciente: {mixto:?}");
        let solo_viejo = edad_ultimo_toque_segundos(&dir, &["viejo.rs".to_owned()]);
        assert!(solo_viejo.is_some_and(|s| s >= 3 * 3600 - 60), "solo viejo: {solo_viejo:?}");
        assert_eq!(formato_edad(7500), "2h 05m");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sg184_ramas_activas_y_huerfanas() {
        let Some(dir) = repo("ramas") else { return; };
        let base_ts = ahora_s().saturating_sub(60);
        if std::fs::write(dir.join("a.txt"), "base").is_err() || !git(&dir, &["add", "a.txt"], None) { let _ = std::fs::remove_dir_all(&dir); return; }
        if !git(&dir, &["commit", "-q", "-m", "base"], Some(base_ts)) { let _ = std::fs::remove_dir_all(&dir); return; }
        if !git(&dir, &["checkout", "-q", "-b", "activa"], None) { let _ = std::fs::remove_dir_all(&dir); return; }
        if std::fs::write(dir.join("activa.txt"), "activa").is_err() || !git(&dir, &["add", "activa.txt"], None) { let _ = std::fs::remove_dir_all(&dir); return; }
        if !git(&dir, &["commit", "-q", "-m", "activa"], Some(ahora_s().saturating_sub(3600))) { let _ = std::fs::remove_dir_all(&dir); return; }
        if !git(&dir, &["checkout", "-q", "-b", "huerfana", "main"], None) { let _ = std::fs::remove_dir_all(&dir); return; }
        if std::fs::write(dir.join("huerfana.txt"), "huerfana").is_err() || !git(&dir, &["add", "huerfana.txt"], None) { let _ = std::fs::remove_dir_all(&dir); return; }
        if !git(&dir, &["commit", "-q", "-m", "huerfana"], Some(ahora_s().saturating_sub(13 * 3600))) { let _ = std::fs::remove_dir_all(&dir); return; }
        if !git(&dir, &["checkout", "-q", "main"], None) { let _ = std::fs::remove_dir_all(&dir); return; }
        assert_eq!(rama_base(&dir).as_deref(), Some("main"));
        let ramas = ramas_sin_integrar(&dir, "main", SystemTime::now());
        let activa = ramas.iter().find(|r| r.nombre == "activa");
        let huerfana = ramas.iter().find(|r| r.nombre == "huerfana");
        assert!(activa.is_some_and(|r| !r.huerfana()), "activa < 12 h: {ramas:?}");
        assert!(huerfana.is_some_and(RamaSinIntegrar::huerfana), "huérfana >= 12 h: {ramas:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sg184_rama_base_reconoce_master_sin_origin() {
        let dir = std::env::temp_dir().join(format!("sentinela-wip-master-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        if std::fs::create_dir_all(&dir).is_err() || !git(&dir, &["init", "-q", "-b", "master"], None) { let _ = std::fs::remove_dir_all(&dir); return; }
        if !git(&dir, &["config", "user.email", "t@t"], None) || !git(&dir, &["config", "user.name", "t"], None) { let _ = std::fs::remove_dir_all(&dir); return; }
        if std::fs::write(dir.join("a.txt"), "base").is_err() || !git(&dir, &["add", "a.txt"], None) { let _ = std::fs::remove_dir_all(&dir); return; }
        if !git(&dir, &["commit", "-q", "-m", "base"], None) { let _ = std::fs::remove_dir_all(&dir); return; }
        assert_eq!(rama_base(&dir).as_deref(), Some("master"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sg184_worktree_huerfano_por_antiguedad() {
        let Some(dir) = repo("worktree") else { return; };
        let base_ts = ahora_s().saturating_sub(13 * 3600);
        if std::fs::write(dir.join("a.txt"), "base").is_err() || !git(&dir, &["add", "a.txt"], None) { let _ = std::fs::remove_dir_all(&dir); return; }
        if !git(&dir, &["commit", "-q", "-m", "base"], Some(base_ts)) { let _ = std::fs::remove_dir_all(&dir); return; }
        let wt = std::env::temp_dir().join(format!("sentinela-wip-wt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&wt);
        if !git(&dir, &["worktree", "add", "-q", "-b", "wt-viejo", &wt.to_string_lossy(), "main"], None) { let _ = std::fs::remove_dir_all(&dir); return; }
        let huerfanos = worktrees_huerfanos(&dir, SystemTime::now());
        assert!(huerfanos.iter().any(|w| w.ruta.replace('\\', "/").ends_with(&wt.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()) && w.edad_segundos >= UMBRAL_RAMA_SEGUNDOS), "{huerfanos:?}");
        let _ = git(&dir, &["worktree", "remove", "--force", &wt.to_string_lossy()], None);
        let _ = std::fs::remove_dir_all(&wt);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn v158_ramas_sin_integrar_rapido_usa_origin_head() {
        let Some(dir) = repo("rapido") else { return; };
        let base_ts = ahora_s().saturating_sub(60);
        if std::fs::write(dir.join("a.txt"), "base").is_err() || !git(&dir, &["add", "a.txt"], None) { let _ = std::fs::remove_dir_all(&dir); return; }
        if !git(&dir, &["commit", "-q", "-m", "base"], Some(base_ts)) { let _ = std::fs::remove_dir_all(&dir); return; }
        assert!(ramas_sin_integrar_rapido(&dir, SystemTime::now()).is_none(), "sin origin/HEAD no hay camino rápido");
        if !git(&dir, &["update-ref", "refs/remotes/origin/main", "main"], None) { let _ = std::fs::remove_dir_all(&dir); return; }
        if !git(&dir, &["symbolic-ref", "refs/remotes/origin/HEAD", "refs/remotes/origin/main"], None) { let _ = std::fs::remove_dir_all(&dir); return; }
        if !git(&dir, &["checkout", "-q", "-b", "huerfana", "main"], None) { let _ = std::fs::remove_dir_all(&dir); return; }
        if std::fs::write(dir.join("huerfana.txt"), "huerfana").is_err() || !git(&dir, &["add", "huerfana.txt"], None) { let _ = std::fs::remove_dir_all(&dir); return; }
        if !git(&dir, &["commit", "-q", "-m", "huerfana"], Some(ahora_s().saturating_sub(13 * 3600))) { let _ = std::fs::remove_dir_all(&dir); return; }
        if !git(&dir, &["checkout", "-q", "main"], None) { let _ = std::fs::remove_dir_all(&dir); return; }
        let rapido = ramas_sin_integrar_rapido(&dir, SystemTime::now());
        assert!(rapido.is_some(), "origin/HEAD da base y ramas en el camino rápido");
        if let Some((base, ramas)) = rapido {
            assert_eq!(base, "main");
            assert!(ramas.iter().any(|r| r.nombre == "huerfana" && r.huerfana()), "{ramas:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
