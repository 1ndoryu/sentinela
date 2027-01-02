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
        ("roadmap".to_owned(), "22001 caracteres (tope 22000); compacta".to_owned()),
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
fn sg210b_bucle_hito_y_pendientes_bloquean_el_cierre() {
    let asuntos = vec![
        ("bucle-hito".to_owned(), "8 vueltas sin Hito de Contraste (tope 8) en Agente/documentacion/bucle-x.md: ejecuta el hito antes de abrir otra vuelta".to_owned()),
        ("bucle-monocultivo".to_owned(), "recordatorio: 3 vueltas seguidas en el eje `guardia-y-anti-slop` (recomendado máx. 2): si puedes, cambia de eje; si repetir es lo correcto, anota `monocultivo-ok: <razón>` en la fila y sigue — el bucle se adapta a la necesidad (Agente/documentacion/bucle-x.md)".to_owned()),
        ("bucle-pendientes".to_owned(), "SG-210 sin citar en las últimas 3 vueltas cerradas de Agente/documentacion/bucle-x.md; cita o cierra uno en la próxima vuelta".to_owned()),
    ];
    let bloquean = asuntos_que_bloquean(&asuntos, &["src/main.rs".to_owned()]);
    let categorias: Vec<&str> = bloquean.iter().map(|(c, _)| c.as_str()).collect();
    assert_eq!(categorias, vec!["bucle-hito", "bucle-pendientes"], "SG-214: el monocultivo es recordatorio y no bloquea: {bloquean:?}");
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
    use sentinela_base::salud::wip::{RamaSinIntegrar, UMBRAL_RAMA_SEGUNDOS};
    let huerfana = |n: &str| RamaSinIntegrar { nombre: n.to_owned(), edad_segundos: UMBRAL_RAMA_SEGUNDOS + 1 };
    let activa = |n: &str| RamaSinIntegrar { nombre: n.to_owned(), edad_segundos: 60 };
    assert_eq!(ramas_sueltas_huerfanas(&[huerfana("feature/x")], "main"), vec!["feature/x".to_owned()]);
    assert!(ramas_sueltas_huerfanas(&[huerfana("main")], "main").is_empty());
    assert!(ramas_sueltas_huerfanas(&[huerfana("rescate/algo")], "main").is_empty());
    assert!(ramas_sueltas_huerfanas(&[activa("gh/py-core")], "main").is_empty(), "una rama activa de otra sesion no bloquea");
    assert_eq!(
        ramas_sueltas_huerfanas(&[activa("gh/py-core"), huerfana("vieja/x")], "main"),
        vec!["vieja/x".to_owned()]
    );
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

#[test]
fn sg210c_git_sin_push_y_worktrees_bloquean_el_cierre() {
    let asuntos = vec![
        ("git-sin-push".to_owned(), "5 commits locales sin empujar (ahead 5, tope 5): haz `git push` antes de abrir otra vuelta".to_owned()),
        ("git".to_owned(), "worktrees huérfanos (>= 12 h: integrar o archivar con git bundle y borrar): C:/tmp/x (13 h)".to_owned()),
        ("git".to_owned(), "2 archivos de código sin comitear (WIP real)".to_owned()),
        ("git-push-aviso".to_owned(), "3 commits locales sin empujar (aviso desde 3): empuja pronto".to_owned()),
        ("git-sin-remoto".to_owned(), "9 commits locales y el repo no tiene remoto: añade uno y empuja (no bloquea)".to_owned()),
    ];
    let bloquean = asuntos_que_bloquean(&asuntos, &["src/main.rs".to_owned()]);
    let categorias: Vec<&str> = bloquean.iter().map(|(c, _)| c.as_str()).collect();
    assert_eq!(categorias, vec!["git-sin-push", "git"], "{bloquean:?}");
    assert!(bloquean[1].1.starts_with("worktrees huérfanos"), "{bloquean:?}");
}

#[test]
fn md_largo_y_planes_comparan_la_ruta_exacta() {
    let asuntos = vec![
        ("md-largo".to_owned(), "data/referencias-cli/grok-cli/README.md: 19277 caracteres (tope 18000); compacta".to_owned()),
        ("planes".to_owned(), "plan sin actualizar hace 9 días: Agente/planes/plan-x.md (revisar)".to_owned()),
    ];
    // Un README.md raíz o un plan-x.md suelto tocados no bloquean por un hallazgo de otra carpeta.
    assert!(asuntos_que_bloquean(&asuntos, &["README.md".to_owned()]).is_empty());
    assert!(asuntos_que_bloquean(&asuntos, &["plan-x.md".to_owned()]).is_empty());
    // La ruta exacta del hallazgo sí bloquea.
    let largo = asuntos_que_bloquean(&asuntos, &["data/referencias-cli/grok-cli/README.md".to_owned()]);
    assert_eq!(largo.len(), 1, "{largo:?}");
    let plan = asuntos_que_bloquean(&asuntos, &["Agente/planes/plan-x.md".to_owned()]);
    assert_eq!(plan.len(), 1, "{plan:?}");
}

/// Un commit de docs + `sentinela.toml` tras código ya publicado no exige sello: la config no
/// tiene fuentes que analizar (V140) y lo publicado ya pasó el hook. El lockfile sin subir
/// tampoco escala porque no es una fuente analizable.
#[test]
fn config_sin_fuentes_no_escala_por_commits_remotos() {
    let dir = std::env::temp_dir().join(format!("sentinela-close-config-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    if std::fs::create_dir_all(dir.join("src")).is_err() { return; }
    let git = |args: &[&str]| Command::new("git").arg("-C").arg(&dir).args(args).output();
    let commit = |args: &[&str]| {
        let mut v = vec!["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "-m"];
        v.extend_from_slice(args);
        git(&v)
    };
    if git(&["init", "-q", "-b", "main"]).is_err()
        || std::fs::write(dir.join("src/a.rs"), "pub fn a() {}\n").is_err()
        || git(&["add", "src/a.rs"]).is_err() || commit(&["base"]).is_err()
        || git(&["update-ref", "refs/remotes/origin/main", "HEAD"]).is_err()
        || std::fs::write(dir.join("Cargo.lock"), "# lock\n").is_err()
        || git(&["add", "Cargo.lock"]).is_err() || commit(&["lock"]).is_err()
        || std::fs::write(dir.join("sentinela.toml"), "[reglas]\n").is_err()
        || std::fs::write(dir.join("roadmap.md"), "# roadmap\n").is_err()
        || git(&["add", "sentinela.toml", "roadmap.md"]).is_err() || commit(&["docs y config"]).is_err()
    {
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    let stack = Stack { rust: true, front: false, ..Stack::default() };
    let rutas = vec!["sentinela.toml".to_owned(), "roadmap.md".to_owned()];
    let nivel = resolver_nivel_cierre(&dir, "proyecto", &rutas, "HEAD~1..HEAD", &stack, "1.0.0");
    assert_eq!(nivel, Nivel::Docs, "config y docs sin fuentes no deben pedir sello");
    let _ = std::fs::remove_dir_all(&dir);
}

/// SG-3 se conserva: un commit de docs después de código sin subir sigue exigiendo el nivel del código.
#[test]
fn docs_despues_de_codigo_sin_subir_sigue_pidiendo_sello() {
    let dir = std::env::temp_dir().join(format!("sentinela-close-sg3-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    if std::fs::create_dir_all(dir.join("src")).is_err() { return; }
    let git = |args: &[&str]| Command::new("git").arg("-C").arg(&dir).args(args).output();
    let commit = |args: &[&str]| {
        let mut v = vec!["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "-m"];
        v.extend_from_slice(args);
        git(&v)
    };
    if git(&["init", "-q", "-b", "main"]).is_err()
        || std::fs::write(dir.join("README.md"), "base\n").is_err()
        || git(&["add", "README.md"]).is_err() || commit(&["base"]).is_err()
        || std::fs::write(dir.join("src/a.rs"), "pub fn a() {}\n").is_err()
        || git(&["add", "src/a.rs"]).is_err() || commit(&["codigo"]).is_err()
        || std::fs::write(dir.join("roadmap.md"), "# roadmap\n").is_err()
        || git(&["add", "roadmap.md"]).is_err() || commit(&["docs"]).is_err()
    {
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    let stack = Stack { rust: true, front: false, ..Stack::default() };
    let rutas = vec!["roadmap.md".to_owned()];
    let nivel = resolver_nivel_cierre(&dir, "proyecto", &rutas, "HEAD~1..HEAD", &stack, "1.0.0");
    assert_ne!(nivel, Nivel::Docs, "el código sin subir debe seguir exigiendo sello");
    let _ = std::fs::remove_dir_all(&dir);
}

fn sello_v210(nivel: Nivel, etapas: &[sentinela_alcance::nivel::Etapa]) -> cache::Sello {
    cache::Sello {
        huella: "f".repeat(64), commit: "c".into(), rama: "main".into(), nivel,
        etapas: etapas.to_vec(), version: "1.0.0".into(), registrado: "unix:0".into(),
    }
}

/// V210: el nivel que un sello cubre sale de sus etapas, no de su campo `nivel`.
#[test]
fn v210_nivel_cubierto_sale_de_las_etapas() {
    use sentinela_alcance::nivel::Etapa;
    let rust = Stack { rust: true, front: false, ..Stack::default() };
    // Caso V209: `check --all` deja `nivel: completo` sobre las etapas de `rust-rapido`.
    let mixto = sello_v210(Nivel::Completo, &[Etapa::Analisis, Etapa::CargoCheck, Etapa::TestsCrate]);
    assert_eq!(nivel_cubierto(&mixto, &rust, "1.0.0"), Some(Nivel::RustRapido));
    // Completo de verdad: `clippy` y `suite-completa` cubren `cargo-check` y `tests-crate`.
    let completo = sello_v210(Nivel::Completo, &[Etapa::Analisis, Etapa::Clippy, Etapa::SuiteCompleta]);
    assert_eq!(nivel_cubierto(&completo, &rust, "1.0.0"), Some(Nivel::Completo));
    // Solo análisis no cubre ningún nivel de código en Rust; otra versión no cubre nada.
    let solo_analisis = sello_v210(Nivel::Completo, &[Etapa::Analisis]);
    assert_eq!(nivel_cubierto(&solo_analisis, &rust, "1.0.0"), None);
    assert_eq!(nivel_cubierto(&mixto, &rust, "0.2.0"), None);
    // Con front en el stack, `tsc` cubre `front-rapido`, no `rust-rapido`.
    let con_front = Stack { rust: true, front: true, ..Stack::default() };
    let front = sello_v210(Nivel::FrontRapido, &[Etapa::Analisis, Etapa::Tsc]);
    assert_eq!(nivel_cubierto(&front, &con_front, "1.0.0"), Some(Nivel::FrontRapido));
}

/// V210: con el último commit de solo docs y `main` ya pusheada, un sello `completo` que solo
/// tiene etapas de `rust-rapido` (lo deja `check --all`) cubre el cierre como `rust-rapido` en
/// vez de caer a `Docs` y responder «sin sello».
#[test]
fn v210_sello_completo_con_etapas_rapidas_cubre_el_cierre_de_docs() {
    use sentinela_alcance::nivel::Etapa;
    let dir = std::env::temp_dir().join(format!("sentinela-close-v210-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    if std::fs::create_dir_all(dir.join("src")).is_err() { return; }
    let git = |args: &[&str]| Command::new("git").arg("-C").arg(&dir).args(args).output();
    let commit = |args: &[&str]| {
        let mut v = vec!["-c", "user.email=t@t", "-c", "user.name=t", "commit", "-q", "-m"];
        v.extend_from_slice(args);
        git(&v)
    };
    if git(&["init", "-q", "-b", "main"]).is_err()
        || std::fs::write(dir.join("README.md"), "base\n").is_err()
        || std::fs::write(dir.join("src/a.rs"), "pub fn a() {}\n").is_err()
        || git(&["add", "README.md", "src/a.rs"]).is_err() || commit(&["base"]).is_err()
        || git(&["update-ref", "refs/remotes/origin/main", "HEAD"]).is_err()
        || std::fs::write(dir.join("roadmap.md"), "# roadmap\n").is_err()
        || git(&["add", "roadmap.md"]).is_err() || commit(&["docs"]).is_err()
    {
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }
    let version = "1.0.0";
    let proyecto = format!("sentinela-cierre-v210-{}", std::process::id());
    let huella = match Huella::calcular(&dir, version) {
        Ok(h) => h,
        Err(_) => { let _ = std::fs::remove_dir_all(&dir); return; }
    };
    // Secuencia V209: `sentinela test` firma `rust-rapido` y `check --all` sube `nivel` a
    // `completo` añadiendo solo `analisis`.
    let _ = cache::anotar(&proyecto, &huella.valor, &huella.commit, "main", Nivel::RustRapido,
        &[Etapa::Analisis, Etapa::CargoCheck, Etapa::TestsCrate], version);
    let _ = cache::anotar(&proyecto, &huella.valor, &huella.commit, "main", Nivel::Completo,
        &[Etapa::Analisis], version);
    let stack = Stack { rust: true, front: false, ..Stack::default() };
    let rutas = vec!["roadmap.md".to_owned()];
    let nivel = resolver_nivel_cierre(&dir, &proyecto, &rutas, "HEAD~1..HEAD", &stack, version);
    let _ = std::fs::remove_dir_all(cache::carpeta(&proyecto));
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(nivel, Nivel::RustRapido, "el sello cubre rust-rapido aunque su nivel diga completo");
}
