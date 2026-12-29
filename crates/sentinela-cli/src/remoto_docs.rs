//! Descubrimiento de archivos para `docs-sync`: protocolos del área y todas las skills instaladas.

/// SG-62: archivos que `docs-sync` copia del portátil al taller: protocolos del área y todas
/// las skills instaladas en `~/.agents/skills` (sin cachés ni artefactos de build). SG-210f: el
/// descubrimiento vive en `sentinela_taller::respaldo_docs::archivos_protocolo` para compartirlo
/// con el respaldo versionado; aquí solo se traduce la ruta relativa al destino del taller.
pub(crate) fn archivos_docs_sync(area: &std::path::Path, casa: &std::path::Path) -> Vec<(std::path::PathBuf, String)> {
    sentinela_taller::respaldo_docs::archivos_protocolo(area, casa)
        .into_iter()
        .map(|(local, rel)| {
            let destino = match rel.strip_prefix("protocolo/") {
                Some(nombre) => format!("$HOME/taller/{nombre}"),
                None => format!("$HOME/.agents/{rel}"),
            };
            (local, destino)
        })
        .collect()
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
