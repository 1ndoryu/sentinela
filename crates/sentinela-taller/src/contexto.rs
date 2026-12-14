/*! Lo que todo comando del taller necesita resuelto: área, ajustes, ficha y rutas.

[por que se junta aquí] `up`, `stop`, `logs`, `app` y `close` empiezan igual (leer la config, la
ficha del registro y la rama local) y acaban distinto. Sin este módulo cada uno repetiría esa
secuencia y bastaría arreglar una copia para que las otras divergieran.

[por que la ficha sale del registro y no de la CLI] El registro es la fuente de qué existe y cómo se
arranca; `sentinela` es otra puerta al mismo dato. Un id que no está allí no se inventa. */

use std::path::{Path, PathBuf};

use crate::config::{self, Ajustes};
use crate::ficha::{Ficha, Registro};
use crate::rutas::{self, Rutas};
use crate::taller::{self, Taller};

/// Área de trabajo + taller + registro, ya leídos.
pub struct Contexto {
    pub area: PathBuf,
    pub ajustes: Ajustes,
    pub taller: Taller,
    pub registro: Registro,
}

impl Contexto {
    /// Carga todo desde `config.toml`. `None` busca el área (la carpeta con `AGENTS.md` y
    /// `AGENTS-detalle.md`) hacia arriba.
    pub fn nuevo(area: Option<&Path>) -> anyhow::Result<Self> {
        let area = match area {
            Some(a) => a.to_path_buf(),
            None => area_por_defecto()?,
        };
        let base = config::ajustes()?;
        let taller = taller::leer(&base)?;
        let registro = Registro::leer()?;
        // Las rutas del taller ganan: `[taller]` manda sobre los defaults de `ajustes()`.
        let ajustes = taller.ajustes(&base);
        Ok(Self { area, ajustes, taller, registro })
    }

    /// Ficha por id exacto, con el motivo si no existe.
    pub fn ficha(&self, id: &str) -> anyhow::Result<&Ficha> {
        self.registro.por_id(id).ok_or_else(|| anyhow::anyhow!(
            "no hay proyecto '{id}' en el registro (hay: {})",
            self.registro.proyectos.iter().map(|p| p.id.as_str()).collect::<Vec<_>>().join(", "),
        ))
    }

    /// Raíz local del proyecto: `ruta` de la ficha, relativa al área. `dentro` quita `..` y
    /// rutas absolutas, así que una ficha no puede sacar un comando fuera del área.
    pub fn raiz(&self, ficha: &Ficha) -> PathBuf {
        let ruta = if ficha.ruta.is_empty() { ficha.id.as_str() } else { ficha.ruta.as_str() };
        let absoluta = crate::ruta::dentro(&self.area, ruta);
        absoluta.canonicalize().unwrap_or(absoluta)
    }

    /// Rama de la copia local (la réplica no lleva `.git`).
    pub fn rama(&self, ficha: &Ficha) -> String {
        rutas::rama_local(&self.raiz(ficha))
    }

    /// Rutas del taller para esa ficha en su rama.
    pub fn rutas(&self, ficha: &Ficha, rama: &str) -> Rutas {
        rutas::de(&self.ajustes, &ficha.id, rama)
    }

    /// Cabecera del ciclo remoto: el taller es la única que compila y arranca.
    pub fn exigir_taller(&self) -> anyhow::Result<()> {
        if self.ajustes.lugar != "taller" {
            anyhow::bail!("[analisis] lugar = '{}': esto solo corre con el taller como destino", self.ajustes.lugar);
        }
        Ok(())
    }
}

/// ¿Es esta carpeta la raíz del área? Lleva los tres documentos del protocolo juntos.
pub fn es_area(dir: &Path) -> bool {
    dir.join("AGENTS.md").is_file() && dir.join("AGENTS-detalle.md").is_file()
}

/// Busca el área: `SENTINELA_AREA`, el padre de `WS_CONFIG_ROOT` (compatibilidad), o un ancestro
/// con los documentos del protocolo.
pub fn area_por_defecto() -> anyhow::Result<PathBuf> {
    if let Some(area) = std::env::var_os("SENTINELA_AREA") { return Ok(PathBuf::from(area)); }
    if let Some(config) = std::env::var_os("WS_CONFIG_ROOT") {
        if let Some(padre) = Path::new(&config).parent() { return Ok(padre.to_path_buf()); }
    }
    let inicio = std::env::current_dir()?;
    for candidata in inicio.ancestors() {
        if es_area(candidata) { return Ok(candidata.to_path_buf()); }
    }
    anyhow::bail!("no encuentro el área de trabajo (ningún ancestro con AGENTS.md y AGENTS-detalle.md); pásala con --area o SENTINELA_AREA")
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn la_ruta_relativa_se_resuelve_contra_el_area() {
        let caja = std::env::temp_dir().join("sentinela-contexto-raiz");
        std::fs::create_dir_all(caja.join("otro")).ok();
        let ctx = Contexto {
            area: caja.clone(),
            ajustes: Ajustes { lugar: "taller".into(), host: "dev66".into(), modo: "cohospedado".into(), dir_remoto: "/home/dev/taller".into(),
                               target_base: "/var/tmp/glory-target".into(), lock: "cm-heavy".into() },
            taller: Taller::default(),
            registro: Registro { proyectos: Vec::new() },
        };
        let ficha = serde_json::from_str::<Ficha>(r#"{"id":"x","ruta":"./otro"}"#).ok();
        assert!(ficha.is_some(), "una ficha mínima debe parsear");
        assert!(ficha.is_some_and(|f| ctx.raiz(&f).ends_with("otro")));
    }

    #[test]
    fn la_ruta_con_dos_puntos_queda_dentro_del_area() {
        let caja = std::env::temp_dir().join("sentinela-contexto-dos-puntos");
        std::fs::create_dir_all(caja.join("app")).ok();
        let ctx = Contexto {
            area: caja.clone(),
            ajustes: Ajustes { lugar: "taller".into(), host: "dev66".into(), modo: "cohospedado".into(), dir_remoto: "/home/dev/taller".into(),
                               target_base: "/var/tmp/glory-target".into(), lock: "cm-heavy".into() },
            taller: Taller::default(),
            registro: Registro { proyectos: Vec::new() },
        };
        let ficha = serde_json::from_str::<Ficha>(r#"{"id":"app","ruta":"../app"}"#).ok();
        // `../app` relativa a workspace-manager equivale a `app` en la raíz del área.
        assert!(ficha.is_some_and(|f| ctx.raiz(&f).ends_with("app") && ctx.raiz(&f).starts_with(&caja)));
    }
}
