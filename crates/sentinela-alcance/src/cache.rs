/*! Sello verde por huella: `~/.local/share/sentinela/cache/<proyecto>/<huella>.json`.

[por que un archivo por huella] La huella ya incluye el contenido de todo lo tocado y la versión
del binario: dos huellas distintas son dos estados distintos. Un archivo por huella deja que un
regreso a un estado anterior (`git stash pop`) reutilice su sello sin lógica de invalidación.

[por que nunca se guarda un fallo] Un rojo cacheado se convierte en un rojo fantasma: el agente
arregla el fallo, y el sello le dice que sigue roto sin haber mirado. Solo se escriben sellos
verdes; un rojo se vuelve a medir siempre.

[por que la poda] Cada edición deja un archivo. Se conservan los 40 más recientes del proyecto y
se borran los demás; sin esto, la caché crece con cada corrida de un agente. */

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::nivel::{Etapa, Nivel};

/// Lo que un sello recuerda: qué etapas quedaron verdes para una huella.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Sello {
    pub huella: String,
    pub commit: String,
    pub rama: String,
    pub nivel: Nivel,
    pub etapas: Vec<Etapa>,
    /// Versión del binario que lo emitió: una versión nueva invalida la caché.
    pub version: String,
    pub registrado: String,
}

impl Sello {
    /// ¿La versión coincide y alguna etapa anotada deja verde a `etapa`?
    ///
    /// [por que no es igualdad] Un sello `completo` (`clippy` + `suite-completa`) ya cubre
    /// `cargo-check` y `tests-crate` de `rust-rapido` (`Etapa::cubre`): `close` no recompila.
    pub fn cubre(&self, etapa: Etapa, version: &str) -> bool {
        self.version == version && self.etapas.iter().any(|e| e.cubre(etapa))
    }

    /// ¿Este sello ya cubre todas las etapas del nivel pedido?
    pub fn basta_para(&self, nivel: Nivel, stack: &crate::stack::Stack, version: &str) -> bool {
        nivel.etapas_analisis().iter().chain(nivel.etapas_prueba(stack))
            .all(|e| self.cubre(*e, version))
    }
}

/// Carpeta de caché de un proyecto, bajo `$XDG_DATA_HOME` o `~/.local/share`.
pub fn carpeta(proyecto: &str) -> PathBuf {
    let base = base_datos().join("sentinela").join("cache");
    dentro(&base, &sanear(proyecto))
}

/// Une un segmento a `base` y comprueba que no se escapa (`sanear` ya lo impide; se verifica igual
/// porque la huella y el nombre llegan de fuera del proceso).
fn dentro(base: &Path, segmento: &str) -> PathBuf {
    let ruta = base.join(segmento);
    if ruta.starts_with(base) { ruta } else { base.to_path_buf() }
}

fn base_datos() -> PathBuf {
    if let Some(datos) = std::env::var_os("XDG_DATA_HOME") { return PathBuf::from(datos); }
    match std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        Some(casa) => PathBuf::from(casa).join(".local").join("share"),
        None => PathBuf::from(".local/share"),
    }
}

/// Nombre de proyecto seguro como nombre de carpeta.
pub fn sanear(nombre: &str) -> String {
    let limpio: String = nombre.chars()
        .map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '-' })
        .collect();
    let limpio = limpio.trim_matches(['-', '.']).to_owned();
    if limpio.is_empty() { "proyecto".to_owned() } else { limpio }
}

pub fn leer(proyecto: &str, huella: &str) -> Option<Sello> {
    let ruta = dentro(&carpeta(proyecto), &format!("{}.json", sanear(huella)));
    let texto = std::fs::read_to_string(ruta).ok()?;
    serde_json::from_str(&texto).ok()
}

/// Añade etapas verdes al sello de una huella, sin perder las que ya estaban.
///
/// [por que une y no reemplaza] `check` firma el análisis y `test` las pruebas: si cada uno
/// escribiera su sello entero, el segundo borraría el trabajo del primero y `close` volvería a
/// compilar todo. Las etapas son un conjunto que solo crece; una versión nueva del binario lo
/// invalida entero (`cubre` lo comprueba), así que no hay que limpiarlas aquí.
pub fn anotar(
    proyecto: &str,
    huella: &str,
    commit: &str,
    rama: &str,
    nivel: Nivel,
    nuevas: &[Etapa],
    version: &str,
) -> Result<Sello> {
    let mut etapas: Vec<Etapa> = leer(proyecto, huella).map(|s| s.etapas).unwrap_or_default();
    for etapa in nuevas {
        if !etapas.contains(etapa) { etapas.push(*etapa); }
    }
    let sello = Sello {
        huella: huella.to_owned(),
        commit: commit.to_owned(),
        rama: rama.to_owned(),
        nivel,
        etapas,
        version: version.to_owned(),
        registrado: ahora(),
    };
    guardar(proyecto, &sello)?;
    Ok(sello)
}

/// Guarda (o amplía) el sello de una huella. Un fallo no rompe el cierre: se avisa y se sigue.
pub fn guardar(proyecto: &str, sello: &Sello) -> Result<()> {
    let dir = carpeta(proyecto);
    std::fs::create_dir_all(&dir).with_context(|| format!("no se pudo crear {}", dir.display()))?;
    let destino = dentro(&dir, &format!("{}.json", sanear(&sello.huella)));
    let temporal = destino.with_extension("json.tmp");
    let texto = serde_json::to_string_pretty(sello)?;
    std::fs::write(&temporal, texto)?;
    std::fs::rename(&temporal, &destino)?;
    podar(&dir, 40);
    Ok(())
}

/// Se queda con los `conservar` archivos más recientes de la carpeta.
fn podar(dir: &Path, conservar: usize) {
    let Ok(entradas) = std::fs::read_dir(dir) else { return };
    let mut archivos: Vec<(SystemTime, PathBuf)> = entradas.flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| {
            let modificado = e.metadata().and_then(|m| m.modified()).ok()?;
            Some((modificado, e.path()))
        })
        .collect();
    if archivos.len() <= conservar { return; }
    archivos.sort_by_key(|(momento, _)| std::cmp::Reverse(*momento));
    for (_, ruta) in archivos.into_iter().skip(conservar) {
        let _ = std::fs::remove_file(ruta); // limpieza best-effort: si ya no existe, no importa
    }
}

/// Marca de tiempo en UTC sin depender de un crate de fechas.
pub fn ahora() -> String {
    let segundos = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("unix:{segundos}")
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn sello(etapas: Vec<Etapa>) -> Sello {
        Sello {
            huella: "f".repeat(64), commit: "c".into(), rama: "main".into(),
            nivel: Nivel::Completo, etapas, version: "0.1.0".into(), registrado: ahora(),
        }
    }

    #[test]
    fn un_sello_solo_cubre_lo_que_midio() {
        let s = sello(vec![Etapa::Analisis]);
        assert!(s.cubre(Etapa::Analisis, "0.1.0"));
        assert!(!s.cubre(Etapa::Clippy, "0.1.0"));
    }

    #[test]
    fn un_sello_completo_cubre_rust_rapido() {
        let s = sello(vec![Etapa::Analisis, Etapa::Clippy, Etapa::SuiteCompleta]);
        assert!(s.cubre(Etapa::CargoCheck, "0.1.0"));
        assert!(s.cubre(Etapa::TestsCrate, "0.1.0"));
        assert!(!s.cubre(Etapa::Tsc, "0.1.0"));
        let solo_rust = crate::stack::Stack { rust: true, front: false, ..crate::stack::Stack::default() };
        assert!(s.basta_para(Nivel::RustRapido, &solo_rust, "0.1.0"));
        assert!(!sello(vec![Etapa::Analisis]).basta_para(Nivel::RustRapido, &solo_rust, "0.1.0"));
        assert!(!s.cubre(Etapa::CargoCheck, "0.2.0"), "otra versión no cubre nada");
    }

    #[test]
    fn una_version_nueva_invalida_el_sello() {
        let s = sello(vec![Etapa::Analisis]);
        assert!(!s.cubre(Etapa::Analisis, "0.2.0"), "otra versión del binario, otro analizador");
    }

    #[test]
    fn el_nivel_completo_exige_sus_seis_etapas() {
        let pila = crate::stack::Stack { rust: true, front: true, ..crate::stack::Stack::default() };
        let parcial = sello(vec![Etapa::Analisis, Etapa::Tsc]);
        assert!(!parcial.basta_para(Nivel::Completo, &pila, "0.1.0"));
        let todas = Nivel::Completo.etapas_prueba(&pila).iter()
            .chain(Nivel::Completo.etapas_analisis()).copied().collect();
        assert!(sello(todas).basta_para(Nivel::Completo, &pila, "0.1.0"));
    }

    #[test]
    fn el_nombre_de_proyecto_es_seguro() {
        assert_eq!(sanear("MN-Inmobiliaria"), "MN-Inmobiliaria");
        assert_eq!(sanear("TRABAJOS CLIENTES/x"), "TRABAJOS-CLIENTES-x");
        assert_eq!(sanear(".."), "proyecto");
    }
}
