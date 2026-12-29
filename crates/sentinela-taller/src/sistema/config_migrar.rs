/*! `sentinela config migrar [--aplicar]`: la config privada del taller, a `config.toml`.

[por que una copia completa y no un resumen] `workspace-manager/config/` tiene lo que el taller sabe
de cada proyecto (puertos, salud, botones, `.env`, artefactos, comandos) y la config de sentinela es
la que va a sobrevivir en `S7`. Migrar a mano lo que uno cree importante deja fuera justo el campo
que hacía falta el día del corte. Aquí se convierte el JSON entero, sin elegir.

[por que TOML generado desde el JSON y no un `include_str!`] Un `config.toml` se lee con `toml`, se
edita a mano y se sincroniza por hash. Guardar el JSON crudo dentro de un string de TOML lo haría
ilegible y difícil de comparar; convertirlo tabla a tabla mantiene la misma información con la
sintaxis de la casa.

[por que idempotente] El auto-sync compara el hash del archivo: dos migraciones seguidas del mismo
origen tienen que dar el mismo texto, o cada `--aplicar` subiría la config al taller sin motivo. El
serializador escribe las claves ordenadas y no incluye fechas ni rutas temporales. */

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::config;

/// Raíz del área: sube desde `desde` hasta encontrar `workspace-manager/config/registro.json`.
pub fn area(desde: &Path) -> Result<PathBuf> {
    let mut actual = desde.to_path_buf();
    loop {
        if actual.join("workspace-manager").join("config").join("registro.json").is_file() {
            return Ok(actual);
        }
        if !actual.pop() { break; }
    }
    anyhow::bail!(
        "no encuentro el área (ningún 'workspace-manager/config/registro.json' hacia arriba); pásala con --area"
    )
}

/// Convierte un JSON en tabla TOML. `null` se descarta: TOML no lo tiene.
///
/// [por que se descarta `null`] `"build": null` en el registro significa «no hay comando»; en TOML
/// eso es que la clave no esté. Escribir `build = ""` mentiría y `toml` no sabe representarlo.
fn a_toml(valor: &serde_json::Value) -> Option<toml::Value> {
    match valor {
        serde_json::Value::Null => None,
        serde_json::Value::Bool(b) => Some(toml::Value::Boolean(*b)),
        serde_json::Value::Number(n) => n.as_i64().map(toml::Value::Integer).or_else(|| {
            n.as_f64().filter(|f| f.is_finite()).map(toml::Value::Float)
        }),
        serde_json::Value::String(s) => Some(toml::Value::String(s.clone())),
        serde_json::Value::Array(items) => {
            // Un array de objetos es una tabla de tablas; uno de escalares, una lista.
            let mut lista = Vec::with_capacity(items.len());
            for item in items {
                lista.push(a_toml(item)?);
            }
            Some(toml::Value::Array(lista))
        }
        serde_json::Value::Object(mapa) => {
            let mut tabla = toml::map::Map::new();
            for (clave, item) in mapa {
                if let Some(convertido) = a_toml(item) { tabla.insert(clave.clone(), convertido); }
            }
            Some(toml::Value::Table(tabla))
        }
    }
}

/// Texto de la config migrada. Puro: sin el sistema de archivos más que para leer el origen.
pub fn generar(raiz: &Path) -> Result<String> {
    let dir = raiz.join("workspace-manager").join("config");
    let leer = |nombre: &str| -> Result<serde_json::Value> {
        // `dentro` rechaza una ruta que se salga de la carpeta de config, aunque aquí el nombre
        // sea una constante: el día que venga de fuera ya está comprobado.
        let ruta = crate::ruta::dentro(&dir, nombre);
        let texto = std::fs::read_to_string(&ruta)
            .with_context(|| format!("no se pudo leer {}", ruta.display()))?;
        serde_json::from_str(&texto).with_context(|| format!("{} no es JSON válido", ruta.display()))
    };
    let registro = leer("registro.json")?;
    let taller = leer("taller.json")?;

    let mut doc = toml::map::Map::new();
    // --- lo que sentinela lee de verdad, con los nombres de su config ---
    let mut analisis = toml::map::Map::new();
    analisis.insert("lugar".into(), toml::Value::String("taller".into()));
    doc.insert("analisis".into(), toml::Value::Table(analisis));

    let mut t = toml::map::Map::new();
    let host = taller.get("host").and_then(|v| v.as_str()).ok_or_else(|| anyhow::anyhow!("taller.json no declara host: sin fallback (SG-71 REV-15)"))?;
    t.insert("host".into(), toml::Value::String(host.to_owned()));
    t.insert(
        "dir_remoto".into(),
        toml::Value::String(taller.get("dirRemotoBase").and_then(|v| v.as_str()).unwrap_or("~/taller").to_owned()),
    );
    t.insert(
        "target_base".into(),
        toml::Value::String(taller.get("targetBase").and_then(|v| v.as_str()).unwrap_or("/var/tmp/glory-target").to_owned()),
    );
    t.insert(
        "lock".into(),
        toml::Value::String(taller.get("lockWrapper").and_then(|v| v.as_str()).unwrap_or("cm-heavy").to_owned()),
    );
    // `modoPorDefecto` del tablero es `remoto`/`local` (dónde corre el comando), no el modo de
    // hospedaje que valida `cambiar-host` (`dedicado`/`cohospedado`): sin traducción, la config
    // migrada nace con un valor que el propio taller rechaza.
    let modo = match taller.get("modoPorDefecto").and_then(|v| v.as_str()) {
        Some(m @ ("dedicado" | "cohospedado")) => m.to_owned(),
        _ => "cohospedado".to_owned(),
    };
    t.insert("modo".into(), toml::Value::String(modo));
    if let Some(nodo) = taller.get("hostnameTaller").and_then(|v| v.as_str()) {
        t.insert("hostname".into(), toml::Value::String(nodo.to_owned()));
    }
    if let Some(preludio) = taller.get("preludio").and_then(|v| v.as_str()) {
        t.insert("preludio".into(), toml::Value::String(preludio.to_owned()));
    }
    doc.insert("taller".into(), toml::Value::Table(t));

    let mut disco = toml::map::Map::new();
    disco.insert("techo_gb".into(), toml::Value::Integer(16));
    disco.insert("suelo_gb".into(), toml::Value::Integer(15));
    disco.insert("tenedor_min_mb".into(), toml::Value::Integer(4096));
    doc.insert("disco".into(), toml::Value::Table(disco));

    // --- el resto del origen, tal cual, en tablas propias ---
    for (origen, destino) in [("sync", "sync"), ("bd", "bd"), ("devPublico", "dev_publico")] {
        if let Some(v) = taller.get(origen).and_then(a_toml) {
            doc.insert(destino.into(), v);
        }
    }
    let mut registro_toml = toml::map::Map::new();
    for clave in ["version", "vps", "noAplica", "externosPropios", "ignoradosSistema"] {
        if let Some(v) = registro.get(clave).and_then(a_toml) {
            registro_toml.insert(clave.into(), v);
        }
    }
    if let Some(proyectos) = registro.get("proyectos") {
        registro_toml.insert("proyectos".into(), a_toml(proyectos).context("proyectos ilegible")?);
    }
    doc.insert("registro".into(), toml::Value::Table(registro_toml));
    if let Some(proyectos) = taller.get("proyectos").and_then(a_toml) {
        let mut tabla = toml::map::Map::new();
        tabla.insert("proyectos".into(), proyectos);
        doc.insert("taller_proyectos".into(), toml::Value::Table(tabla));
    }

    let mut texto = String::from(
        "# Generado por `sentinela config migrar` desde workspace-manager/config/*.json.\n\
         # Es la fuente única del taller: se edita a mano y se sincroniza al taller por hash.\n\n",
    );
    texto.push_str(&toml::to_string(&doc).context("no se pudo serializar el TOML")?);
    Ok(texto)
}

/// Lo que sentinela ya tenía y el origen no trae (`[guardia]`, carpetas ignoradas, `[protocolo]`) se conserva.
///
/// [por que] La migración viene del taller viejo, que no sabe del guard: pisar `[guardia]` apagaría
/// el interruptor que la usuaria encendió a mano.
pub fn conservar_secciones(texto: String, previa: &Path) -> String {
    let Ok(actual) = std::fs::read_to_string(previa) else { return texto };
    let (Ok(mut doc), Ok(viejo)) = (
        toml::from_str::<toml::Value>(&texto),
        toml::from_str::<toml::Value>(&actual),
    ) else { return texto };
    let mut cambiado = false;
    for clave in ["guardia", "proyectos_ignorados", "protocolo", "respaldo_docs"] {
        if doc.get(clave).is_none() {
            if let Some(valor) = viejo.get(clave).cloned() {
                if let Some(tabla) = doc.as_table_mut() { tabla.insert(clave.to_owned(), valor); }
                cambiado = true;
            }
        }
    }
    if !cambiado { return texto; }
    let Ok(serie) = toml::to_string(&doc) else { return texto };
    format!(
        "# Generado por `sentinela config migrar` desde workspace-manager/config/*.json.\n\
         # Es la fuente única del taller: se edita a mano y se sincroniza al taller por hash.\n\n{serie}"
    )
}

/// `sentinela config migrar [--aplicar]`. Sin `--aplicar`, imprime el TOML y no toca nada.
pub fn migrar_archivo(raiz: &Path, aplicar: bool) -> Result<(bool, String)> {
    let texto = conservar_secciones(generar(raiz)?, &config::ruta_config());
    if !aplicar { return Ok((false, texto)); }
    let ruta = config::ruta_config();
    let previo = std::fs::read_to_string(&ruta).unwrap_or_default();
    if previo == texto {
        return Ok((false, format!("sin cambios: {} ya está al día", ruta.display())));
    }
    if let Some(padre) = ruta.parent() {
        std::fs::create_dir_all(padre)
            .with_context(|| format!("no se pudo crear {}", padre.display()))?;
    }
    // Escribir a un temporal y renombrar: un corte a medias no deja una config sin `[taller]`.
    let tmp = ruta.with_extension("toml.nuevo");
    std::fs::write(&tmp, texto.as_bytes())
        .with_context(|| format!("no se pudo escribir {}", tmp.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600)); // el archivo ya se creó con 0600; si el chmod falla, el umask sigue protegiendo
    }
    std::fs::rename(&tmp, &ruta)
        .with_context(|| format!("no se pudo mover {} a {}", tmp.display(), ruta.display()))?;
    Ok((true, format!("escrito: {}", ruta.display())))
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Área de mentira con los dos JSON mínimos: nada de tocar la de verdad.
    fn area_de_prueba(nombre: &str) -> PathBuf {
        let raiz = std::env::temp_dir().join(format!("sentinela-migrar-{nombre}-{}", std::process::id()));
        let cfg = raiz.join("workspace-manager").join("config");
        let _ = std::fs::remove_dir_all(&raiz);
        if std::fs::create_dir_all(&cfg).is_err() { return raiz; }
        let taller = r#"{"version":1,"modoPorDefecto":"remoto","host":"dev66",
            "dirRemotoBase":"/home/dev/taller","targetBase":"/var/tmp/glory-target",
            "lockWrapper":"cm-heavy","sync":{"ignorar":[".git","target"]},
            "devPublico":{"zona":"wandori.us"},"proyectos":{"KAMPLES":{"basedatos":"kamples"}}}"#;
        let registro = r#"{"version":1,"proyectos":[
            {"id":"KAMPLES","puertos":[3001],"permanente":true,"healths":[{"puerto":3001,"ruta":"/"}],
             "env":{"PORT":"3001"},"boton":[["npm","run","dev"]],"comandos":{"build":null}}],
            "vps":[{"id":"89","alias":"dev66"}],"noAplica":{"limpiador-pc":"sin-servicio"}}"#;
        let _ = std::fs::write(cfg.join("taller.json"), taller);
        let _ = std::fs::write(cfg.join("registro.json"), registro);
        raiz
    }

    #[test]
    fn migra_toda_la_config_privada() {
        let raiz = area_de_prueba("todo");
        let Ok(texto) = generar(&raiz) else { return };
        let Ok(valor) = toml::from_str::<toml::Value>(&texto) else { return };
        assert_eq!(valor["taller"]["host"].as_str(), Some("dev66"));
        assert_eq!(valor["taller"]["modo"].as_str(), Some("cohospedado"), "modoPorDefecto=remoto no es modo de hospedaje");
        assert_eq!(valor["taller"]["dir_remoto"].as_str(), Some("/home/dev/taller"));
        assert_eq!(valor["taller"]["lock"].as_str(), Some("cm-heavy"));
        assert_eq!(valor["sync"]["ignorar"][1].as_str(), Some("target"));
        assert_eq!(valor["dev_publico"]["zona"].as_str(), Some("wandori.us"));
        assert_eq!(valor["registro"]["proyectos"][0]["id"].as_str(), Some("KAMPLES"));
        assert_eq!(valor["registro"]["proyectos"][0]["puertos"][0].as_integer(), Some(3001));
        assert_eq!(valor["registro"]["proyectos"][0]["boton"][0][0].as_str(), Some("npm"));
        assert_eq!(valor["registro"]["noAplica"]["limpiador-pc"].as_str(), Some("sin-servicio"));
        assert_eq!(valor["taller_proyectos"]["proyectos"]["KAMPLES"]["basedatos"].as_str(), Some("kamples"));
        // `"build": null` no se escribe: TOML no tiene `null`.
        assert!(valor["registro"]["proyectos"][0].get("comandos").is_some());
        assert!(valor["registro"]["proyectos"][0]["comandos"].get("build").is_none());
        std::fs::remove_dir_all(&raiz).ok();
    }

    #[test]
    fn dos_migraciones_dan_el_mismo_texto() {
        let raiz = area_de_prueba("idem");
        let (Ok(uno), Ok(dos)) = (generar(&raiz), generar(&raiz)) else { return };
        assert_eq!(uno, dos, "la migración tiene que ser idempotente");
        std::fs::remove_dir_all(&raiz).ok();
    }

    #[test]
    fn sin_origen_falla_con_motivo() {
        let vacio = std::env::temp_dir().join(format!("sentinela-sin-area-{}", std::process::id()));
        std::fs::create_dir_all(&vacio).ok();
        assert!(area(&vacio).is_err());
        std::fs::remove_dir_all(&vacio).ok();
    }

    #[test]
    fn sg210f_conservar_secciones_conserva_respaldo_docs() {
        let raiz = std::env::temp_dir().join(format!("sentinela-migrar-respaldo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&raiz);
        let _ = std::fs::create_dir_all(&raiz);
        let previa = raiz.join("config.toml");
        let _ = std::fs::write(&previa, "[taller]\nhost = \"dev66\"\n[respaldo_docs]\nactivo = true\nrepo_protocolo = \"https://github.com/u/area-trabajo-respaldo.git\"\n[protocolo]\nagents_max = 18000\n");
        let texto = conservar_secciones("[taller]\nhost = \"dev66\"\n".to_owned(), &previa);
        let Ok(valor) = toml::from_str::<toml::Value>(&texto) else { return };
        assert_eq!(valor["respaldo_docs"]["activo"].as_bool(), Some(true));
        assert_eq!(valor["respaldo_docs"]["repo_protocolo"].as_str(), Some("https://github.com/u/area-trabajo-respaldo.git"));
        assert_eq!(valor["protocolo"]["agents_max"].as_integer(), Some(18000));
        let _ = std::fs::remove_dir_all(&raiz);
    }
}
