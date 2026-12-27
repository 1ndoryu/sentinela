//! SG-179: aviso mecánico cuando `## Pendientes` queda huérfano en el bucle.

use std::path::{Path, PathBuf};

const VUELTAS_MIN: usize = 3;

/// Revisa si hay pendientes accionables que las últimas vueltas cerradas no citan.
pub fn revisar_bucle_pendientes(raiz: &Path) -> Vec<(String, String)> {
    let Some(bitacora) = bitacora_de(raiz) else { return Vec::new(); };
    let Ok(texto_bitacora) = std::fs::read_to_string(&bitacora) else { return Vec::new(); };
    let Ok(roadmap) = std::fs::read_to_string(raiz.join("roadmap.md")) else { return Vec::new(); };
    let pendientes = pendientes_accionables(&roadmap);
    if pendientes.is_empty() { return Vec::new(); }
    let vueltas = ultimas_vueltas(&texto_bitacora, VUELTAS_MIN);
    if vueltas.len() < VUELTAS_MIN { return Vec::new(); }
    if pendientes.iter().any(|id| vueltas.iter().any(|v| contiene_id(v, id))) { return Vec::new(); }
    let nombres: Vec<&str> = pendientes.iter().map(String::as_str).collect();
    let rel = bitacora.strip_prefix(raiz).unwrap_or(&bitacora).to_string_lossy().replace('\\', "/");
    vec![("bucle-pendientes".into(), format!(
        "{} sin citar en las últimas {} vueltas cerradas de {}; cita o cierra uno en la próxima vuelta",
        nombres.join(", "), VUELTAS_MIN, rel
    ))]
}

/// Bitácora `Agente/documentacion/bucle-*.md` más reciente por nombre.
fn bitacora_de(raiz: &Path) -> Option<PathBuf> {
    let dir = raiz.join("Agente").join("documentacion");
    let mut archivos: Vec<PathBuf> = std::fs::read_dir(dir).ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .filter(|p| {
            let nombre = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            nombre.starts_with("bucle-") && nombre.ends_with(".md")
        })
        .collect();
    archivos.sort();
    archivos.pop()
}

/// IDs de `## Pendientes` que no están en `## Bloqueos` ni marcados como espera humana.
fn pendientes_accionables(roadmap: &str) -> Vec<String> {
    let bloqueos: Vec<String> = lineas_de_seccion(roadmap, "Bloqueos")
        .into_iter().flat_map(ids_en_texto).collect();
    let mut salida = Vec::new();
    for linea in lineas_de_seccion(roadmap, "Pendientes") {
        let Some(id) = id_de_pendiente(linea) else { continue; };
        if bloqueos.contains(&id) || es_espera_humana(linea) { continue; }
        if !salida.contains(&id) { salida.push(id); }
    }
    salida
}

fn lineas_de_seccion<'a>(texto: &'a str, titulo: &str) -> Vec<&'a str> {
    let mut dentro = false;
    let mut salida = Vec::new();
    for linea in texto.lines() {
        if let Some(t) = linea.strip_prefix("## ") {
            dentro = t.trim() == titulo;
            continue;
        }
        if dentro { salida.push(linea); }
    }
    salida
}

fn id_de_pendiente(linea: &str) -> Option<String> {
    let resto = linea.trim_start().strip_prefix("- [ ]")?.trim_start();
    let resto = resto.strip_prefix('`')?;
    let (id, _) = resto.split_once('`')?;
    (!id.is_empty()).then(|| id.to_owned())
}

fn es_espera_humana(linea: &str) -> bool {
    let texto = linea.to_ascii_lowercase();
    [
        "· espera humana", "· decisión de la usuaria", "· decision de la usuaria",
        "· decisión de wan", "· decision de wan", "espera humana:", "decisión de la usuaria:",
        "decision de la usuaria:", "decisión de wan:", "decision de wan:",
        "pendiente de decisión", "pendiente de decision", "espera:",
    ].iter().any(|marca| texto.contains(marca))
}

fn ids_en_texto(texto: &str) -> Vec<String> {
    let bytes = texto.as_bytes();
    let mut salida = Vec::new();
    let mut i = 0;
    while i + 3 <= bytes.len() {
        if &bytes[i..i + 3] == b"SG-" {
            let mut j = i + 3;
            while j < bytes.len() && bytes[j].is_ascii_digit() { j += 1; }
            if j > i + 3 {
                salida.push(texto[i..j].to_owned());
                i = j;
                continue;
            }
        }
        i += 1;
    }
    salida
}

/// Últimas `n` filas cerradas de la tabla `## 5. Registro de vueltas`.
fn ultimas_vueltas(texto: &str, n: usize) -> Vec<&str> {
    let mut dentro = false;
    let mut filas = Vec::new();
    for linea in texto.lines() {
        if let Some(t) = linea.strip_prefix("## ") {
            dentro = t.contains("Registro de vueltas");
            continue;
        }
        if dentro && linea.trim_start().starts_with("| `V") && linea.contains("Cerrada") {
            filas.push(linea);
        }
    }
    let desde = filas.len().saturating_sub(n);
    filas[desde..].to_vec()
}

fn contiene_id(texto: &str, id: &str) -> bool {
    let mut desde = 0;
    while let Some(pos) = texto[desde..].find(id) {
        let i = desde + pos;
        let antes = texto[..i].chars().next_back();
        let despues = texto[i + id.len()..].chars().next();
        let borde = |c: Option<char>| c.is_none_or(|c| !(c.is_ascii_alphanumeric() || c == '-'));
        if borde(antes) && borde(despues) { return true; }
        desde = i + id.len();
    }
    false
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn escribir(raiz: &Path, rel: &str, texto: &str) -> Result<(), String> {
        let ruta = raiz.join(rel);
        if let Some(padre) = ruta.parent() { std::fs::create_dir_all(padre).map_err(|e| e.to_string())?; }
        std::fs::write(ruta, texto).map_err(|e| e.to_string())
    }

    fn caja(nombre: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sentinela-bucle-{}-{nombre}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(&dir);
        dir
    }

    fn roadmap(pendientes: &str, bloqueos: &str) -> String {
        format!("## Pendientes\n\n{pendientes}\n\n## Bloqueos\n\n{bloqueos}\n")
    }

    fn bitacora(vueltas: &[&str]) -> String {
        let mut texto = String::from("# Bitácora\n\n## 5. Registro de vueltas\n\n| Vuelta | Fecha | Commit | Foco | Hipótesis y cambio | Delta | Pruebas | Decisión |\n|---|---|---|---|---|---|---|---|\n");
        for (i, extra) in vueltas.iter().enumerate() {
            texto.push_str(&format!("| `V{}` | 2026-01-0{} | `abc` | x | {} | x | x | Cerrada |\n", i + 1, i + 1, extra));
        }
        texto
    }

    #[test]
    fn sg179_pendiente_accionable_ignorado_tres_vueltas_avisa() -> Result<(), String> {
        let raiz = caja("positivo");
        escribir(&raiz, "roadmap.md", &roadmap("- [ ] `SG-1` — **Tarea accionable.**", ""))?;
        escribir(&raiz, "Agente/documentacion/bucle-x-2026-01-01.md", &bitacora(&["otra cosa", "otra cosa", "otra cosa"]))?;
        let avisos = revisar_bucle_pendientes(&raiz);
        assert_eq!(avisos.len(), 1, "{avisos:?}");
        assert_eq!(avisos[0].0, "bucle-pendientes");
        assert!(avisos[0].1.contains("SG-1"), "{}", avisos[0].1);
        let _ = std::fs::remove_dir_all(&raiz);
        Ok(())
    }

    #[test]
    fn sg179_pendiente_citado_en_ultima_vuelta_no_avisa() -> Result<(), String> {
        let raiz = caja("citado");
        escribir(&raiz, "roadmap.md", &roadmap("- [ ] `SG-1` — **Tarea accionable.**", ""))?;
        escribir(&raiz, "Agente/documentacion/bucle-x-2026-01-01.md", &bitacora(&["otra cosa", "otra cosa", "cierra SG-1"]))?;
        assert!(revisar_bucle_pendientes(&raiz).is_empty());
        let _ = std::fs::remove_dir_all(&raiz);
        Ok(())
    }

    #[test]
    fn sg179_pendiente_con_espera_humana_o_en_bloqueos_no_avisa() -> Result<(), String> {
        let raiz = caja("excluido");
        escribir(&raiz, "roadmap.md", &roadmap(
            "- [ ] `SG-1` — **Tarea con espera humana.** · espera humana: decisión de la usuaria\n- [ ] `SG-2` — **Tarea bloqueada.**",
            "- `SG-2` — bloqueado por otra sesión",
        ))?;
        escribir(&raiz, "Agente/documentacion/bucle-x-2026-01-01.md", &bitacora(&["otra cosa", "otra cosa", "otra cosa"]))?;
        assert!(revisar_bucle_pendientes(&raiz).is_empty());
        let _ = std::fs::remove_dir_all(&raiz);
        Ok(())
    }

    #[test]
    fn sg179_sin_bitacora_o_menos_de_tres_vueltas_no_avisa() -> Result<(), String> {
        let raiz = caja("corto");
        escribir(&raiz, "roadmap.md", &roadmap("- [ ] `SG-1` — **Tarea accionable.**", ""))?;
        assert!(revisar_bucle_pendientes(&raiz).is_empty());
        escribir(&raiz, "Agente/documentacion/bucle-x-2026-01-01.md", &bitacora(&["otra cosa", "otra cosa"]))?;
        assert!(revisar_bucle_pendientes(&raiz).is_empty());
        let _ = std::fs::remove_dir_all(&raiz);
        Ok(())
    }
}
