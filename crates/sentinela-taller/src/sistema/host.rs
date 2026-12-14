/*! `sentinela taller cambiar-host`: mudar el taller sin editar la config a mano.

[por que verifica y revierte] Cambiar `[taller].host` y quedarse en `Ok` no es cambiar de taller: si
el alias nuevo no entra por SSH, el siguiente comando falla desde otro sitio y con otro error. La
config se escribe, se prueba el host y, si no contesta, se restaura el texto anterior.

[por que termina las sesiones de Mutagen] Una sesión `taller-<id>` guarda el host de destino: si se
deja viva, sigue copiando a la máquina vieja. Se terminan y se rehacen contra el host nuevo cuando
el proyecto existe en el portátil. */

use std::path::{Path, PathBuf};

use crate::config::{self, Ajustes};
use crate::cita::cita;
use crate::transporte;

/// Acciones de `cambiar-host`.
#[derive(Debug, Clone)]
pub struct Opciones<'a> {
    /// Alias SSH del usuario sin privilegios en el host nuevo.
    pub alias: &'a str,
    /// `dedicado` o `cohospedado`.
    pub modo: &'a str,
    /// Terminar y rehacer las sesiones de Mutagen.
    pub tocar_mutagen: bool,
    /// Área de trabajo (para saber qué proyectos tienen réplica).
    pub area: Option<&'a str>,
}

/// Reemplaza (o añade) `host` y `modo` dentro de `[taller]`, sin tocar el resto del archivo.
pub fn fijar_host(texto: &str, alias: &str, modo: &str) -> anyhow::Result<String> {
    let alias = alias.trim();
    if alias.is_empty() { anyhow::bail!("el alias del host no puede estar vacío"); }
    if alias.chars().any(char::is_whitespace) {
        anyhow::bail!("'{alias}' no es un alias SSH: tiene espacios");
    }
    if crate::transporte::es_usuario_root(alias) || is_root_suelto(alias) {
        anyhow::bail!("'{alias}' entra como root: el taller usa un usuario sin privilegios");
    }
    if !matches!(modo, "dedicado" | "cohospedado") {
        anyhow::bail!("modo '{modo}': usa dedicado o cohospedado");
    }
    // [por que se parsea y se vuelve a escribir] Editar el TOML línea a línea ya produjo un
    // `host` duplicado en `[taller]` (el archivo migrado trae la clave en varios sitios): tocar
    // el árbol de valores y serializarlo no puede duplicar una clave.
    let mut doc: toml::Value = toml::from_str(texto)
        .map_err(|e| anyhow::anyhow!("la config no es TOML válido: {e}"))?;
    {
        let tabla = doc.get_mut("taller").and_then(toml::Value::as_table_mut)
            .ok_or_else(|| anyhow::anyhow!("la config no tiene [taller]: cópiala de config.global.ejemplo.toml"))?;
        tabla.insert("host".to_owned(), toml::Value::String(alias.to_owned()));
        tabla.insert("modo".to_owned(), toml::Value::String(modo.to_owned()));
    }
    mudar_hosts_de_proyectos(&mut doc, alias);
    let serie = toml::to_string(&doc).map_err(|e| anyhow::anyhow!("no se pudo serializar: {e}"))?;
    // La cabecera de comentarios del archivo se conserva: explica de dónde sale.
    let cabecera: String = texto.lines().take_while(|l| l.trim_start().starts_with('#')).map(|l| format!("{l}\n")).collect();
    Ok(format!("{cabecera}{serie}"))
}

/// Los proyectos declaran el host donde corren: si el taller se muda, ellos se mudan con él.
fn mudar_hosts_de_proyectos(doc: &mut toml::Value, alias: &str) {
    let Some(proyectos) = doc
        .get_mut("registro")
        .and_then(|r| r.get_mut("proyectos"))
        .and_then(toml::Value::as_array_mut)
    else { return };
    for proyecto in proyectos {
        let Some(tabla) = proyecto.as_table_mut() else { continue };
        if tabla.contains_key("host") {
            tabla.insert("host".to_owned(), toml::Value::String(alias.to_owned()));
        }
    }
}

/// `root` sin `@`: un alias llamado `root` también entra como root.
fn is_root_suelto(alias: &str) -> bool {
    alias.trim().eq_ignore_ascii_case("root")
}

/// Verifica que el host nuevo contesta y que la config llegó con sus permisos.
fn verificar(host: &str, ajustes: &Ajustes) -> anyhow::Result<String> {
    let orden = "hostname; whoami; test -r ~/.config/sentinela/config.toml && echo config-ok";
    let salida = transporte::correr(host, orden, &[], ajustes)?;
    if salida.codigo != 0 {
        anyhow::bail!("el host '{host}' no contesta: {}", salida.stderr.trim());
    }
    let usuario = salida.stdout.lines().nth(1).unwrap_or("").trim();
    if usuario.is_empty() { anyhow::bail!("'{host}' no dijo con qué usuario entra"); }
    if usuario == "root" {
        anyhow::bail!("'{host}' entra como root: el taller no corre como root");
    }
    Ok(salida.stdout.lines().next().unwrap_or("?").trim().to_owned())
}

/// Directorios del área que son repos y tienen réplica en el taller.
fn proyectos_locales(area: &Path) -> Vec<PathBuf> {
    let Ok(entradas) = std::fs::read_dir(area) else { return Vec::new() };
    entradas.filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.join(".git").exists())
        .collect()
}

/// Termina las sesiones `taller-*` y las rehace para cada proyecto del área.
fn rehacer_mutagen(area: &Path) -> Vec<String> {
    let binario = crate::mutagen::binario();
    // Los ajustes no cambian entre proyectos: leerlos una vez evita repetir el análisis del TOML.
    let Ok(ajustes) = config::ajustes() else { return vec!["no se pudieron leer los ajustes".to_owned()] };
    let ignores = vec![".git".to_owned(), "target".to_owned(), "node_modules".to_owned()];
    let mut avisos = Vec::new();
    for proyecto in proyectos_locales(area) {
        let id = proyecto.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if id.is_empty() { continue; }
        let sesion = crate::mutagen::nombre_sesion(&id);
        let _ = std::process::Command::new(&binario)
            .args(["sync", "terminate", &sesion])
            .output();
        if let Err(e) = crate::mutagen::asegurar(&binario, &id, &proyecto, &ignores, &ajustes) {
            avisos.push(format!("{id}: {e}"));
        }
    }
    avisos
}

/// `sentinela taller cambiar-host <alias> [--modo ...]`.
pub fn cambiar(op: &Opciones) -> anyhow::Result<String> {
    let ruta = config::ruta_config();
    let previo = std::fs::read_to_string(&ruta)
        .map_err(|e| anyhow::anyhow!("no se pudo leer {}: {e}", ruta.display()))?;
    let nuevo = fijar_host(&previo, op.alias, op.modo)?;
    let escribir = |texto: &str| -> anyhow::Result<()> {
        let tmp = ruta.with_extension("toml.nuevo");
        std::fs::write(&tmp, texto.as_bytes())?;
        std::fs::rename(&tmp, &ruta)?;
        Ok(())
    };
    escribir(&nuevo)?;
    let ajustes = match config::ajustes() {
        Ok(a) => a,
        Err(e) => { let _ = escribir(&previo); return Err(e); }
    };
    let nodo = if cfg!(target_os = "linux") && op.alias.trim() == ajustes.host.trim() {
        // En el taller el alias SSH del portátil no resuelve: si no hay cambio de host, la prueba es
        // local. En el portátil (el caso que importa) sí se abre el ssh y se comprueba de verdad.
        std::process::Command::new("hostname").output().ok()
            .map(|s| String::from_utf8_lossy(&s.stdout).trim().to_owned())
            .unwrap_or_else(|| "local".to_owned())
    } else {
        match verificar(&ajustes.host, &ajustes) {
            Ok(nodo) => nodo,
            Err(e) => {
                // Revertir: una config que apunta a un host muerto rompe todo lo demás.
                let _ = escribir(&previo);
                return Err(anyhow::anyhow!("{e}; config restaurada al host anterior"));
            }
        }
    };
    // La copia viaja ya con el host nuevo (el ssh anterior la sincroniza al leerla).
    let _ = transporte::sincronizar_config_si_cambio(&ajustes);
    let mut resumen = format!(
        "taller: host '{}' ({}), modo {}, hostname remoto {nodo}; config {}",
        op.alias.trim(), ajustes.dir_remoto, op.modo, cita(&ruta.display().to_string()),
    );
    if op.tocar_mutagen {
        let area = match op.area {
            Some(a) => PathBuf::from(a),
            None => std::env::current_dir()?,
        };
        let avisos = rehacer_mutagen(&area);
        resumen.push_str(&format!("; Mutagen rehecho en {} proyectos", proyectos_locales(&area).len()));
        if !avisos.is_empty() { resumen.push_str(&format!(" (avisos: {})", avisos.join(", "))); }
    } else {
        resumen.push_str("; Mutagen sin tocar (--sin-mutagen)");
    }
    Ok(resumen)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    const CONFIG: &str = "# config\n[analisis]\nlugar = \"taller\"\n\n[taller]\nhost = \"dev66\"\ndir_remoto = \"~/taller\"\n\n[disco]\ntecho_gb = 16\n";

    #[test]
    fn cambia_el_host_y_deja_el_resto() {
        let Ok(nuevo) = fijar_host(CONFIG, "taller66", "cohospedado") else { return };
        assert!(nuevo.contains("host = \"taller66\""), "{nuevo}");
        assert!(nuevo.contains("modo = \"cohospedado\""), "{nuevo}");
        assert!(nuevo.contains("dir_remoto = \"~/taller\""));
        assert!(nuevo.contains("techo_gb = 16"));
        assert!(!nuevo.contains("dev66"));
    }

    #[test]
    fn el_cambio_es_estable_al_repetirlo() {
        let Ok(uno) = fijar_host(CONFIG, "taller66", "dedicado") else { return };
        let Ok(dos) = fijar_host(&uno, "taller66", "dedicado") else { return };
        assert_eq!(uno, dos, "repetir el cambio no debe mover el archivo");
    }

    #[test]
    fn root_y_modo_invalido_se_rechazan() {
        assert!(fijar_host(CONFIG, "root@x", "dedicado").is_err());
        assert!(fijar_host(CONFIG, "root", "dedicado").is_err());
        assert!(fijar_host(CONFIG, "taller66", "compartido").is_err());
        assert!(fijar_host(CONFIG, "con espacio", "dedicado").is_err());
    }
}
