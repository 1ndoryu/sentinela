use sentinela_base::salud::protocolo_area::{
    desincronia_d9, hallazgos, recientes_sobre_tope, revisar, ConfigProtocolo,
};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn base(nombre: &str) -> Option<(PathBuf, PathBuf, PathBuf)> {
    let raiz = std::env::temp_dir().join(format!("sentinela-protocolo-{nombre}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&raiz);
    let area = raiz.join("area");
    let casa = raiz.join("casa");
    if std::fs::create_dir_all(&area).is_err() || std::fs::create_dir_all(casa.join(".agents").join("skills")).is_err() {
        return None;
    }
    Some((raiz, area, casa))
}

fn escribir(ruta: &Path, contenido: &str) -> bool {
    if let Some(padre) = ruta.parent() {
        if std::fs::create_dir_all(padre).is_err() {
            return false;
        }
    }
    std::fs::write(ruta, contenido).is_ok()
}

#[test]
fn sg210e_agents_y_skill_sobre_tope_exceden() {
    let Some((raiz, area, casa)) = base("topes") else { return; };
    if !escribir(&area.join("AGENTS.md"), &"a".repeat(18_001)) { return; }
    if !escribir(&area.join("AGENTS-entornos.md"), "corto") { return; }
    if !escribir(&casa.join(".agents/skills/uno/SKILL.md"), &"b".repeat(18_001)) { return; }
    if !escribir(&casa.join(".agents/skills/dos/SKILL.md"), &"c".repeat(15_500)) { return; }
    let cfg = ConfigProtocolo::default();
    let filas = revisar(&area, &casa, &cfg);
    let ag = filas.iter().find(|f| f.nombre == "AGENTS.md").cloned();
    assert_eq!(ag.as_ref().map(|f| f.exceso), Some(1), "{filas:?}");
    let uno = filas.iter().find(|f| f.nombre == "skills/uno/SKILL.md").cloned();
    assert_eq!(uno.as_ref().map(|f| f.exceso), Some(1), "{filas:?}");
    let dos = filas.iter().find(|f| f.nombre == "skills/dos/SKILL.md").cloned();
    assert!(dos.as_ref().is_some_and(|f| f.aviso(cfg.aviso) && !f.excede()), "{filas:?}");
    let excesos = hallazgos(&filas);
    assert_eq!(excesos.len(), 2, "{excesos:?}");
    assert!(excesos.iter().all(|(c, d)| c == "protocolo-area" && d.contains("exceso +1")), "{excesos:?}");
    let _ = std::fs::remove_dir_all(&raiz);
}

#[test]
fn sg210e_techo_motivado_pasa_y_bloquea_al_crecer() {
    let Some((raiz, area, casa)) = base("techo") else { return; };
    let cfg = ConfigProtocolo {
        excepciones: vec![("AGENTS.md".to_owned(), 200), ("pc-control".to_owned(), 300)],
        ..ConfigProtocolo::default()
    };
    if !escribir(&area.join("AGENTS.md"), &"a".repeat(200)) { return; }
    if !escribir(&casa.join(".agents/skills/pc-control/SKILL.md"), &"b".repeat(300)) { return; }
    let filas = revisar(&area, &casa, &cfg);
    assert!(hallazgos(&filas).is_empty(), "el techo motivado deja pasar: {filas:?}");
    assert!(filas.iter().all(|f| f.excepcion), "{filas:?}");
    if !escribir(&area.join("AGENTS.md"), &"a".repeat(201)) { return; }
    if !escribir(&casa.join(".agents/skills/pc-control/SKILL.md"), &"b".repeat(301)) { return; }
    let filas = revisar(&area, &casa, &cfg);
    let excesos = hallazgos(&filas);
    assert_eq!(excesos.len(), 2, "{filas:?}");
    assert!(excesos.iter().all(|(_, d)| d.contains("exceso +1") && d.contains("techo motivado")), "{excesos:?}");
    let _ = std::fs::remove_dir_all(&raiz);
}

#[test]
fn sg210e_d9_desincronia_avisa() {
    let Some((raiz, area, casa)) = base("d9") else { return; };
    let detalle = "## D9. Skills\n\n- `sentinela` — ok\n- `fantasma` — falta\n\n## D10. Otra\n\n- `no-cuenta` — fuera de D9\n";
    if !escribir(&area.join("AGENTS-detalle.md"), detalle) { return; }
    if !escribir(&casa.join(".agents/skills/sentinela/SKILL.md"), "s") { return; }
    if !escribir(&casa.join(".agents/skills/sobrante/SKILL.md"), "t") { return; }
    let avisos = desincronia_d9(&area, &casa);
    let texto = avisos.iter().map(|(_, d)| d.as_str()).collect::<Vec<_>>().join(" | ");
    assert_eq!(avisos.len(), 2, "{texto}");
    assert!(texto.contains("fantasma"), "{texto}");
    assert!(texto.contains("sobrante"), "{texto}");
    assert!(!texto.contains("no-cuenta"), "fuera de D9 no cuenta: {texto}");
    assert!(!texto.contains("`sentinela`"), "sentinela está en ambos: {texto}");
    let _ = std::fs::remove_dir_all(&raiz);
}

#[test]
fn sg210e_recientes_sobre_tope_solo_archivos_tocados() {
    let Some((raiz, area, casa)) = base("reciente") else { return; };
    if !escribir(&area.join("AGENTS.md"), &"a".repeat(18_100)) { return; }
    let cfg = ConfigProtocolo::default();
    let recientes = recientes_sobre_tope(&area, &casa, &cfg, SystemTime::now());
    assert_eq!(recientes.len(), 1, "{recientes:?}");
    assert!(recientes[0].1.contains("AGENTS.md") && recientes[0].1.contains("exceso +100"), "{recientes:?}");
    let ahora = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let viejo = UNIX_EPOCH + Duration::from_secs(ahora.saturating_sub(3600));
    if let Ok(archivo) = std::fs::OpenOptions::new().write(true).open(area.join("AGENTS.md")) {
        let _ = archivo.set_modified(viejo);
    }
    let recientes = recientes_sobre_tope(&area, &casa, &cfg, SystemTime::now());
    assert!(recientes.is_empty(), "un archivo viejo ya sobre tope no frena el finish: {recientes:?}");
    let _ = std::fs::remove_dir_all(&raiz);
}

/// SG-215: `[protocolo.bucle]` se lee de la tabla del protocolo; vacío o ausente cae al defecto.
#[test]
fn sg215_config_bucle_desde_tabla_y_defectos() {
    use sentinela_base::salud::protocolo_area::ConfigBucle;
    let d = ConfigBucle::default();
    assert_eq!(d.carpeta, "Agente/documentacion");
    assert_eq!(d.seccion, "Registro de vueltas");
    assert_eq!(d.prefijo_vuelta, "V");
    assert_eq!(d.columna_eje, vec!["eje".to_owned(), "foco".to_owned()]);
    let Ok(v) = toml::from_str::<toml::Value>("[bucle]\ncarpeta = \"docs\"\nseccion = \"Vueltas\"\ncolumna_eje = \"eje\"\nprefijo_vuelta = \"R\"\nmarca_ok = \"\"\nmarcas_espera = [\"en pausa\"]\n") else { return; };
    let cfg = ConfigProtocolo::desde_tabla(&v);
    assert_eq!(cfg.bucle.carpeta, "docs");
    assert_eq!(cfg.bucle.seccion, "Vueltas");
    assert_eq!(cfg.bucle.columna_eje, vec!["eje".to_owned()]);
    assert_eq!(cfg.bucle.prefijo_vuelta, "R");
    assert_eq!(cfg.bucle.marca_ok, "monocultivo-ok", "vacío cae al defecto");
    assert_eq!(cfg.bucle.marcas_espera, vec!["en pausa".to_owned()]);
    assert_eq!(cfg.bucle.roadmap, "roadmap.md");
    assert_eq!(cfg.agents_max, ConfigProtocolo::default().agents_max);
}
