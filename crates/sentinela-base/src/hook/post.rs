/*! SG-200 P2: `sentinela hook post-claude`: hechos de runtime cuando un edit falla.

[por que existe] Un `Edit` que no encuentra su `old_string` (o que lo encuentra repetido) o un
`Write`/`Edit` sobre una ruta que no existe dejan al agente adivinando el texto actual. Este hook
lee el JSON de `PostToolUse`/`PostToolUseFailure` de Claude Code por stdin y, si la herramienta
falló, devuelve por stderr (exit 2: Claude Code se lo muestra al agente) las líneas actuales
numeradas alrededor del objetivo o, si falta la ruta, las entradas cercanas del directorio. Tope
2 KiB, como `edit-mismatch`/`missing-path` de Modulator (ver
`Agente/documentacion/investigacion/modulator-2026-12-28.md`).

[por que solo con fallo] Un edit que pasó no tiene nada que corregir: sale `0` en silencio.
`SENTINELA_PASAR=1` es el escape humano, igual que en `stop-claude`. */

use std::io::Read as _;
use std::path::{Path, PathBuf};

/// Tope del texto que se devuelve al agente (2 KiB, como Modulator).
const TOPE: usize = 2048;
/// Líneas de contexto a cada lado del objetivo.
const CONTEXTO: usize = 8;
/// Ancho máximo de una línea mostrada (caracteres).
const ANCHO: usize = 200;
/// Entradas de directorio que se listan cuando falta la ruta.
const ENTRADAS: usize = 16;
/// De un archivo más grande que esto solo se lee la primera parte.
const LEER_TOPE: u64 = 8 * 1024 * 1024;

/// `sentinela hook post-claude`: lee el JSON del harness por stdin y responde.
pub fn post_claude(entrada_json: &str) -> i32 {
    if std::env::var("SENTINELA_PASAR").is_ok_and(|v| v == "1") {
        return 0;
    }
    match pista(entrada_json) {
        Some(texto) => {
            eprintln!("{texto}");
            2
        }
        None => 0,
    }
}

/// Pista para el agente a partir del JSON del evento, o `None` si no hay nada que decir.
pub fn pista(entrada_json: &str) -> Option<String> {
    let valor: serde_json::Value = serde_json::from_str(entrada_json).ok()?;
    if !fallo(&valor) {
        return None;
    }
    let tool = valor.get("tool_name").and_then(|t| t.as_str()).unwrap_or("");
    if !es_edicion(tool) {
        return None;
    }
    let entrada = valor.get("tool_input").unwrap_or(&serde_json::Value::Null);
    let ruta = ruta_de(entrada, &valor)?;
    let objetivo = objetivo_de(entrada);
    let texto = if ruta.exists() {
        pista_archivo(&ruta, objetivo.as_deref())
    } else {
        pista_ausente(&ruta)
    };
    Some(recortar(&texto))
}

/// ¿La herramienta falló? `PostToolUseFailure` trae `error`; algunos harnesses devuelven el error
/// dentro de `tool_response` en vez de un objeto de éxito.
fn fallo(valor: &serde_json::Value) -> bool {
    if valor.get("error").and_then(|e| e.as_str()).is_some_and(|e| !e.trim().is_empty()) {
        return true;
    }
    if valor.get("is_error").and_then(|e| e.as_bool()) == Some(true) {
        return true;
    }
    match valor.get("tool_response") {
        Some(serde_json::Value::Bool(false)) => true,
        Some(serde_json::Value::String(s)) => parece_error(s),
        Some(serde_json::Value::Object(o)) => objeto_de_error(o),
        _ => false,
    }
}

/// Respuesta de error como objeto: banderas explícitas o `exitCode` distinto de cero.
fn objeto_de_error(o: &serde_json::Map<String, serde_json::Value>) -> bool {
    o.get("is_error").or_else(|| o.get("isError")).and_then(|v| v.as_bool()) == Some(true)
        || o.get("success").and_then(|v| v.as_bool()) == Some(false)
        || o.get("error").is_some_and(|e| !e.is_null() && e.as_str().is_none_or(|s| !s.trim().is_empty()))
        || o.get("exitCode").and_then(|v| v.as_i64()).is_some_and(|c| c != 0)
}

/// Solo mensajes conocidos de los edits (Claude Code y harnesses con respuesta en texto).
fn parece_error(s: &str) -> bool {
    let t = s.trim_start().to_ascii_lowercase();
    const MARCAS: [&str; 9] = [
        "error", "failed", "not found", "no such file", "could not", "found 0 matches",
        "string to replace", "has not been read", "not unique",
    ];
    MARCAS.iter().any(|m| t.contains(m))
}

/// ¿La herramienta escribe o edita un archivo?
fn es_edicion(tool: &str) -> bool {
    let t = tool.to_ascii_lowercase();
    t.contains("edit") || matches!(t.as_str(), "write" | "write_file" | "apply_patch")
}

/// Ruta del archivo del edit: absoluta, o relativa al `cwd` del evento.
fn ruta_de(entrada: &serde_json::Value, valor: &serde_json::Value) -> Option<PathBuf> {
    let cruda = ["file_path", "path", "filePath", "notebook_path", "target_file"]
        .iter()
        .find_map(|k| entrada.get(*k).and_then(|v| v.as_str()).filter(|s| !s.trim().is_empty()))?;
    let ruta = PathBuf::from(cruda);
    if ruta.is_absolute() {
        return Some(ruta);
    }
    let base = ["cwd", "workdir", "workingDirectory"]
        .iter()
        .find_map(|k| {
            valor.get(*k).or_else(|| entrada.get(*k)).and_then(|v| v.as_str()).filter(|s| !s.is_empty())
        })
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())?;
    // sentinela-ok(path-join-sin-canonicalize): la ruta es la que intentó editar el harness; se lee tal cual para dar contexto, no se escribe
    Some(base.join(&ruta))
}

/// Texto que el edit buscaba (`old_string`; en `MultiEdit`, el primero de `edits`).
fn objetivo_de(entrada: &serde_json::Value) -> Option<String> {
    let directo = ["old_string", "oldString", "old_str"]
        .iter()
        .find_map(|k| entrada.get(*k).and_then(|v| v.as_str()).filter(|s| !s.is_empty()));
    if let Some(s) = directo {
        return Some(s.to_owned());
    }
    entrada
        .get("edits")
        .and_then(|e| e.as_array())
        .and_then(|a| a.first())
        .and_then(|e| {
            ["old_string", "oldString", "old_str"].iter().find_map(|k| e.get(*k).and_then(|v| v.as_str()))
        })
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// La ruta existe: líneas actuales alrededor del objetivo (o las primeras si el edit no traía uno).
fn pista_archivo(ruta: &Path, objetivo: Option<&str>) -> String {
    let Some(contenido) = leer_texto(ruta) else {
        return format!("sentinela post-edit: no se pudo leer {} para dar contexto", ruta.display());
    };
    let lineas: Vec<&str> = contenido.lines().map(|l| l.trim_end_matches('\r')).collect();
    let total = lineas.len();
    let Some(objetivo) = objetivo else {
        return format!(
            "sentinela post-edit: {} ya existe ({total} líneas); si vas a reescribirlo, léelo antes:\n{}",
            ruta.display(),
            numeradas(&lineas, 1, total.min(CONTEXTO)),
        );
    };
    let buscado: Vec<&str> = objetivo.lines().map(|l| l.trim_end_matches('\r')).collect();
    let coincidencias = coincidencias(&lineas, &buscado);
    if coincidencias.len() == 1 {
        let l = coincidencias[0] + 1;
        return format!(
            "sentinela post-edit: el texto de `old_string` sí está en {} (línea {l} de {total}); el edit falló por otro motivo. Líneas actuales:\n{}",
            ruta.display(),
            numeradas(&lineas, l.saturating_sub(CONTEXTO).max(1), l + buscado.len() - 1 + CONTEXTO),
        );
    }
    if coincidencias.len() > 1 {
        let mut ls: Vec<String> = coincidencias.iter().take(6).map(|i| (i + 1).to_string()).collect();
        if coincidencias.len() > 6 {
            ls.push("…".to_owned());
        }
        let l = coincidencias[0] + 1;
        return format!(
            "sentinela post-edit: `old_string` aparece {} veces en {} (líneas {}); añade contexto para que sea único. Cerca de la línea {l}:\n{}",
            coincidencias.len(),
            ruta.display(),
            ls.join(", "),
            numeradas(&lineas, l.saturating_sub(CONTEXTO).max(1), l + buscado.len() - 1 + CONTEXTO),
        );
    }
    match mas_parecida(&lineas, &buscado) {
        Some((i, _)) => {
            let l = i + 1;
            format!(
                "sentinela post-edit: `old_string` no coincide con {} ({total} líneas); lo más parecido está en la línea {l}. Líneas actuales:\n{}",
                ruta.display(),
                numeradas(&lineas, l.saturating_sub(CONTEXTO).max(1), (l + CONTEXTO).min(total)),
            )
        }
        None => format!(
            "sentinela post-edit: `old_string` no coincide con {} ({total} líneas) y no hay ninguna línea parecida. Primeras líneas:\n{}",
            ruta.display(),
            numeradas(&lineas, 1, total.min(CONTEXTO * 2)),
        ),
    }
}

/// La ruta no existe (`missing-path`): entradas cercanas de la carpeta existente más próxima.
fn pista_ausente(ruta: &Path) -> String {
    let nombre = ruta.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut actual = ruta.parent().map(Path::to_path_buf);
    let mut faltan: Vec<String> = Vec::new();
    while let Some(dir) = actual.clone() {
        if dir.is_dir() {
            break;
        }
        if let Some(n) = dir.file_name() {
            faltan.insert(0, n.to_string_lossy().into_owned());
        }
        actual = dir.parent().map(Path::to_path_buf);
    }
    let Some(dir) = actual.filter(|d| d.is_dir()) else {
        return format!("sentinela post-path: no existe {} y ninguna carpeta de sus ancestros se puede leer", ruta.display());
    };
    let aguja = faltan.first().cloned().unwrap_or_else(|| nombre.clone());
    let listado = entradas_cercanas(&dir, &aguja);
    let donde = dir.display();
    if faltan.is_empty() {
        if listado.is_empty() {
            return format!("sentinela post-path: no existe {}; la carpeta {donde} está vacía o no se puede leer", ruta.display());
        }
        return format!("sentinela post-path: no existe {}. Entradas cercanas en {donde}: {}", ruta.display(), listado.join(", "));
    }
    if listado.is_empty() {
        return format!(
            "sentinela post-path: no existe {}; falta la carpeta {} y en {donde} no hay entradas cercanas",
            ruta.display(),
            faltan.join("/"),
        );
    }
    format!(
        "sentinela post-path: no existe {}; falta la carpeta {} y en {donde} hay: {}",
        ruta.display(),
        faltan.join("/"),
        listado.join(", "),
    )
}

/// Entradas de `dir` ordenadas por parecido con `aguja`; si nada se parece, las primeras.
fn entradas_cercanas(dir: &Path, aguja: &str) -> Vec<String> {
    let Ok(lectura) = std::fs::read_dir(dir) else { return Vec::new() };
    let aguja = aguja.to_ascii_lowercase();
    let mut nombres: Vec<(usize, String)> = lectura
        .flatten()
        .map(|e| {
            let nombre = e.file_name().to_string_lossy().into_owned();
            let es_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
            let visible = if es_dir { format!("{nombre}/") } else { nombre.clone() };
            (similitud(&aguja, &nombre.to_ascii_lowercase()), visible)
        })
        .collect();
    nombres.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let cerca: Vec<String> = nombres.iter().filter(|(s, _)| *s >= 2).take(ENTRADAS).map(|(_, n)| n.clone()).collect();
    if !cerca.is_empty() {
        return cerca;
    }
    nombres.into_iter().take(ENTRADAS).map(|(_, n)| n).collect()
}

/// Índices (0-based) donde aparece `buscado` entero dentro de `lineas`.
fn coincidencias(lineas: &[&str], buscado: &[&str]) -> Vec<usize> {
    if buscado.is_empty() || buscado.len() > lineas.len() {
        return Vec::new();
    }
    (0..=lineas.len() - buscado.len()).filter(|&i| lineas[i..i + buscado.len()] == buscado[..]).collect()
}

/// Línea más parecida a la primera línea con texto del objetivo, si se parece lo suficiente.
fn mas_parecida(lineas: &[&str], objetivo: &[&str]) -> Option<(usize, usize)> {
    let aguja = objetivo.iter().map(|l| l.trim()).find(|l| !l.is_empty())?;
    let mut mejor: Option<(usize, usize)> = None;
    for (i, linea) in lineas.iter().enumerate() {
        let score = similitud(aguja, linea.trim());
        if score > 0 && mejor.is_none_or(|(_, s)| score > s) {
            mejor = Some((i, score));
        }
    }
    mejor.filter(|(_, s)| *s >= 4)
}

/// Prefijo común + sufijo común (en caracteres): barato y suficiente para «se parece».
fn similitud(a: &str, b: &str) -> usize {
    let ca: Vec<char> = a.chars().collect();
    let cb: Vec<char> = b.chars().collect();
    let prefijo = ca.iter().zip(cb.iter()).take_while(|(x, y)| x == y).count();
    let sufijo = ca.iter().rev().zip(cb.iter().rev()).take_while(|(x, y)| x == y).count();
    prefijo + sufijo
}

/// Líneas `desde..=hasta` (1-based) con su número, recortadas a `ANCHO` caracteres.
fn numeradas(lineas: &[&str], desde: usize, hasta: usize) -> String {
    let desde = desde.max(1);
    let hasta = hasta.min(lineas.len());
    if desde > hasta {
        return String::new();
    }
    (desde..=hasta)
        .map(|n| {
            let texto: String = lineas[n - 1].chars().take(ANCHO).collect();
            format!("{n:>5} | {}", texto.trim_end().replace('\t', "    "))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Contenido del archivo como texto (lossy). De un archivo enorme solo lee la primera parte.
fn leer_texto(ruta: &Path) -> Option<String> {
    let archivo = std::fs::File::open(ruta).ok()?;
    let mut lector = archivo.take(LEER_TOPE);
    let mut buf = Vec::new();
    lector.read_to_end(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

/// Recorta a `TOPE` bytes sin partir un carácter y avisa del recorte.
fn recortar(texto: &str) -> String {
    if texto.len() <= TOPE {
        return texto.to_owned();
    }
    let aviso = "\n… (recortado a 2 KiB)";
    let mut corte = TOPE - aviso.len();
    while corte > 0 && !texto.is_char_boundary(corte) {
        corte -= 1;
    }
    format!("{}{aviso}", &texto[..corte])
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn caja(nombre: &str) -> Option<PathBuf> {
        let dir = std::env::temp_dir().join(format!("sentinela-post-{nombre}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).ok()?;
        Some(dir)
    }

    fn json(tool: &str, ruta: &Path, old: Option<&str>, error: Option<&str>) -> String {
        let mut entrada = serde_json::json!({
            "tool_name": tool,
            "tool_input": {"file_path": ruta.display().to_string()},
        });
        if let Some(o) = old {
            entrada["tool_input"]["old_string"] = serde_json::Value::String(o.to_owned());
        }
        if let Some(e) = error {
            entrada["error"] = serde_json::Value::String(e.to_owned());
        }
        entrada.to_string()
    }

    #[test]
    fn sg200_edit_mismatch_muestra_lineas_alrededor() {
        let Some(dir) = caja("mismatch") else { return };
        let archivo = dir.join("a.rs");
        let mut texto = String::new();
        for i in 1..=40 {
            texto.push_str(&format!("let linea_{i} = {i};\n"));
        }
        texto.push_str("let objetivo_real = 41;\n");
        std::fs::write(&archivo, texto).ok();
        let entrada = json("Edit", &archivo, Some("let objetivo_real = 42;\n"), Some("String to replace not found in file."));
        let p = pista(&entrada).unwrap_or_default();
        assert!(p.contains("no coincide"), "{p}");
        assert!(p.contains("línea 41"), "{p}");
        assert!(p.contains("   41 | let objetivo_real = 41;"), "{p}");
        assert!(p.contains("   33 | let linea_33 = 33;"), "contexto antes: {p}");
        assert!(p.len() <= TOPE, "tope 2 KiB: {}", p.len());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sg200_edit_repetido_y_exacto_numera_lineas() {
        let Some(dir) = caja("repetido") else { return };
        let archivo = dir.join("b.rs");
        std::fs::write(&archivo, "uno\nlet x = 1;\ndos\ntres\ncuatro\nlet x = 1;\n").ok();
        let repetido = json("Edit", &archivo, Some("let x = 1;"), Some("Found 2 matches of the string to replace, but replace_all is false."));
        let p = pista(&repetido).unwrap_or_default();
        assert!(p.contains("aparece 2 veces"), "{p}");
        assert!(p.contains("(líneas 2, 6)"), "{p}");
        let unico = json("Edit", &archivo, Some("tres\n"), Some("File has been modified since read."));
        let p = pista(&unico).unwrap_or_default();
        assert!(p.contains("sí está") && p.contains("línea 4 de 6"), "{p}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sg200_missing_path_lista_entradas_cercanas() {
        let Some(dir) = caja("missing") else { return };
        std::fs::write(dir.join("preparacion.rs"), "x\n").ok();
        std::fs::write(dir.join("colab.rs"), "x\n").ok();
        assert!(std::fs::create_dir_all(dir.join("overflow")).is_ok());
        let ruta = dir.join("preparcion.rs");
        let p = pista(&json("Write", &ruta, None, Some("No such file or directory"))).unwrap_or_default();
        assert!(p.contains("no existe"), "{p}");
        assert!(p.contains("preparacion.rs"), "la entrada cercana: {p}");
        let anidada = dir.join("sub").join("mod.rs");
        let p = pista(&json("Edit", &anidada, Some("x"), Some("No such file or directory"))).unwrap_or_default();
        assert!(p.contains("falta la carpeta sub"), "{p}");
        assert!(p.contains("overflow/"), "lista el directorio cercano: {p}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sg200_sin_fallo_o_sin_edit_no_responde() {
        let Some(dir) = caja("silencio") else { return };
        let archivo = dir.join("a.rs");
        std::fs::write(&archivo, "let a = 1;\n").ok();
        assert!(pista(&json("Edit", &archivo, Some("let a = 2;"), None)).is_none(), "sin error no hay pista");
        let bash = serde_json::json!({"tool_name": "Bash", "tool_input": {"command": "ls"}, "error": "x"}).to_string();
        assert!(pista(&bash).is_none(), "una herramienta que no edita no da pista");
        assert!(pista("{no es json").is_none(), "JSON roto: silencio");
        let respuesta = serde_json::json!({
            "tool_name": "Edit",
            "tool_input": {"file_path": archivo.display().to_string(), "old_string": "let a = 2;"},
            "tool_response": "Error: String to replace not found in file.",
        })
        .to_string();
        assert!(pista(&respuesta).is_some(), "el error dentro de tool_response también da pista");
        let relativa = serde_json::json!({
            "tool_name": "Edit",
            "cwd": dir.display().to_string(),
            "tool_input": {"file_path": "a.rs", "old_string": "let a = 2;"},
            "error": "falló",
        })
        .to_string();
        let p = pista(&relativa).unwrap_or_default();
        assert!(p.contains("línea 1"), "ruta relativa resuelta contra cwd: {p}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sg200_tope_de_2kib() {
        let Some(dir) = caja("tope") else { return };
        let archivo = dir.join("grande.txt");
        let relleno = "x".repeat(90);
        let linea = |i: usize| format!("linea {i} {relleno} con relleno suficiente para pasar el ancho y forzar el recorte del tope\n");
        let mut texto = String::new();
        for i in 1..=120 {
            texto.push_str(&linea(i));
        }
        std::fs::write(&archivo, texto).ok();
        let p = pista(&json("Edit", &archivo, Some(&linea(60)), Some("no encontrado"))).unwrap_or_default();
        assert!(p.len() <= TOPE, "tope 2 KiB: {}", p.len());
        assert!(p.contains("recortado"), "{p}");
        assert!(p.contains("   60 | linea 60"), "la línea del objetivo aparece numerada: {p}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
