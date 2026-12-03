/*! Lo que el tablero sabe del taller y `sentinela` necesita: Mutagen, ignores, base de datos.

[por que se lee `taller.json` y no la config de sentinela] Ese archivo es la ficha privada del
taller que el tablero ya usa (`dirRemotoBase`, `sync.ignorar`, `bd`...). Copiarla en la config de
sentinela sería una segunda verdad que se separa al primer cambio; aquí se toma prestada.

[por que `sync.ignorar` importa tanto] Es lo que impide que `.env`, `config/settings.json` y las
claves acaben en la 89. Si se pierde, Mutagen replica todo y una fuga no da ningún error. */

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::config::Ajustes;

/// La base de datos del taller, tal como la declara `taller.json`.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct BaseDatos {
    #[serde(default)]
    pub usuario: String,
    #[serde(default)]
    pub socket: String,
    #[serde(default)]
    pub pg_dump_local: Option<String>,
}

/// Lo que `sentinela` toma de `taller.json`.
#[derive(Debug, Clone, Default)]
pub struct Taller {
    pub dir_remoto_base: String,
    pub target_base: String,
    pub lock_url: String,
    pub mutagen: Option<String>,
    pub ignorar: Vec<String>,
    pub ignorar_por_proyecto: BTreeMap<String, Vec<String>>,
    pub bd: BaseDatos,
}

#[derive(Deserialize)]
struct Crudo {
    #[serde(default, rename = "dirRemotoBase")]
    dir_remoto_base: Option<String>,
    #[serde(default, rename = "targetBase")]
    target_base: Option<String>,
    #[serde(default, rename = "lockWrapper")]
    lock_wrapper: Option<String>,
    #[serde(default)]
    sync: Option<CrudoSync>,
    #[serde(default)]
    bd: Option<CrudoBd>,
}

#[derive(Deserialize)]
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
}

/// Ruta de `workspace-manager/config/taller.json` en el área.
pub fn ruta_taller(area: &Path) -> PathBuf {
    std::env::var_os("WS_CONFIG_ROOT")
        .map_or_else(|| area.join("workspace-manager").join("config").join("taller.json"),
                     |d| PathBuf::from(d).join("taller.json"))
}

/// Lee `taller.json` y completa lo que falte con los ajustes globales.
pub fn leer(area: &Path, ajustes: &Ajustes) -> anyhow::Result<Taller> {
    let ruta = ruta_taller(area);
    let texto = std::fs::read_to_string(&ruta)
        .map_err(|e| anyhow::anyhow!("no se pudo leer {}: {e}", ruta.display()))?;
    let crudo: Crudo = serde_json::from_str(&texto)
        .map_err(|e| anyhow::anyhow!("{} no es válido: {e}", ruta.display()))?;
    let sync = crudo.sync.unwrap_or(CrudoSync { binario: None, ignorar: Vec::new(), ignorar_por_proyecto: BTreeMap::new() });
    let bd = crudo.bd.unwrap_or_default();
    Ok(Taller {
        dir_remoto_base: crudo.dir_remoto_base.unwrap_or_else(|| ajustes.dir_remoto.clone()),
        target_base: crudo.target_base.unwrap_or_else(|| ajustes.target_base.clone()),
        lock_url: format!("/usr/local/bin/{}", crudo.lock_wrapper.unwrap_or_else(|| ajustes.lock.clone())),
        mutagen: sync.binario,
        ignorar: sync.ignorar,
        ignorar_por_proyecto: sync.ignorar_por_proyecto,
        bd: BaseDatos {
            usuario: bd.usuario.unwrap_or_else(|| "dev".to_owned()),
            socket: bd.socket.unwrap_or_else(|| "/var/run/postgresql".to_owned()),
            pg_dump_local: bd.pg_dump_local.or(None),
        },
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

    /// Ajustes del taller con las rutas de ESTE archivo (no las de la config de sentinela).
    pub fn ajustes(&self, base: &Ajustes) -> Ajustes {
        Ajustes {
            lugar: base.lugar.clone(),
            host: base.host.clone(),
            dir_remoto: self.dir_remoto_base.clone(),
            target_base: self.target_base.clone(),
            lock: self.lock_url.clone(),
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn los_ignores_suman_los_del_proyecto() {
        let mut por = BTreeMap::new();
        por.insert("limpiador-pc".to_owned(), vec!["/data".to_owned()]);
        let t = Taller { ignorar: vec![".env".into(), ".git".into()], ignorar_por_proyecto: por, ..Taller::default() };
        assert_eq!(t.ignores("otro"), vec![".env".to_owned(), ".git".to_owned()]);
        assert_eq!(t.ignores("limpiador-pc"), vec![".env".to_owned(), ".git".to_owned(), "/data".to_owned()]);
    }
}
