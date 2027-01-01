/*! `sentinela check --fix`: aplica los arreglos de receta única y segura, y re-linta el archivo.

[por que seguridad de la regla] Un `reemplazo` es la línea corregida que calcula la regla; solo
unas pocas lo hacen sin ambigüedad. La regla declara `Seguridad::Seguro` cuando su receta no
cambia comportamiento (`comparacion-none` es la primera): aplicar el reemplazo de una regla
dudosa rompería código en silencio. `--fix` solo toma los seguros; los inseguros solo entran con
`--fix --fix-inseguro` (H159 (2), V179), que avisa y pide revisar el diff.

[por que re-lintar] Después de escribir se analiza el archivo otra vez: si el arreglo deja un
hallazgo nuevo o no quita el que era, se descarta el archivo y se avisa. Un `--fix` no cambia un
rojo por otro. */

use std::collections::BTreeMap;
use std::path::Path;

use sentinela_core::hallazgo::{Hallazgo, Seguridad};
use sentinela_core::memoria::analizar_archivos_en_memoria;

/// Lo que `--fix` cambió, las reglas aplicadas y los archivos que descartó el re-lint.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Resumen {
    pub archivos: usize,
    pub lineas: usize,
    /// V179: líneas corregidas con recetas `Inseguro` (solo con `--fix-inseguro`).
    pub inseguras: usize,
    pub reglas: Vec<&'static str>,
    pub descartes: Vec<String>,
}

/// Resultado de corregir un texto: el contenido nuevo, las líneas cambiadas y si se descarta.
struct Corregido {
    texto: String,
    lineas: usize,
    reglas: Vec<&'static str>,
    descarte: Option<String>,
    inseguras: usize,
}

fn analizar(ruta: &str, texto: &str) -> Vec<Hallazgo> {
    analizar_archivos_en_memoria(&[(ruta.to_owned(), texto.to_owned())]).hallazgos
}

/// ¿El re-lint trae un hallazgo nuevo o dejó vivo el que se corrigió?
fn motivo_descarte(antes: &[Hallazgo], despues: &[Hallazgo], corregidas: &[(usize, &'static str)]) -> Option<String> {
    if let Some(h) = despues.iter().find(|h| !antes.iter().any(|a| a.regla == h.regla && a.linea == h.linea)) {
        return Some(format!("el arreglo introdujo [{}] en la línea {}", h.regla, h.linea));
    }
    for (linea, regla) in corregidas {
        if despues.iter().any(|h| h.linea == *linea && h.regla == *regla) {
            return Some(format!("el arreglo no quitó [{regla}] de la línea {linea}"));
        }
    }
    None
}

/// ¿La receta entra con este nivel? `--fix` toma `Seguro`; `--fix-inseguro` suma `Inseguro`.
fn permitida(seguridad: Option<Seguridad>, inseguro: bool) -> bool {
    seguridad == Some(Seguridad::Seguro) || (inseguro && seguridad == Some(Seguridad::Inseguro))
}

/// Reemplazos por línea del nivel pedido; una línea con dos hallazgos se deja quieta.
fn reemplazos(antes: &[Hallazgo], inseguro: bool) -> BTreeMap<usize, (String, &'static str, bool)> {
    let mut por_linea: BTreeMap<usize, (String, &'static str, bool)> = BTreeMap::new();
    let mut ambiguas: Vec<usize> = Vec::new();
    for h in antes.iter().filter(|h| permitida(h.seguridad, inseguro)) {
        let Some(nuevo) = h.reemplazo.clone() else { continue };
        let es_insegura = h.seguridad == Some(Seguridad::Inseguro);
        if por_linea.insert(h.linea, (nuevo, h.regla, es_insegura)).is_some() { ambiguas.push(h.linea); }
    }
    for linea in &ambiguas { por_linea.remove(linea); }
    por_linea
}

/// Corrige `texto` (de `ruta`) con el nivel pedido y lo re-linta. `None` si no hay nada que corregir.
fn corregir_texto(ruta: &str, texto: &str, inseguro: bool) -> Option<Corregido> {
    let antes = analizar(ruta, texto);
    let por_linea = reemplazos(&antes, inseguro);
    if por_linea.is_empty() { return None; }
    let mut lineas: Vec<String> = texto.split('\n').map(str::to_owned).collect();
    let mut corregidas: Vec<(usize, &'static str)> = Vec::new();
    let mut inseguras = 0usize;
    for (n, (nuevo, regla, es_insegura)) in &por_linea {
        let Some(actual) = lineas.get_mut(n.saturating_sub(1)) else { continue };
        let sufijo = if actual.ends_with('\r') { "\r" } else { "" };
        let base = actual.strip_suffix('\r').unwrap_or(actual);
        if base == nuevo.as_str() { continue; }
        *actual = format!("{nuevo}{sufijo}");
        corregidas.push((*n, *regla));
        if *es_insegura { inseguras += 1; }
    }
    if corregidas.is_empty() { return None; }
    let mut reglas: Vec<&'static str> = Vec::new();
    for (_, regla) in &corregidas { if !reglas.contains(regla) { reglas.push(*regla); } }
    let nuevo_texto = lineas.join("\n");
    let despues = analizar(ruta, &nuevo_texto);
    let descarte = motivo_descarte(&antes, &despues, &corregidas);
    Some(Corregido { texto: nuevo_texto, lineas: corregidas.len(), reglas, descarte, inseguras })
}

/// Aplica los arreglos del nivel pedido sobre `rutas` (relativas a `raiz`).
pub fn aplicar(raiz: &Path, rutas: &[String], inseguro: bool) -> Resumen {
    let mut resumen = Resumen::default();
    let mut vistas: Vec<&str> = Vec::new();
    for ruta in rutas {
        if vistas.contains(&ruta.as_str()) { continue; }
        vistas.push(ruta.as_str());
        let abs = sentinela_base::ruta::dentro(raiz, ruta);
        let Ok(bytes) = std::fs::read(&abs) else { continue };
        let Ok(texto) = String::from_utf8(bytes) else { continue };
        let Some(corregido) = corregir_texto(ruta, &texto, inseguro) else { continue };
        if let Some(motivo) = corregido.descarte {
            resumen.descartes.push(format!("{ruta}: {motivo}"));
            continue;
        }
        if let Err(e) = escribir(&abs, &corregido.texto) {
            resumen.descartes.push(format!("{ruta}: no se pudo escribir: {e}"));
            continue;
        }
        resumen.archivos += 1;
        resumen.lineas += corregido.lineas;
        resumen.inseguras += corregido.inseguras;
        for regla in corregido.reglas { if !resumen.reglas.contains(&regla) { resumen.reglas.push(regla); } }
    }
    resumen
}

/// Escritura atómica: temporal en la misma carpeta y renombre; si falla, no queda a medias.
fn escribir(destino: &Path, texto: &str) -> std::io::Result<()> {
    let tmp = destino.with_extension("sentinela-fix.tmp");
    std::fs::write(&tmp, texto)?;
    if let Err(e) = std::fs::rename(&tmp, destino) {
        let _ = std::fs::remove_file(&tmp); // limpieza best-effort: si el temporal ya no existe, no importa
        return Err(e);
    }
    Ok(())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn corrige_comparacion_none_y_conserva_crlf_y_comentarios() {
        let texto = "if x == None:  # comentario\r\n    y = 1\r\n";
        let r = corregir_texto("app/a.py", texto, false);
        assert!(r.is_some(), "debería corregir la comparación");
        if let Some(r) = r {
            assert_eq!(r.lineas, 1);
            assert!(r.descarte.is_none());
            assert_eq!(r.texto, "if x is None:  # comentario\r\n    y = 1\r\n");
        }
    }

    #[test]
    fn no_corrige_reglas_fuera_de_la_lista_blanca() {
        let texto = "try:\n    pass\nexcept:\n    pass\n";
        assert!(corregir_texto("app/b.py", texto, false).is_none());
    }

    #[test]
    fn motivo_descarte_detecta_hallazgo_nuevo_y_regla_viva() {
        let antes = vec![Hallazgo::nuevo("comparacion-none", "app/a.py", 2, "m")];
        let nuevo = vec![Hallazgo::nuevo("funcion-larga", "app/a.py", 2, "m")];
        let motivo = motivo_descarte(&antes, &nuevo, &[(2, "comparacion-none")]);
        assert!(motivo.as_deref().is_some_and(|m| m.contains("introdujo")), "nuevo: {motivo:?}");
        let igual = vec![Hallazgo::nuevo("comparacion-none", "app/a.py", 2, "m")];
        let motivo = motivo_descarte(&antes, &igual, &[(2, "comparacion-none")]);
        assert!(motivo.as_deref().is_some_and(|m| m.contains("no quitó")), "viva: {motivo:?}");
        assert!(motivo_descarte(&antes, &[], &[(2, "comparacion-none")]).is_none());
    }

    #[test]
    fn aplicar_escribe_solo_archivos_con_arreglos() {
        let dir = std::env::temp_dir().join(format!("sentinela-fix-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("app")).ok();
        std::fs::write(dir.join("app/a.py"), "if x == None:\n    pass\n").ok();
        std::fs::write(dir.join("app/b.py"), "x = 1\n").ok();
        let rutas = vec!["app/a.py".to_owned(), "app/b.py".to_owned(), "app/a.py".to_owned(), "app/no-existe.py".to_owned()];
        let r = aplicar(&dir, &rutas, false);
        assert_eq!((r.archivos, r.lineas), (1, 1));
        assert_eq!(r.reglas, vec!["comparacion-none"]);
        assert!(r.descartes.is_empty(), "descartes: {:?}", r.descartes);
        assert_eq!(std::fs::read_to_string(dir.join("app/a.py")).unwrap_or_default(), "if x is None:\n    pass\n");
        assert_eq!(std::fs::read_to_string(dir.join("app/b.py")).unwrap_or_default(), "x = 1\n");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// V175 (H159 (3)): solo los reemplazos que la regla marca `Seguro` entran a `--fix`.
    #[test]
    fn v175_solo_aplica_reemplazos_seguros() {
        let seguro = Hallazgo::nuevo("comparacion-none", "app/a.py", 2, "m")
            .con_reemplazo("if x is None:", Seguridad::Seguro);
        let inseguro = Hallazgo::nuevo("quita-llamada", "app/a.py", 3, "m")
            .con_reemplazo("pass", Seguridad::Inseguro);
        let sin = Hallazgo::nuevo("comparacion-none", "app/a.py", 4, "m");
        let mapa = reemplazos(&[seguro, inseguro, sin], false);
        assert_eq!(mapa.len(), 1);
        assert_eq!(mapa.get(&2).map(|(t, r, _)| (t.as_str(), *r)), Some(("if x is None:", "comparacion-none")));
    }

    /// V179 (H159 (2)): `--fix-inseguro` suma las recetas `Inseguro`; sin la bandera siguen fuera.
    #[test]
    fn v179_fix_inseguro_aplica_recetas_inseguras_solo_con_la_bandera() {
        assert!(permitida(Some(Seguridad::Seguro), false));
        assert!(!permitida(Some(Seguridad::Inseguro), false));
        assert!(permitida(Some(Seguridad::Inseguro), true));
        assert!(!permitida(None, true));
        let seguro = Hallazgo::nuevo("comparacion-none", "app/a.py", 2, "m").con_reemplazo("if x is None:", Seguridad::Seguro);
        let inseguro = Hallazgo::nuevo("quita-llamada", "app/a.py", 3, "m").con_reemplazo("pass", Seguridad::Inseguro);
        assert_eq!(reemplazos(&[seguro.clone(), inseguro.clone()], false).len(), 1);
        let mapa = reemplazos(&[seguro, inseguro], true);
        assert_eq!(mapa.len(), 2);
        assert_eq!(mapa.get(&3).map(|(t, r, i)| (t.as_str(), *r, *i)), Some(("pass", "quita-llamada", true)));
        assert_eq!(mapa.get(&2).map(|(_, _, i)| *i), Some(false));
    }
}
