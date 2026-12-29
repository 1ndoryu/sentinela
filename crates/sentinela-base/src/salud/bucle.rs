//! SG-179/SG-210b/SG-214: avisos mecánicos del bucle (`bucle-pendientes`, `bucle-hito`, `bucle-monocultivo`).

use std::path::{Path, PathBuf};

const VUELTAS_MIN: usize = 3;
const HITO_MAX: usize = 8;
const SEGUIDAS_MAX: usize = 2;
const VENTANA: usize = 8;
const VENTANA_MAX: usize = 4;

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
    vec![("bucle-pendientes".into(), format!(
        "{} sin citar en las últimas {} vueltas cerradas de {}; cita o cierra uno en la próxima vuelta",
        nombres.join(", "), VUELTAS_MIN, relativa(raiz, &bitacora)
    ))]
}

/// SG-210b: `>= 8` vueltas cerradas sin un Hito de Contraste (`| \`H` o `Hito` en el eje).
pub fn revisar_bucle_hito(raiz: &Path) -> Vec<(String, String)> {
    let Some(bitacora) = bitacora_de(raiz) else { return Vec::new(); };
    let Ok(texto) = std::fs::read_to_string(&bitacora) else { return Vec::new(); };
    let filas = filas_cerradas(&texto);
    let mut desde = 0;
    for (i, fila) in filas.iter().enumerate() {
        if fila.es_hito { desde = i + 1; }
    }
    let vueltas = filas[desde..].iter().filter(|f| f.es_vuelta).count();
    if vueltas < HITO_MAX { return Vec::new(); }
    vec![("bucle-hito".into(), format!(
        "{} vueltas sin Hito de Contraste (tope {}) en {}: ejecuta el hito antes de abrir otra vuelta",
        vueltas, HITO_MAX, relativa(raiz, &bitacora)
    ))]
}

/// SG-210b/SG-214: recordatorio de monocultivo de ejes (`>= 3` vueltas seguidas o `>= 5` de las
/// últimas 8). La ventana se corta en el último Hito de Contraste o fila de Preparación: son la
/// ruptura que el propio bucle programa cada 8 vueltas, no un eje más.
///
/// [por que es solo recordatorio] Lo pidió Wan (2026-12-29): no siempre se puede ser cuadrado y
/// el bucle debe adaptarse a la necesidad. La categoría es informativa (no bloquea `close`,
/// `problemas` ni `hook stop-*`) y se salta anotando `monocultivo-ok: <razón>` en la fila.
pub fn revisar_bucle_monocultivo(raiz: &Path) -> Vec<(String, String)> {
    let Some(bitacora) = bitacora_de(raiz) else { return Vec::new(); };
    let Ok(texto) = std::fs::read_to_string(&bitacora) else { return Vec::new(); };
    let filas = filas_cerradas(&texto);
    let ventana = ventana_de_ejes(&filas);
    let Some(ultima) = ventana.last() else { return Vec::new(); };
    if ultima.linea.to_lowercase().contains("monocultivo-ok") { return Vec::new(); }
    let eje = ultima.eje.as_str();
    let rel = relativa(raiz, &bitacora);
    let mut salida = Vec::new();
    let seguidas = ventana.iter().rev().take_while(|f| f.eje == eje).count();
    if seguidas > SEGUIDAS_MAX {
        salida.push(("bucle-monocultivo".into(), format!(
            "recordatorio: {} vueltas seguidas en el eje `{eje}` (recomendado máx. {}): si puedes, cambia de eje; si repetir es lo correcto, anota `monocultivo-ok: <razón>` en la fila y sigue — el bucle se adapta a la necesidad ({rel})",
            seguidas, SEGUIDAS_MAX
        )));
    }
    let cuenta = ventana.iter().filter(|f| f.eje == eje).count();
    if cuenta > VENTANA_MAX {
        salida.push(("bucle-monocultivo".into(), format!(
            "recordatorio: el eje `{eje}` ocupa {} de las últimas {} vueltas (recomendado máx. {VENTANA_MAX}/{VENTANA}): si puedes, cambia de eje; si repetir es lo correcto, anota `monocultivo-ok: <razón>` en la fila y sigue — el bucle se adapta a la necesidad ({rel})",
            cuenta, ventana.len()
        )));
    }
    salida
}

/// Bitácora `Agente/documentacion/bucle-*.md` activa más reciente por nombre (sin históricos).
fn bitacora_de(raiz: &Path) -> Option<PathBuf> {
    let dir = raiz.join("Agente").join("documentacion");
    let mut archivos: Vec<PathBuf> = std::fs::read_dir(dir).ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file())
        .filter(|p| {
            let nombre = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let historico = nombre.to_lowercase().contains("historico");
            nombre.starts_with("bucle-") && nombre.ends_with(".md") && !historico
        })
        .collect();
    archivos.sort();
    archivos.pop()
}

fn relativa(raiz: &Path, ruta: &Path) -> String {
    ruta.strip_prefix(raiz).unwrap_or(ruta).to_string_lossy().replace('\\', "/")
}

/// IDs de `## Pendientes` que no están en `## Bloqueos`, no esperan a una persona y no dependen
/// (`depende-de:`) de otra tarea que sigue abierta en `## Pendientes`.
fn pendientes_accionables(roadmap: &str) -> Vec<String> {
    let bloqueos: Vec<String> = lineas_de_seccion(roadmap, "Bloqueos")
        .into_iter().flat_map(ids_en_texto).collect();
    let lineas = lineas_de_seccion(roadmap, "Pendientes");
    let abiertos: Vec<String> = lineas.iter().filter_map(|l| id_de_pendiente(l)).collect();
    let mut salida = Vec::new();
    for linea in &lineas {
        let Some(id) = id_de_pendiente(linea) else { continue; };
        if bloqueos.contains(&id) || es_espera_humana(linea) || depende_de_abierta(linea, &id, &abiertos) { continue; }
        if !salida.contains(&id) { salida.push(id); }
    }
    salida
}

/// ¿La línea declara `depende-de:` de otra tarea que sigue abierta en `## Pendientes`?
fn depende_de_abierta(linea: &str, propio: &str, abiertos: &[String]) -> bool {
    let Some(pos) = linea.to_ascii_lowercase().find("depende-de:") else { return false; };
    let resto = &linea[pos + "depende-de:".len()..];
    ids_en_texto(resto).iter().any(|dep| dep != propio && abiertos.contains(dep))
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

/// IDs canónicos en el texto: `SG-210`, `PR-009`, `PB-H2`, `27LI-1`, `29CA-11`, `RD-H6.6D`.
/// Un ID es un token con al menos un guion, una mayúscula y un dígito (`anti-slop`, `2026-12-29`
/// o `V117` no lo son).
fn ids_en_texto(texto: &str) -> Vec<String> {
    let mut salida = Vec::new();
    let mut inicio: Option<usize> = None;
    let es_token = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'.';
    for (i, &b) in texto.as_bytes().iter().enumerate() {
        if es_token(b) {
            if inicio.is_none() { inicio = Some(i); }
            continue;
        }
        if let Some(ini) = inicio.take() {
            if let Some(id) = id_canonico(&texto[ini..i]) { salida.push(id); }
        }
    }
    if let Some(ini) = inicio {
        if let Some(id) = id_canonico(&texto[ini..]) { salida.push(id); }
    }
    salida
}

fn id_canonico(token: &str) -> Option<String> {
    let t = token.trim_matches(|c| c == '.' || c == '-');
    let tiene_guion = t.contains('-');
    let tiene_mayuscula = t.bytes().any(|b| b.is_ascii_uppercase());
    let tiene_digito = t.bytes().any(|b| b.is_ascii_digit());
    (tiene_guion && tiene_mayuscula && tiene_digito).then(|| t.to_owned())
}

/// Fila cerrada de la tabla `## 5. Registro de vueltas`.
struct FilaCerrada<'a> {
    linea: &'a str,
    eje: String,
    es_vuelta: bool,
    es_hito: bool,
}

/// Filas cerradas (`Cerrada`/`Cerrado`) de la tabla de vueltas. La columna del eje se busca en la
/// cabecera Markdown (`Eje` o `Foco`); la decisión es la de la cabecera o la penúltima celda.
fn filas_cerradas(texto: &str) -> Vec<FilaCerrada<'_>> {
    let mut dentro = false;
    let mut col_eje = 4usize;
    let mut col_decision: Option<usize> = None;
    let mut salida = Vec::new();
    for linea in texto.lines() {
        if let Some(t) = linea.strip_prefix("## ") {
            dentro = t.contains("Registro de vueltas");
            continue;
        }
        if !dentro || !linea.trim_start().starts_with('|') { continue; }
        let celdas: Vec<&str> = linea.split('|').collect();
        if celdas.len() < 4 { continue; }
        if linea.contains("Vuelta") {
            if let Some(i) = celdas.iter().position(|c| es_cabecera(c, &["eje", "foco"])) {
                col_eje = i;
                col_decision = celdas.iter().position(|c| es_cabecera(c, &["decisi"]));
                continue;
            }
        }
        let primera = celdas.get(1).map(|c| c.trim()).unwrap_or("");
        let es_vuelta = primera.starts_with("`V");
        let es_hito = primera.starts_with("`H");
        if !es_vuelta && !es_hito { continue; }
        let decision = match col_decision {
            Some(i) => celdas.get(i).map(|c| c.trim()).unwrap_or(""),
            None => celdas.iter().rev().nth(1).map(|c| c.trim()).unwrap_or(""),
        };
        let decision_min = decision.to_ascii_lowercase();
        if !decision_min.contains("cerrada") && !decision_min.contains("cerrado") { continue; }
        let foco = celdas.get(col_eje).map(|c| c.trim()).unwrap_or("");
        let es_hito = es_hito || foco.to_lowercase().contains("hito");
        salida.push(FilaCerrada { linea, eje: eje_de(foco), es_vuelta, es_hito });
    }
    salida
}

fn es_cabecera(celda: &str, marcas: &[&str]) -> bool {
    let texto = celda.trim().to_lowercase();
    marcas.iter().any(|m| texto.contains(m))
}

/// Eje normalizado: lo que va antes del primer `:` del Foco, en minúsculas.
fn eje_de(foco: &str) -> String {
    let eje = foco.split(':').next().unwrap_or(foco).trim().trim_matches('`').trim().to_lowercase();
    if eje.is_empty() { "desconocido".into() } else { eje }
}

/// Filas de la ventana actual: desde el último Hito/Preparación (exclusive) hasta el final, sin
/// pasar de 8.
fn ventana_de_ejes<'a>(filas: &'a [FilaCerrada<'a>]) -> Vec<&'a FilaCerrada<'a>> {
    let mut desde = 0;
    for (i, fila) in filas.iter().enumerate() {
        if fila.es_hito || fila.eje.starts_with("preparaci") { desde = i + 1; }
    }
    let mut ventana: Vec<&FilaCerrada> = filas[desde..].iter()
        .filter(|f| !f.es_hito && !f.eje.starts_with("preparaci"))
        .collect();
    if ventana.len() > VENTANA { ventana = ventana.split_off(ventana.len() - VENTANA); }
    ventana
}

/// Últimas `n` vueltas cerradas (filas `V`) de la tabla `## 5. Registro de vueltas`.
fn ultimas_vueltas(texto: &str, n: usize) -> Vec<&str> {
    let filas: Vec<FilaCerrada> = filas_cerradas(texto).into_iter().filter(|f| f.es_vuelta).collect();
    let desde = filas.len().saturating_sub(n);
    filas[desde..].iter().map(|f| f.linea).collect()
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

    fn bitacora_focos(filas: &[(&str, &str)]) -> String {
        let mut texto = String::from("# Bitácora\n\n## 5. Registro de vueltas\n\n| Vuelta | Fecha | Commit | Foco y cambio | Decisión |\n|---|---|---|---|---|\n");
        for (i, (vuelta, foco)) in filas.iter().enumerate() {
            texto.push_str(&format!("| `{vuelta}` | 2026-01-{:02} | `abc` | {foco} | Cerrada |\n", i + 1));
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

    #[test]
    fn sg210b_ids_en_texto_reconoce_cualquier_id_canonico() {
        let ids = ids_en_texto("- `SG-210` y `PR-009`, `PB-H2`, `27LI-1`, `29CA-11`, `RD-H6.6D`; no `anti-slop` ni `2026-12-29` ni `V117`");
        for esperado in ["SG-210", "PR-009", "PB-H2", "27LI-1", "29CA-11", "RD-H6.6D"] {
            assert!(ids.iter().any(|i| i == esperado), "{esperado} en {ids:?}");
        }
        for no in ["anti-slop", "2026-12-29", "V117"] {
            assert!(!ids.iter().any(|i| i == no), "{no} no es ID: {ids:?}");
        }
    }

    #[test]
    fn sg210b_bucle_pendientes_excluye_depende_de_abierta() -> Result<(), String> {
        let raiz = caja("depende");
        escribir(&raiz, "roadmap.md", &roadmap(
            "- [ ] `SG-1` — **Depende de otra.** · depende-de: `SG-2`\n- [ ] `SG-2` — **Base.**",
            "",
        ))?;
        escribir(&raiz, "Agente/documentacion/bucle-x-2026-01-01.md", &bitacora(&["cierra SG-2", "otra cosa", "otra cosa"]))?;
        assert!(revisar_bucle_pendientes(&raiz).is_empty(), "SG-1 depende de SG-2 abierta: {:?}", revisar_bucle_pendientes(&raiz));
        escribir(&raiz, "roadmap.md", &roadmap("- [ ] `SG-1` — **Depende de otra.** · depende-de: `SG-2`", ""))?;
        let avisos = revisar_bucle_pendientes(&raiz);
        assert_eq!(avisos.len(), 1, "{avisos:?}");
        assert!(avisos[0].1.contains("SG-1"), "{}", avisos[0].1);
        let _ = std::fs::remove_dir_all(&raiz);
        Ok(())
    }

    #[test]
    fn sg210b_bucle_hito_avisa_a_las_ocho_vueltas_sin_hito() -> Result<(), String> {
        let raiz = caja("hito");
        let siete = [("V1", "guardia-y-anti-slop: a"), ("V2", "guardia-y-anti-slop: b"), ("V3", "guardia-y-anti-slop: c"), ("V4", "guardia-y-anti-slop: d"), ("V5", "guardia-y-anti-slop: e"), ("V6", "guardia-y-anti-slop: f"), ("V7", "guardia-y-anti-slop: g")];
        escribir(&raiz, "Agente/documentacion/bucle-x-2026-01-01.md", &bitacora_focos(&siete))?;
        assert!(revisar_bucle_hito(&raiz).is_empty(), "7 vueltas no llegan a 8");
        let ocho = [siete.as_slice(), &[("V8", "guardia-y-anti-slop: h")]].concat();
        escribir(&raiz, "Agente/documentacion/bucle-x-2026-01-01.md", &bitacora_focos(&ocho))?;
        let avisos = revisar_bucle_hito(&raiz);
        assert_eq!(avisos.len(), 1, "{avisos:?}");
        assert_eq!(avisos[0].0, "bucle-hito");
        assert!(avisos[0].1.contains("8 vueltas"), "{}", avisos[0].1);
        let con_hito = [ocho.as_slice(), &[("H9", "competencia-y-benchmarks: Hito de Contraste H9")]].concat();
        escribir(&raiz, "Agente/documentacion/bucle-x-2026-01-01.md", &bitacora_focos(&con_hito))?;
        assert!(revisar_bucle_hito(&raiz).is_empty(), "el Hito reinicia el conteo");
        let _ = std::fs::remove_dir_all(&raiz);
        Ok(())
    }

    #[test]
    fn sg210b_bucle_monocultivo_avisa_tres_seguidas_y_cinco_de_ocho() -> Result<(), String> {
        let raiz = caja("monocultivo");
        let dos = [("V1", "guardia-y-anti-slop: a"), ("V2", "guardia-y-anti-slop: b")];
        escribir(&raiz, "Agente/documentacion/bucle-x-2026-01-01.md", &bitacora_focos(&dos))?;
        assert!(revisar_bucle_monocultivo(&raiz).is_empty(), "2 seguidas se permiten");
        let tres = [dos.as_slice(), &[("V3", "guardia-y-anti-slop: c")]].concat();
        escribir(&raiz, "Agente/documentacion/bucle-x-2026-01-01.md", &bitacora_focos(&tres))?;
        let avisos = revisar_bucle_monocultivo(&raiz);
        assert_eq!(avisos.len(), 1, "{avisos:?}");
        assert!(avisos[0].1.contains("3 vueltas seguidas") && avisos[0].1.contains("guardia-y-anti-slop"), "{}", avisos[0].1);
        let cinco = [("V1", "guardia-y-anti-slop: a"), ("V2", "taller-y-rendimiento: b"), ("V3", "guardia-y-anti-slop: c"), ("V4", "taller-y-rendimiento: d"), ("V5", "guardia-y-anti-slop: e"), ("V6", "taller-y-rendimiento: f"), ("V7", "guardia-y-anti-slop: g"), ("V8", "guardia-y-anti-slop: h")];
        escribir(&raiz, "Agente/documentacion/bucle-x-2026-01-01.md", &bitacora_focos(&cinco))?;
        let avisos = revisar_bucle_monocultivo(&raiz);
        assert_eq!(avisos.len(), 1, "{avisos:?}");
        assert!(avisos[0].1.contains("5 de las últimas 8"), "{}", avisos[0].1);
        let con_hito = [("V1", "guardia-y-anti-slop: a"), ("V2", "guardia-y-anti-slop: b"), ("H3", "competencia-y-benchmarks: Hito de Contraste H3"), ("V4", "guardia-y-anti-slop: c"), ("V5", "guardia-y-anti-slop: d")];
        escribir(&raiz, "Agente/documentacion/bucle-x-2026-01-01.md", &bitacora_focos(&con_hito))?;
        assert!(revisar_bucle_monocultivo(&raiz).is_empty(), "tras el Hito solo hay 2 seguidas: {:?}", revisar_bucle_monocultivo(&raiz));
        let _ = std::fs::remove_dir_all(&raiz);
        Ok(())
    }

    #[test]
    fn sg210b_ultimas_vueltas_acepta_cerrado_y_columna_eje() {
        let texto = "# Bitácora\n\n## 5. Registro de vueltas\n\n| Vuelta | Fecha | Commit | Eje | Notas | Decisión |\n|---|---|---|---|---|---|\n| `V1` | 2026-01-01 | `a` | guardia-y-anti-slop: x | n | Cerrado |\n| `V2` | 2026-01-02 | `b` | taller-y-rendimiento: y | n | Cerrada |\n| `V3` | 2026-01-03 | `c` | portabilidad: z | n | Abierta |\n";
        let filas = filas_cerradas(texto);
        assert_eq!(filas.len(), 2, "{:?}", filas.iter().map(|f| f.eje.clone()).collect::<Vec<_>>());
        assert_eq!(filas[0].eje, "guardia-y-anti-slop");
        assert_eq!(filas[1].eje, "taller-y-rendimiento");
        let ultimas = ultimas_vueltas(texto, 1);
        assert_eq!(ultimas.len(), 1);
        assert!(ultimas[0].contains("`V2`"), "{ultimas:?}");
    }

    #[test]
    fn sg210b_hito_en_eje_y_bitacora_activa() -> Result<(), String> {
        let raiz = caja("hito-eje");
        let filas = [
            ("V1", "guardia-y-anti-slop: a"), ("V2", "guardia-y-anti-slop: b"), ("V3", "guardia-y-anti-slop: c"),
            ("V4", "guardia-y-anti-slop: d"), ("V5", "guardia-y-anti-slop: e"), ("V6", "guardia-y-anti-slop: f"),
            ("V7", "`investigacion` (Hito de Contraste)"), ("V8", "taller-y-rendimiento: g"), ("V9", "guardia-y-anti-slop: h"),
        ];
        escribir(&raiz, "Agente/documentacion/bucle-x-2026-01-01.md", &bitacora_focos(&filas))?;
        assert!(revisar_bucle_hito(&raiz).is_empty(), "el Hito en el eje reinicia el conteo: {:?}", revisar_bucle_hito(&raiz));
        assert!(revisar_bucle_monocultivo(&raiz).is_empty(), "la ventana se corta en el Hito en el eje: {:?}", revisar_bucle_monocultivo(&raiz));
        let viejas = [
            ("V1", "guardia-y-anti-slop: x"), ("V2", "guardia-y-anti-slop: x"), ("V3", "guardia-y-anti-slop: x"),
            ("V4", "guardia-y-anti-slop: x"), ("V5", "guardia-y-anti-slop: x"), ("V6", "guardia-y-anti-slop: x"),
            ("V7", "guardia-y-anti-slop: x"), ("V8", "guardia-y-anti-slop: x"), ("V9", "guardia-y-anti-slop: x"),
        ];
        escribir(&raiz, "Agente/documentacion/bucle-x-historico-2026-01-02.md", &bitacora_focos(&viejas))?;
        escribir(&raiz, "Agente/documentacion/bucle-x-2026-01-01.md", &bitacora_focos(&[("V1", "guardia-y-anti-slop: a"), ("V2", "taller-y-rendimiento: b")]))?;
        assert!(revisar_bucle_hito(&raiz).is_empty(), "lee la bitácora activa, no el histórico: {:?}", revisar_bucle_hito(&raiz));
        assert!(revisar_bucle_monocultivo(&raiz).is_empty(), "{:?}", revisar_bucle_monocultivo(&raiz));
        let _ = std::fs::remove_dir_all(&raiz);
        Ok(())
    }

    /// AREA-16 (2026-12-29): una fila con «cerrado» en minúscula también cuenta como cerrada.
    #[test]
    fn sg210e_cerrado_en_minusculas_cuenta_como_cerrada() {
        let texto = "# Bitácora\n\n## 5. Registro de vueltas\n\n| Vuelta | Fecha | Commit | Foco | Decisión |\n|---|---|---|---|---|\n| `V1` | 2026-01-01 | `a` | guardia-y-anti-slop: x | Hito `H3` cerrado; siguiente `SG-1` |\n| `V2` | 2026-01-02 | `b` | taller-y-rendimiento: y | Cerrada |\n";
        let filas = filas_cerradas(texto);
        assert_eq!(filas.len(), 2, "la fila con «cerrado» en minúscula cuenta: {:?}", filas.iter().map(|f| f.eje.clone()).collect::<Vec<_>>());
        assert_eq!(ultimas_vueltas(texto, 2).len(), 2);
    }

    /// SG-214: el recordatorio de monocultivo se salta si la fila anota `monocultivo-ok: <razón>`.
    #[test]
    fn sg214_monocultivo_ok_en_la_fila_lo_salta() -> Result<(), String> {
        let raiz = caja("monocultivo-ok");
        let dos = [("V1", "guardia-y-anti-slop: a"), ("V2", "guardia-y-anti-slop: b")];
        let tres = [dos.as_slice(), &[("V3", "guardia-y-anti-slop: c")]].concat();
        escribir(&raiz, "Agente/documentacion/bucle-x-2026-01-01.md", &bitacora_focos(&tres))?;
        let avisos = revisar_bucle_monocultivo(&raiz);
        assert_eq!(avisos.len(), 1, "{avisos:?}");
        assert!(avisos[0].1.contains("recordatorio") && avisos[0].1.contains("monocultivo-ok"), "{}", avisos[0].1);
        let con_marca = [dos.as_slice(), &[("V3", "guardia-y-anti-slop: c · monocultivo-ok: urge cerrar la fase")]].concat();
        escribir(&raiz, "Agente/documentacion/bucle-x-2026-01-01.md", &bitacora_focos(&con_marca))?;
        assert!(revisar_bucle_monocultivo(&raiz).is_empty(), "con monocultivo-ok en la fila se salta: {:?}", revisar_bucle_monocultivo(&raiz));
        let _ = std::fs::remove_dir_all(&raiz);
        Ok(())
    }
}
