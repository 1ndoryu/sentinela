use sentinela_base::salud::problemas::{raices_de_area, resumen_config, resumen_todos};
use sentinela_base::salud::sync::{aviso_estado_repo, revisar_sync_remoto};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn ahora_s() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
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

fn repo(nombre: &str) -> Option<PathBuf> {
    let dir = std::env::temp_dir().join(format!("sentinela-problemas-{nombre}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    if std::fs::create_dir_all(&dir).is_err() { return None; }
    if !git(&dir, &["init", "-q", "-b", "main"], None) { return None; }
    if !git(&dir, &["config", "user.email", "t@t"], None) || !git(&dir, &["config", "user.name", "t"], None) { return None; }
    if std::fs::write(dir.join("a.txt"), "base").is_err() || !git(&dir, &["add", "a.txt"], None) { return None; }
    if !git(&dir, &["commit", "-q", "-m", "base"], Some(ahora_s().saturating_sub(60))) { return None; }
    Some(dir)
}

fn fijar_edad(ruta: &Path, segundos: u64) -> bool {
    let Ok(archivo) = std::fs::OpenOptions::new().write(true).open(ruta) else { return false; };
    let Ok(ahora) = SystemTime::now().duration_since(UNIX_EPOCH) else { return false; };
    let tiempo = UNIX_EPOCH + Duration::from_secs(ahora.as_secs().saturating_sub(segundos));
    archivo.set_modified(tiempo).is_ok()
}

#[test]
fn sg184_resumen_todos_detecta_wip_y_rama_huerfana() {
    let Some(dir) = repo("todos") else { return; };
    if !git(&dir, &["checkout", "-q", "-b", "huerfana"], None) { let _ = std::fs::remove_dir_all(&dir); return; }
    if std::fs::write(dir.join("h.txt"), "h").is_err() || !git(&dir, &["add", "h.txt"], None) { let _ = std::fs::remove_dir_all(&dir); return; }
    if !git(&dir, &["commit", "-q", "-m", "huerfana"], Some(ahora_s().saturating_sub(13 * 3600))) { let _ = std::fs::remove_dir_all(&dir); return; }
    if !git(&dir, &["checkout", "-q", "main"], None) { let _ = std::fs::remove_dir_all(&dir); return; }
    let sucio = dir.join("sucio.rs");
    if std::fs::write(&sucio, "fn x() {}").is_err() || !fijar_edad(&sucio, 3 * 3600) { let _ = std::fs::remove_dir_all(&dir); return; }
    let proyectos = resumen_todos(&[("demo".to_owned(), dir.clone())], SystemTime::now());
    assert_eq!(proyectos.len(), 1, "{proyectos:?}");
    let detalles: Vec<&str> = proyectos[0].hallazgos.iter().map(|h| h.detalle.as_str()).collect();
    assert!(detalles.iter().any(|d| d.contains("WIP de código >= 2 h")), "{detalles:?}");
    assert!(detalles.iter().any(|d| d.contains("ramas huérfanas")), "{detalles:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sg184_resumen_todos_ignora_wip_y_rama_activos() {
    let Some(dir) = repo("activo") else { return; };
    if !git(&dir, &["checkout", "-q", "-b", "activa"], None) { let _ = std::fs::remove_dir_all(&dir); return; }
    if std::fs::write(dir.join("a2.txt"), "a").is_err() || !git(&dir, &["add", "a2.txt"], None) { let _ = std::fs::remove_dir_all(&dir); return; }
    if !git(&dir, &["commit", "-q", "-m", "activa"], Some(ahora_s().saturating_sub(3600))) { let _ = std::fs::remove_dir_all(&dir); return; }
    if !git(&dir, &["checkout", "-q", "main"], None) { let _ = std::fs::remove_dir_all(&dir); return; }
    let sucio = dir.join("reciente.rs");
    if std::fs::write(&sucio, "fn x() {}").is_err() || !fijar_edad(&sucio, 5 * 60) { let _ = std::fs::remove_dir_all(&dir); return; }
    let proyectos = resumen_todos(&[("activo".to_owned(), dir.clone())], SystemTime::now());
    assert!(proyectos.is_empty(), "{proyectos:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sg184_raices_de_area_encuentra_repos_sin_registro() {
    let area = std::env::temp_dir().join(format!("sentinela-problemas-area-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&area);
    if std::fs::create_dir_all(area.join("uno")).is_err() || std::fs::create_dir_all(area.join("dos")).is_err() { return; }
    if !git(&area.join("uno"), &["init", "-q", "-b", "main"], None) || !git(&area.join("dos"), &["init", "-q", "-b", "main"], None) { let _ = std::fs::remove_dir_all(&area); return; }
    let raices = raices_de_area(&area);
    let ids: Vec<&str> = raices.iter().map(|(id, _)| id.as_str()).collect();
    assert!(ids.contains(&"uno") && ids.contains(&"dos"), "{ids:?}");
    let _ = std::fs::remove_dir_all(&area);
}

fn repo_con_remoto(nombre: &str) -> Option<(PathBuf, PathBuf)> {
    let dir = repo(nombre)?;
    let remoto = std::env::temp_dir().join(format!("sentinela-problemas-remoto-{nombre}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&remoto);
    if std::fs::create_dir_all(&remoto).is_err() { return None; }
    if !git(&remoto, &["init", "-q", "--bare", "-b", "main"], None) { return None; }
    let ruta = remoto.to_str()?.to_owned();
    if !git(&dir, &["remote", "add", "origin", &ruta], None) { return None; }
    if !git(&dir, &["push", "-q", "-u", "origin", "main"], None) { return None; }
    Some((dir, remoto))
}

fn commits(dir: &Path, n: usize) -> bool {
    for i in 0..n {
        let nombre = format!("c{i}.txt");
        if std::fs::write(dir.join(&nombre), format!("{i}")).is_err() { return false; }
        if !git(dir, &["add", &nombre], None) { return false; }
        if !git(dir, &["commit", "-q", "-m", &format!("c{i}")], None) { return false; }
    }
    true
}

#[test]
fn sg210c_sync_remoto_avisa_a_los_tres_y_bloquea_a_los_cinco() {
    let Some((dir, remoto)) = repo_con_remoto("ahead") else { return; };
    assert!(revisar_sync_remoto(&dir).is_empty(), "ahead 0 no avisa");
    if !commits(&dir, 2) { let _ = std::fs::remove_dir_all(&dir); let _ = std::fs::remove_dir_all(&remoto); return; }
    assert!(revisar_sync_remoto(&dir).is_empty(), "ahead 2 no avisa");
    if !commits(&dir, 1) { let _ = std::fs::remove_dir_all(&dir); let _ = std::fs::remove_dir_all(&remoto); return; }
    let aviso = revisar_sync_remoto(&dir);
    assert_eq!(aviso.len(), 1, "{aviso:?}");
    assert_eq!(aviso[0].0, "git-push-aviso", "{aviso:?}");
    if !commits(&dir, 2) { let _ = std::fs::remove_dir_all(&dir); let _ = std::fs::remove_dir_all(&remoto); return; }
    let bloqueo = revisar_sync_remoto(&dir);
    assert_eq!(bloqueo.len(), 1, "{bloqueo:?}");
    assert_eq!(bloqueo[0].0, "git-sin-push", "{bloqueo:?}");
    assert!(bloqueo[0].1.contains("5 commits"), "{}", bloqueo[0].1);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&remoto);
}

#[test]
fn sg210c_sin_remoto_avisa_informativo() {
    let Some(dir) = repo("sin-remoto") else { return; };
    if !commits(&dir, 3) { let _ = std::fs::remove_dir_all(&dir); return; }
    assert!(revisar_sync_remoto(&dir).is_empty(), "4 commits no avisan");
    if !commits(&dir, 1) { let _ = std::fs::remove_dir_all(&dir); return; }
    let aviso = revisar_sync_remoto(&dir);
    assert_eq!(aviso.len(), 1, "{aviso:?}");
    assert_eq!(aviso[0].0, "git-sin-remoto", "{aviso:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sg210c_aviso_estado_repo_resume_wip_y_ahead() {
    let Some((dir, remoto)) = repo_con_remoto("aviso") else { return; };
    assert!(aviso_estado_repo(&dir).is_none(), "limpio y al día: sin aviso");
    if !commits(&dir, 5) { let _ = std::fs::remove_dir_all(&dir); let _ = std::fs::remove_dir_all(&remoto); return; }
    let aviso = aviso_estado_repo(&dir).unwrap_or_default();
    assert!(aviso.contains("5 commits sin push"), "{aviso}");
    let sucio = dir.join("sucio.rs");
    if std::fs::write(&sucio, "fn x() {}").is_err() || !fijar_edad(&sucio, 3 * 3600) {
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&remoto);
        return;
    }
    let aviso = aviso_estado_repo(&dir).unwrap_or_default();
    assert!(aviso.contains("WIP de código >= 2 h"), "{aviso}");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&remoto);
}

#[test]
fn sg214_monocultivo_es_informativo_en_problemas() {
    use sentinela_base::salud::problemas::es_informativo;
    assert!(es_informativo("bucle-monocultivo"), "SG-214: recordatorio, no bloqueo");
    assert!(es_informativo("git-push-aviso") && es_informativo("git-sin-remoto"));
    assert!(!es_informativo("bucle-hito") && !es_informativo("bucle-pendientes") && !es_informativo("git-sin-push"));
}

#[test]
fn sg218_aviso_estado_repo_fuera_de_repo_no_lanza_git() {
    use sentinela_base::salud::sync::en_repo_git;
    let dir = std::env::temp_dir().join(format!("sentinela-sg218-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    if std::fs::create_dir_all(&dir).is_err() { return; }
    if en_repo_git(&dir) { let _ = std::fs::remove_dir_all(&dir); return; }
    let sucio = dir.join("sucio.rs");
    if std::fs::write(&sucio, "fn x() {}").is_err() || !fijar_edad(&sucio, 3 * 3600) {
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    assert!(aviso_estado_repo(&dir).is_none(), "sin .git no hay aviso ni se lanza git");
    let Some(repo_dir) = repo("sg218") else { let _ = std::fs::remove_dir_all(&dir); return; };
    assert!(en_repo_git(&repo_dir), "un repo con .git si esta dentro de git");
    let sub = repo_dir.join("src");
    if std::fs::create_dir_all(&sub).is_ok() {
        assert!(en_repo_git(&sub), "una subcarpeta hereda el .git del ancestro");
    }
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&repo_dir);
}

#[test]
fn v145_resumen_todos_en_hilos_conserva_orden() {
    let (Some(a), Some(b)) = (repo("hilos-a"), repo("hilos-b")) else { return; };
    let sucio = b.join("viejo.rs");
    if std::fs::write(&sucio, "fn x() {}").is_err() || !fijar_edad(&sucio, 3 * 3600) {
        let _ = std::fs::remove_dir_all(&a);
        let _ = std::fs::remove_dir_all(&b);
        return;
    }
    let fantasma = std::env::temp_dir().join(format!("sentinela-problemas-fantasma-{}", std::process::id()));
    let raices = vec![("B".to_owned(), b.clone()), ("A".to_owned(), a.clone()), ("FANTASMA".to_owned(), fantasma)];
    let proyectos = resumen_todos(&raices, SystemTime::now());
    assert_eq!(proyectos.len(), 1, "{proyectos:?}");
    assert_eq!(proyectos[0].proyecto, "B");
    assert!(proyectos[0].hallazgos.iter().any(|h| h.detalle.contains("WIP de código >= 2 h")), "{:?}", proyectos[0].hallazgos);
    let _ = std::fs::remove_dir_all(&a);
    let _ = std::fs::remove_dir_all(&b);
}

#[test]
fn v197_resumen_config_lista_avisos_de_fichas() {
    use sentinela_base::ficha::Ficha;
    let Some(dir) = repo("config-avisos") else { return; };
    if std::fs::write(dir.join("Cargo.toml"), "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n").is_err() {
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    let Ok(ficha) = serde_json::from_str::<Ficha>(r#"{\"id\": \"demo\"}"#) else { let _ = std::fs::remove_dir_all(&dir); return; };
    let sin_ignores = |_: &str| Vec::<String>::new();
    let raices = vec![("demo".to_owned(), dir.clone())];
    let proyectos = resumen_config(&raices, &[ficha], &sin_ignores);
    assert_eq!(proyectos.len(), 1, "{proyectos:?}");
    let avisos: Vec<&str> = proyectos[0].hallazgos.iter().filter(|h| h.categoria == "config-AVISO").map(|h| h.detalle.as_str()).collect();
    assert!(avisos.iter().any(|d| d.contains("profile.dev")), "{avisos:?}");
    assert!(resumen_config(&raices, &[], &sin_ignores).is_empty(), "sin ficha no inventa avisos");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sg224_aviso_topes_protocolo_resume_roadmap_y_docs() {
    use sentinela_base::salud::sync::aviso_topes_protocolo;
    let Some(dir) = repo("sg224") else { return; };
    assert!(aviso_topes_protocolo(&dir).is_none(), "sin roadmap ni docs sobre tope: sin aviso");
    let largo = format!("## Pendientes\n\n{}", "- [ ] `SG-1` — **Tarea.**\n".repeat(900));
    if std::fs::write(dir.join("roadmap.md"), &largo).is_err() { let _ = std::fs::remove_dir_all(&dir); return; }
    let aviso = aviso_topes_protocolo(&dir).unwrap_or_default();
    assert!(aviso.contains("roadmap.md") && aviso.contains("tope 22000") && aviso.contains("sentinela problemas"), "{aviso}");
    if std::fs::create_dir_all(dir.join("docs")).is_err() { let _ = std::fs::remove_dir_all(&dir); return; }
    if std::fs::write(dir.join("docs/guia.md"), "x".repeat(18_001)).is_err() { let _ = std::fs::remove_dir_all(&dir); return; }
    let aviso = aviso_topes_protocolo(&dir).unwrap_or_default();
    assert!(aviso.contains("docs/guia.md") && aviso.contains("tope 18000"), "{aviso}");
    assert!(aviso.contains("no evalúa los topes"), "{aviso}");
    let _ = std::fs::remove_dir_all(&dir);
}
