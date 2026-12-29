use super::*;

fn git_sale(dir: &Path, args: &[&str]) -> bool {
    Command::new("git").arg("-C").arg(dir).args(args).output().is_ok_and(|s| s.status.success())
}

fn git_texto(dir: &Path, args: &[&str]) -> String {
    Command::new("git").arg("-C").arg(dir).args(args).output()
        .map(|s| String::from_utf8_lossy(&s.stdout).into_owned()).unwrap_or_default()
}

/// Área, casa y espejo de mentira en un temporal: nada de tocar los del usuario.
struct Taller {
    raiz: PathBuf,
    area: PathBuf,
    casa: PathBuf,
    espejo: PathBuf,
}

impl Taller {
    fn nuevo(nombre: &str) -> Self {
        let raiz = std::env::temp_dir().join(format!("sentinela-respaldo-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz); // limpieza de una corrida anterior de la prueba
        let area = raiz.join("area");
        let casa = raiz.join("casa");
        let espejo = raiz.join("espejo");
        let _ = std::fs::create_dir_all(&area);
        let _ = std::fs::create_dir_all(casa.join(".agents").join("skills").join("demo"));
        let _ = std::fs::create_dir_all(&espejo);
        Self { raiz, area, casa, espejo }
    }

    fn escribir(&self, ruta: &Path, texto: &str) -> anyhow::Result<()> {
        if let Some(padre) = ruta.parent() { std::fs::create_dir_all(padre)?; }
        std::fs::write(ruta, texto)?;
        Ok(())
    }

    fn bare(&self, nombre: &str) -> String {
        let bare = self.raiz.join(format!("{nombre}.git"));
        assert!(git_sale(&self.raiz, &["init", "--bare", "-q", "-b", "main", &bare.to_string_lossy()]), "git init --bare");
        bare.to_string_lossy().into_owned()
    }

    fn commits(&self, repo: &Path) -> usize {
        git_texto(repo, &["rev-list", "--count", "HEAD"]).trim().parse().unwrap_or(0)
    }

    fn cfg(&self, protocolo: Option<&str>, agentes: Option<&str>) -> RespaldoDocs {
        RespaldoDocs {
            activo: true,
            repo_protocolo: protocolo.map(str::to_owned),
            repo_agentes: agentes.map(str::to_owned),
            dir_espejo: self.espejo.to_string_lossy().into_owned(),
        }
    }

    fn espejo_de(&self, url: &str) -> PathBuf {
        self.espejo.join(nombre_clon(url))
    }

    fn privacidad_limpia(&self) -> Option<PathBuf> {
        Some(self.raiz.join("sin-privacidad.toml"))
    }

    fn op_protocolo(&self) -> Opciones {
        Opciones { solo_protocolo: true, privacidad: self.privacidad_limpia(), ..Default::default() }
    }
}

impl Drop for Taller {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.raiz); // limpieza del temporal de la prueba
    }
}

#[test]
fn sg210f_sin_cambios_no_comitea_y_cambio_da_delta_exacto() -> anyhow::Result<()> {
    let t = Taller::nuevo("cambios");
    let agents = t.area.join("AGENTS.md");
    t.escribir(&agents, "hola\n")?;
    t.escribir(&t.area.join("AGENTS-detalle.md"), "detalle\n")?;
    t.escribir(&t.area.join("AGENTS-entornos.md"), "ent\n")?;
    let skill = t.casa.join(".agents").join("skills").join("demo").join("SKILL.md");
    t.escribir(&skill, "skill\n")?;
    let bare = t.bare("protocolo");
    let cfg = t.cfg(Some(&bare), None);
    let op = t.op_protocolo();
    assert_eq!(ejecutar(&cfg, &t.area, &t.casa, &op), 0);
    assert_eq!(t.commits(Path::new(&bare)), 1);
    let asunto = git_texto(Path::new(&bare), &["log", "-1", "--format=%s"]);
    assert!(asunto.starts_with("chore(respaldo): "), "{asunto}");
    assert!(asunto.contains("protocolo/AGENTS.md (+5 chars)"), "{asunto}");
    assert!(asunto.contains("skills/demo/SKILL.md (+6 chars)"), "{asunto}");
    // Sin cambios: no hay commit nuevo ni en el espejo ni en el remoto.
    assert_eq!(ejecutar(&cfg, &t.area, &t.casa, &op), 0);
    assert_eq!(t.commits(Path::new(&bare)), 1);
    // Cambio en AGENTS.md: delta exacto (+6) y push.
    t.escribir(&agents, "hola mundo\n")?;
    assert_eq!(ejecutar(&cfg, &t.area, &t.casa, &op), 0);
    assert_eq!(t.commits(Path::new(&bare)), 2);
    let asunto = git_texto(Path::new(&bare), &["log", "-1", "--format=%s"]);
    assert_eq!(asunto.trim(), "chore(respaldo): protocolo/AGENTS.md (+6 chars)");
    assert_eq!(git_texto(Path::new(&bare), &["show", "HEAD:protocolo/AGENTS.md"]), "hola mundo\n");
    // Cambio en una skill y encogido: deltas negativos.
    t.escribir(&skill, "s\n")?;
    t.escribir(&agents, "x\n")?;
    assert_eq!(ejecutar(&cfg, &t.area, &t.casa, &op), 0);
    assert_eq!(t.commits(Path::new(&bare)), 3);
    let asunto = git_texto(Path::new(&bare), &["log", "-1", "--format=%s"]);
    assert!(asunto.contains("protocolo/AGENTS.md (-9 chars)"), "{asunto}");
    assert!(asunto.contains("skills/demo/SKILL.md (-4 chars)"), "{asunto}");
    Ok(())
}

#[test]
fn sg210f_secreto_bloquea_y_ruta_de_usuario_no() -> anyhow::Result<()> {
    let t = Taller::nuevo("secreto");
    let agents = t.area.join("AGENTS.md");
    t.escribir(&agents, "hola\n")?;
    t.escribir(&t.area.join("AGENTS-detalle.md"), "detalle\n")?;
    t.escribir(&t.area.join("AGENTS-entornos.md"), "ent\n")?;
    let bare = t.bare("protocolo");
    let cfg = t.cfg(Some(&bare), None);
    let op = t.op_protocolo();
    assert_eq!(ejecutar(&cfg, &t.area, &t.casa, &op), 0);
    // Un secreto asignado bloquea: ni commit ni push, el espejo queda como estaba.
    let secreto = format!("hola\napi_{} = \"{}\"\n", "key", "a1b2c3d4e5f6g7h8i9j0");
    t.escribir(&agents, &secreto)?;
    assert_eq!(ejecutar(&cfg, &t.area, &t.casa, &op), 1);
    assert_eq!(t.commits(Path::new(&bare)), 1);
    let espejo = t.espejo_de(&bare);
    assert_eq!(t.commits(&espejo), 1);
    assert_eq!(std::fs::read_to_string(espejo.join("protocolo").join("AGENTS.md")).unwrap_or_default(), "hola\n");
    assert_eq!(git_texto(&espejo, &["status", "--porcelain"]).trim(), "");
    // La ruta de usuario no bloquea: el repo es privado y los docs del protocolo la llevan por diseño.
    let ruta = format!("hola\nraíz = \"C:{b}Users{b}persona{b}Documentos\"\n", b = '\\');
    t.escribir(&agents, &ruta)?;
    assert_eq!(ejecutar(&cfg, &t.area, &t.casa, &op), 0);
    assert_eq!(t.commits(Path::new(&bare)), 2);
    Ok(())
}

#[test]
fn sg210f_fallo_de_remoto_conserva_commit_local_y_reintenta() -> anyhow::Result<()> {
    let t = Taller::nuevo("remoto");
    let agents = t.area.join("AGENTS.md");
    t.escribir(&agents, "uno\n")?;
    t.escribir(&t.area.join("AGENTS-detalle.md"), "detalle\n")?;
    t.escribir(&t.area.join("AGENTS-entornos.md"), "ent\n")?;
    let bare = t.bare("protocolo");
    let cfg = t.cfg(Some(&bare), None);
    let op = t.op_protocolo();
    assert_eq!(ejecutar(&cfg, &t.area, &t.casa, &op), 0);
    let espejo = t.espejo_de(&bare);
    // El remoto desaparece: el commit queda en el espejo local y no se rompe el flujo.
    std::fs::remove_dir_all(&bare)?;
    t.escribir(&agents, "dos\n")?;
    assert_eq!(ejecutar(&cfg, &t.area, &t.casa, &op), 0);
    assert_eq!(t.commits(&espejo), 2);
    assert_eq!(commits_sin_empujar(&espejo), 1);
    // Sin cambios en la fuente, la siguiente pasada empuja lo pendiente cuando vuelve el remoto.
    assert!(git_sale(&t.raiz, &["init", "--bare", "-q", "-b", "main", &bare]), "recrear bare");
    assert_eq!(ejecutar(&cfg, &t.area, &t.casa, &op), 0);
    assert_eq!(commits_sin_empujar(&espejo), 0);
    assert_eq!(t.commits(Path::new(&bare)), 2);
    Ok(())
}

#[test]
fn sg210f_proyecto_copia_solo_docs_vivos_y_publica() -> anyhow::Result<()> {
    let t = Taller::nuevo("proyecto");
    let base = t.area.join("proy");
    for (rel, texto) in [
        ("roadmap.md", "roadmap\n"),
        ("Agente/documentacion/bucle-x-2026-12-29.md", "bitácora\n"),
        ("Agente/documentacion/otro.md", "no\n"),
        ("Agente/documentacion/backup-bucle-x.md", "backup\n"),
        ("Agente/documentacion/bucle-x.png", "binario\n"),
        ("Agente/planes/plan-a.md", "plan\n"),
        ("Agente/planes/backup-plan.md", "backup\n"),
        ("Agente/planes/nota.txt", "texto\n"),
        ("Agente/planes/completados/plan-viejo.md", "viejo\n"),
        ("Agente/lecciones/lecciones-aprendidas.md", "lección\n"),
        ("Agente/prevencion/prevencion-x.md", "prevención\n"),
    ] {
        t.escribir(&base.join(rel), texto)?;
    }
    let archivos = archivos_proyecto(&t.area, "proy")?;
    let rels: Vec<&str> = archivos.iter().map(|(_, r)| r.as_str()).collect();
    assert_eq!(rels, vec![
        "proyectos/proy/roadmap.md",
        "proyectos/proy/Agente/documentacion/bucle-x-2026-12-29.md",
        "proyectos/proy/Agente/planes/plan-a.md",
        "proyectos/proy/Agente/lecciones/lecciones-aprendidas.md",
        "proyectos/proy/Agente/prevencion/prevencion-x.md",
    ]);
    assert!(archivos_proyecto(&t.area, "../fuera").is_err());
    assert!(archivos_proyecto(&t.area, "no-existe").is_err());
    let bare = t.bare("agentes");
    let cfg = t.cfg(None, Some(&bare));
    let op = Opciones { proyecto: Some("proy".to_owned()), privacidad: t.privacidad_limpia(), ..Default::default() };
    assert_eq!(ejecutar(&cfg, &t.area, &t.casa, &op), 0);
    let rastreados = git_texto(Path::new(&bare), &["ls-tree", "-r", "--name-only", "HEAD"]);
    assert!(rastreados.contains("proyectos/proy/roadmap.md"), "{rastreados}");
    assert!(rastreados.contains("proyectos/proy/Agente/documentacion/bucle-x-2026-12-29.md"), "{rastreados}");
    for fuera in ["otro.md", "backup", "completados", ".png", "nota.txt"] {
        assert!(!rastreados.contains(fuera), "no debía entrar {fuera}: {rastreados}");
    }
    // Un archivo que desaparece de la fuente se borra del respaldo.
    std::fs::remove_file(base.join("Agente").join("planes").join("plan-a.md"))?;
    assert_eq!(ejecutar(&cfg, &t.area, &t.casa, &op), 0);
    let rastreados = git_texto(Path::new(&bare), &["ls-tree", "-r", "--name-only", "HEAD"]);
    assert!(!rastreados.contains("plan-a.md"), "{rastreados}");
    let asunto = git_texto(Path::new(&bare), &["log", "-1", "--format=%s"]);
    assert!(asunto.contains("proyectos/proy/Agente/planes/plan-a.md (-5 chars)"), "{asunto}");
    Ok(())
}

#[test]
fn sg210f_dry_run_no_toca_el_espejo_y_desactivado_no_hace_nada() -> anyhow::Result<()> {
    let t = Taller::nuevo("dry");
    let agents = t.area.join("AGENTS.md");
    t.escribir(&agents, "hola\n")?;
    t.escribir(&t.area.join("AGENTS-detalle.md"), "detalle\n")?;
    t.escribir(&t.area.join("AGENTS-entornos.md"), "ent\n")?;
    let bare = t.bare("protocolo");
    let cfg = t.cfg(Some(&bare), None);
    // Desactivado sin dry-run: no clona ni escribe nada.
    let apagado = RespaldoDocs { activo: false, ..t.cfg(Some(&bare), None) };
    let normal = t.op_protocolo();
    assert_eq!(ejecutar(&apagado, &t.area, &t.casa, &normal), 0);
    assert!(!t.espejo_de(&bare).exists(), "desactivado no crea el espejo");
    // Dry-run: clona para comparar pero no comitea ni empuja.
    let mut op = t.op_protocolo();
    op.dry_run = true;
    assert_eq!(ejecutar(&cfg, &t.area, &t.casa, &op), 0);
    assert_eq!(t.commits(Path::new(&bare)), 0, "dry-run no comitea ni empuja");
    assert_eq!(t.commits(&t.espejo_de(&bare)), 0);
    Ok(())
}

#[test]
fn sg210f_nombre_de_clon_y_asunto_compacto() {
    assert_eq!(nombre_clon("https://github.com/uno/agentes-respaldo.git"), "agentes-respaldo");
    assert_eq!(nombre_clon("C:/tmp/x/area.git"), "area");
    assert_eq!(nombre_clon("https://github.com/uno/repo/"), "repo");
    let cambios: Vec<Cambio> = (0..10).map(|i| Cambio {
        rel: format!("protocolo/f{i}.md"),
        nuevo: Some(vec![b'a'; i + 1]),
        viejo: None,
    }).collect();
    let (asunto, cuerpo) = asunto_y_cuerpo(&cambios);
    assert!(asunto.starts_with("chore(respaldo): protocolo/f0.md (+1 chars)"), "{asunto}");
    assert!(asunto.ends_with("… y 2 más"), "{asunto}");
    assert_eq!(cuerpo.lines().count(), 10);
    assert!(cuerpo.contains("- protocolo/f9.md: 0 → 10 chars (+10)"), "{cuerpo}");
}
