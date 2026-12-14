/*! Lo que `sentinela` toma de `config.toml`: Mutagen, ignores, base de datos y proyectos.

[por que todo de `config.toml`] Desde `S7` la config es la única fuente del taller: `sentinela` no
lee nada de `workspace-manager/config/`. Lo que el tablero declaraba en `taller.json` se migró a las
tablas `[taller]`, `[sync]`, `[bd]` y `[taller_proyectos]`.

[por que `sync.ignorar` importa tanto] Es lo que impide que `.env`, `config/settings.json` y las
claves acaben en la VPS principal. Si se pierde, Mutagen replica todo y una fuga no da ningún error. */

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use crate::config::Ajustes;

/// La base de datos del taller, tal como la declara `[bd]` de la config.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct BaseDatos {
    #[serde(default)]
    pub usuario: String,
    #[serde(default)]
    pub socket: String,
    #[serde(default, rename = "pgDumpLocal")]
    pub pg_dump_local: Option<String>,
}

/// Lo que un proyecto declara de sí mismo en `[taller_proyectos.proyectos.<id>]`.
#[derive(Debug, Clone, Default)]
pub struct ProyectoTaller {
    /// Nombre de la base de trabajo cuando no se puede sacar del `[package].name` del manifiesto
    /// (dos proyectos del mismo template comparten nombre y, sin esto, colisionan en el taller).
    pub basedatos: Option<String>,
    /// Semilla que se aplica a la base de rama recién clonada.
    pub semilla: Option<String>,
}

/// Lo que `sentinela` toma de `config.toml` además de los ajustes globales.
#[derive(Debug, Clone, Default)]
pub struct Taller {
    pub dir_remoto_base: String,
    pub target_base: String,
    pub lock_url: String,
    pub mutagen: Option<String>,
    pub ignorar: Vec<String>,
    pub ignorar_por_proyecto: BTreeMap<String, Vec<String>>,
    pub bd: BaseDatos,
    /// Subcomandos de cargo que tocan base de datos (`test`, `bench`, `nextest`, `run`).
    pub bd_subcomandos: Vec<String>,
    pub proyectos: BTreeMap<String, ProyectoTaller>,
}

#[derive(Deserialize, Default)]
struct Crudo {
    #[serde(default)]
    sync: CrudoSync,
    #[serde(default)]
    bd: CrudoBd,
    #[serde(default)]
    taller_proyectos: CrudoTallerProyectos,
}

#[derive(Deserialize, Default)]
struct CrudoSync {
    #[serde(default)]
    binario: Option<String>,
    #[serde(default)]
    ignorar: Vec<String>,
    #[serde(default, rename = "ignorarPorProyecto")]
    ignorar_por_proyecto: BTreeMap<String, Vec<String>>,
}

#[derive(Deserialize, Default)]
struct CrudoBd {
    #[serde(default)]
    usuario: Option<String>,
    #[serde(default)]
    socket: Option<String>,
    #[serde(default, rename = "pgDumpLocal")]
    pg_dump_local: Option<String>,
    #[serde(default)]
    subcomandos: Vec<String>,
}

#[derive(Deserialize, Default)]
struct CrudoTallerProyectos {
    #[serde(default)]
    proyectos: BTreeMap<String, CrudoProyecto>,
}

/// `proyectos.<id>` de `[taller_proyectos]`: solo lo que `sentinela cargo` necesita.
#[derive(Deserialize, Default)]
struct CrudoProyecto {
    #[serde(default)]
    basedatos: Option<String>,
    #[serde(default, rename = "bdRama")]
    bd_rama: Option<CrudoBdRama>,
}

#[derive(Deserialize, Default)]
struct CrudoBdRama {
    #[serde(default)]
    semilla: Option<String>,
}

/// Lee `config.toml` (la ruta de `SENTINELA_CONFIG` o la del usuario) y completa lo que falte
/// con los ajustes globales ya resueltos.
pub fn leer(ajustes: &Ajustes) -> anyhow::Result<Taller> {
    leer_de(&crate::config::ruta_config(), ajustes)
}

/// Igual que [`leer`], desde una ruta explícita (pruebas sin tocar la config real).
pub fn leer_de(ruta: &Path, ajustes: &Ajustes) -> anyhow::Result<Taller> {
    let texto = std::fs::read_to_string(ruta)
        .map_err(|e| anyhow::anyhow!("no se pudo leer {}: {e}", ruta.display()))?;
    desde_texto(&texto, ajustes).map_err(|e| anyhow::anyhow!("{} no es válido: {e}", ruta.display()))
}

/// Parsea el texto de la config. Puro: las pruebas no necesitan archivos.
pub fn desde_texto(texto: &str, ajustes: &Ajustes) -> anyhow::Result<Taller> {
    let crudo: Crudo = toml::from_str(texto)?;
    Ok(Taller {
        dir_remoto_base: ajustes.dir_remoto.clone(),
        target_base: ajustes.target_base.clone(),
        lock_url: format!("/usr/local/bin/{}", ajustes.lock),
        mutagen: crudo.sync.binario,
        ignorar: crudo.sync.ignorar,
        ignorar_por_proyecto: crudo.sync.ignorar_por_proyecto,
        bd: BaseDatos {
            usuario: crudo.bd.usuario.unwrap_or_else(|| "dev".to_owned()),
            socket: crudo.bd.socket.unwrap_or_else(|| "/var/run/postgresql".to_owned()),
            pg_dump_local: crudo.bd.pg_dump_local,
        },
        bd_subcomandos: crudo.bd.subcomandos,
        proyectos: crudo.taller_proyectos.proyectos.into_iter().map(|(id, p)| (id, ProyectoTaller {
            basedatos: p.basedatos,
            semilla: p.bd_rama.and_then(|b| b.semilla),
        })).collect(),
    })
}

impl Taller {
    /// Patrones que Mutagen debe ignorar para un proyecto concreto.
    pub fn ignores(&self, proyecto: &str) -> Vec<String> {
        let mut salida = self.ignorar.clone();
        if let Some(extra) = self.ignorar_por_proyecto.get(proyecto) {
            salida.extend(extra.iter().cloned());
        }
        salida
    }

    /// Ajustes del taller con las rutas ya resueltas (lock como ruta absoluta del taller).
    pub fn ajustes(&self, base: &Ajustes) -> Ajustes {
        Ajustes {
            lugar: base.lugar.clone(),
            host: base.host.clone(),
            modo: base.modo.clone(),
            dir_remoto: self.dir_remoto_base.clone(),
            target_base: self.target_base.clone(),
            lock: self.lock_url.clone(),
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn ajustes() -> Ajustes {
        Ajustes {
            lugar: "taller".into(), host: "dev66".into(), modo: "cohospedado".into(),
            dir_remoto: "/home/dev/taller".into(), target_base: "/var/tmp/glory-target".into(),
            lock: "cm-heavy".into(),
        }
    }

    #[test]
    fn los_ignores_suman_los_del_proyecto() {
        let mut por = BTreeMap::new();
        por.insert("limpiador-pc".to_owned(), vec!["/data".to_owned()]);
        let t = Taller { ignorar: vec![".env".into(), ".git".into()], ignorar_por_proyecto: por, ..Taller::default() };
        assert_eq!(t.ignores("otro"), vec![".env".to_owned(), ".git".to_owned()]);
        assert_eq!(t.ignores("limpiador-pc"), vec![".env".to_owned(), ".git".to_owned(), "/data".to_owned()]);
    }

    #[test]
    fn la_config_da_sync_bd_y_proyectos() {
        let texto = r#"
[taller]
host = "dev66"
dir_remoto = "/home/dev/taller"
target_base = "/var/tmp/glory-target"
lock = "cm-heavy"

[sync]
binario = "C:/bin/mutagen.exe"
ignorar = [".git", ".env"]

[sync.ignorarPorProyecto]
limpiador-pc = ["/data"]

[bd]
usuario = "dev"
socket = "/var/run/postgresql"
pgDumpLocal = "C:/pg_dump.exe"
subcomandos = ["test", "run"]

[taller_proyectos.proyectos."PROYECTO TASKS"]
basedatos = "tasks"

[taller_proyectos.proyectos."PROYECTO TASKS".bdRama]
semilla = "seed.sql"
"#;
        let t = desde_texto(texto, &ajustes()).unwrap_or_default();
        assert_eq!(t.mutagen.as_deref(), Some("C:/bin/mutagen.exe"));
        assert_eq!(t.ignores("limpiador-pc"), vec![".git".to_owned(), ".env".to_owned(), "/data".to_owned()]);
        assert_eq!(t.bd.usuario, "dev");
        assert_eq!(t.bd.pg_dump_local.as_deref(), Some("C:/pg_dump.exe"));
        assert_eq!(t.bd_subcomandos, vec!["test".to_owned(), "run".to_owned()]);
        let p = t.proyectos.get("PROYECTO TASKS").cloned().unwrap_or_default();
        assert_eq!(p.basedatos.as_deref(), Some("tasks"));
        assert_eq!(p.semilla.as_deref(), Some("seed.sql"));
        assert_eq!(t.lock_url, "/usr/local/bin/cm-heavy");
    }
}
