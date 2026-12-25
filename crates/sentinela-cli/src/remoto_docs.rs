//! Descubrimiento de archivos para `docs-sync`: protocolos del área y todas las skills instaladas.

/// SG-62: archivos que `docs-sync` copia del portátil al taller: protocolos del área y todas
/// las skills instaladas en `~/.agents/skills` (sin cachés ni artefactos de build).
pub(crate) fn archivos_docs_sync(area: &std::path::Path, casa: &std::path::Path) -> Vec<(std::path::PathBuf, String)> {
    let area = area.canonicalize().unwrap_or_else(|_| area.to_path_buf());
    let casa = casa.canonicalize().unwrap_or_else(|_| casa.to_path_buf());
    let mut archivos: Vec<(std::path::PathBuf, String)> = Vec::new();
    for nombre in ["AGENTS.md", "AGENTS-detalle.md", "AGENTS-entornos.md"] {
        archivos.push((area.join(nombre), format!("$HOME/taller/{nombre}")));
    }
    let skills = casa.join(".agents").join("skills");
    if skills.is_dir() {
        let mut de_skills = Vec::new();
        archivos_skill(&skills, &skills, &mut de_skills);
        de_skills.sort_by(|a, b| a.1.cmp(&b.1));
        archivos.extend(de_skills);
    }
    archivos
}

fn archivos_skill(base: &std::path::Path, dir: &std::path::Path, out: &mut Vec<(std::path::PathBuf, String)>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut entradas: Vec<_> = rd.flatten().collect();
    entradas.sort_by_key(|e| e.file_name());
    for e in entradas {
        let ruta = e.path();
        let nombre = e.file_name().to_string_lossy().into_owned();
        if matches!(nombre.as_str(), "__pycache__" | ".git" | "node_modules" | "target") || nombre.ends_with(".pyc") { continue; }
        if ruta.is_dir() {
            archivos_skill(base, &ruta, out);
        } else if ruta.is_file() {
            let rel = ruta.strip_prefix(base).unwrap_or(&ruta).to_string_lossy().replace('\\', "/");
            out.push((ruta, format!("$HOME/.agents/skills/{rel}")));
        }
    }
}

#[cfg(test)]
mod pruebas {
    #[test]
    fn docs_sync_incluye_todas_las_skills_y_excluye_cache() {
        let base = std::env::temp_dir().join(format!("sentinela-docs-sync-{}", std::process::id()));
        let area = base.join("area");
        let casa = base.join("casa");
        let skills = casa.join(".agents").join("skills");
        for (ruta, texto) in [
            (area.join("AGENTS.md"), "a"),
            (area.join("AGENTS-detalle.md"), "b"),
            (area.join("AGENTS-entornos.md"), "c"),
            (skills.join("sentinela").join("SKILL.md"), "s"),
            (skills.join("auditar-flujo-taller").join("SKILL.md"), "a"),
            (skills.join("auditar-flujo-taller").join("scripts").join("historial.py"), "h"),
            (skills.join("bucle-mejora").join("SKILL.md"), "b"),
            (skills.join("auditar-flujo-taller").join("scripts").join("__pycache__").join("x.pyc"), "x"),
        ] {
            if let Some(padre) = ruta.parent() { let _ = std::fs::create_dir_all(padre); }
            let _ = std::fs::write(&ruta, texto);
        }
        let archivos = super::archivos_docs_sync(&area, &casa);
        let destinos: Vec<&str> = archivos.iter().map(|(_, d)| d.as_str()).collect();
        assert!(destinos.contains(&"$HOME/.agents/skills/sentinela/SKILL.md"));
        assert!(destinos.contains(&"$HOME/.agents/skills/auditar-flujo-taller/SKILL.md"));
        assert!(destinos.contains(&"$HOME/.agents/skills/auditar-flujo-taller/scripts/historial.py"));
        assert!(destinos.contains(&"$HOME/.agents/skills/bucle-mejora/SKILL.md"));
        assert!(destinos.contains(&"$HOME/taller/AGENTS-detalle.md"));
        assert!(!destinos.iter().any(|d| d.ends_with(".pyc")), "no debe copiar __pycache__: {destinos:?}");
        assert_eq!(archivos.len(), 3 + 4);
        let _ = std::fs::remove_dir_all(&base);
    }
}
