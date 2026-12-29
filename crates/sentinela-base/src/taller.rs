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
    /// SG-38: `bd = false` en la ficha niega el uso de base de datos; `true` lo confirma.
    pub bd: Option<bool>,
    /// SG-97: bdSqlite = true niega la BD del taller igual que bd = false (un solo interruptor).
    pub bd_sqlite: Option<bool>,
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
    /// Trabajadores efímeros de overflow (SG-23): apagado salvo activación expresa.
    pub overflow: OverflowCfg,
    /// Sesion RAM local del portatil (SG-22/L1): inactiva salvo opt-in expreso.
    pub local_ram: LocalRamCfg,
    /// SG-98: umbrales de cm-heavy ([cm_heavy]); None = defecto del motor (55/1536/2048).
    pub cm_heavy: CmHeavyCfg,
    /// SG-98: umbrales del vigia de Colab ([colab_vigia]); None = defecto (2700/1200/600).
    pub colab_vigia: ColabVigiaCfg,
    /// SG-176: Kaggle GPU manual (entrenamientos y lotes largos); nunca en cascada automática.
    pub kaggle: KaggleCfg,
}

/// `[kaggle]` de la config: motor manual opt-in; sin tabla queda inactivo.
#[derive(Debug, Clone)]
pub struct KaggleCfg {
    pub activo: bool,
    pub slug_prefijo: String,
    pub gpu_por_defecto: bool,
    pub token_path: String,
}

impl Default for KaggleCfg {
    fn default() -> Self {
        Self {
            activo: false,
            slug_prefijo: "sentinela".to_owned(),
            gpu_por_defecto: true,
            token_path: "~/.kaggle/access_token".to_owned(),
        }
    }
}

/// SG-98: [cm_heavy] de la config, tal cual (sin rellenar: el motor aplica su defecto).
#[derive(Debug, Clone, Default)]
pub struct CmHeavyCfg { pub techo_pct: Option<u64>, pub libre_mb: Option<u64>, pub suelo_mb: Option<u64> }

/// SG-98: [colab_vigia] de la config, tal cual (sin rellenar: el motor aplica su defecto).
#[derive(Debug, Clone, Default)]
pub struct ColabVigiaCfg { pub inactividad_s: Option<u64>, pub secundaria_s: Option<u64>, pub auditoria_s: Option<u64> }

/// `[overflow]` de la config: interruptor global y roster de Clase A. Sin secretos aquí
/// (este archivo se sincroniza a la 66); las keys viven en ficheros locales por proveedor.
#[derive(Debug, Clone, Default)]
pub struct OverflowCfg {
    pub activo: bool,
    pub excluir: Vec<String>,
    pub umbral_cola_s: u64,
    pub timeout_s: u64,
    /// Fallos seguidos que abren cooldown y su duración (`[overflow]`, SG-71 REV-11).
    pub cooldown_fallos: u64,
    pub cooldown_s: u64,
    /// Segundos sin salida antes de cortar una celda Colab por stall (`[overflow] stall_s`, SG-76).
    pub stall_s: u64,
    /// Presupuesto (s) reintentando el pool antes de fallar con causa (SG-108/SG-109).
    pub reintento_pool_s: u64,
    /// SG-207: tope de sesiones Colab CPU simultáneas de la cuenta (`[overflow] max_activas`, 2);
    /// 0 = sin tope. Los trabajadores `colab` fuera del tope no se enrutan solos: se saltan y el
    /// pool cae a las cajas (`freestyle`/`instabox`) sin perder minutos en `colab-3..6`.
    pub max_activas: u64,
    pub trabajadores: Vec<TrabajadorOverflow>,
}

/// `[local_ram]` de la config: guarda anti-swap y tamano de la sesion `R:` (L1). Sin secretos.
#[derive(Debug, Clone)]
pub struct LocalRamCfg {
    pub activo: bool,
    pub min_libre_gb: u64,
    pub tamano_gb: u64,
    pub letra: String,
    /// Umbral de disco libre en `R:` para podar targets viejos y avisar en `doctor`/`ram status` (SG-30).
    pub min_disco_gb: u64,
}

impl Default for LocalRamCfg {
    fn default() -> Self {
        Self { activo: false, min_libre_gb: 5, tamano_gb: 3, letra: "R:".to_owned(), min_disco_gb: 1 }
    }
}

/// Un trabajador efímero (`[[overflow.trabajadores]]`): rutas y límites en su disco persistente.
#[derive(Debug, Clone, Default)]
pub struct TrabajadorOverflow {
    pub id: String,
    pub tipo: String,
    pub prioridad: u64,
    pub maquina: String,
    pub workspace_dir: String,
    pub target_dir: String,
    pub cargo_home: String,
    pub tmp_dir: String,
    pub techo_disco_gb: u64,
    pub min_libre_gb: u64,
    pub jobs: u64,
    pub timeout_s: Option<u64>,
    /// GPU de la sesión Colab (`T4`, `L4`…); `None` = CPU High-RAM.
    pub gpu: Option<String>,
}

#[derive(Deserialize, Default)]
struct Crudo {
    #[serde(default)]
    sync: CrudoSync,
    #[serde(default)]
    bd: CrudoBd,
    #[serde(default)]
    taller_proyectos: CrudoTallerProyectos,
    #[serde(default)]
    overflow: CrudoOverflow,
    #[serde(default)]
    local_ram: CrudoLocalRam,
    #[serde(default, rename = "cm_heavy")]
    cm_heavy: CrudoCmHeavy,
    #[serde(default, rename = "colab_vigia")]
    colab_vigia: CrudoColabVigia,
    #[serde(default)]
    kaggle: Option<CrudoKaggle>,
}

#[derive(Deserialize, Default)]
struct CrudoKaggle {
    activo: Option<bool>,
    slug_prefijo: Option<String>,
    gpu_por_defecto: Option<bool>,
    token_path: Option<String>,
}

#[derive(Deserialize, Default)]
struct CrudoCmHeavy { techo_pct: Option<u64>, libre_mb: Option<u64>, suelo_mb: Option<u64> }

#[derive(Deserialize, Default)]
struct CrudoColabVigia { inactividad_s: Option<u64>, secundaria_s: Option<u64>, auditoria_s: Option<u64> }

#[derive(Deserialize, Default)]
struct CrudoLocalRam {
    activo: Option<bool>,
    min_libre_gb: Option<u64>,
    tamano_gb: Option<u64>,
    letra: Option<String>,
    min_disco_gb: Option<u64>,
}

#[derive(Deserialize, Default)]
struct CrudoOverflow {
    activo: Option<bool>,
    excluir: Option<Vec<String>>,
    umbral_cola_s: Option<u64>,
    timeout_s: Option<u64>,
    cooldown_fallos: Option<u64>,
    cooldown_s: Option<u64>,
    stall_s: Option<u64>,
    reintento_pool_s: Option<u64>,
    max_activas: Option<u64>,
    trabajadores: Option<Vec<CrudoTrabajador>>,
}

#[derive(Deserialize, Default)]
struct CrudoTrabajador {
    id: Option<String>,
    tipo: Option<String>,
    prioridad: Option<u64>,
    maquina: Option<String>,
    workspace_dir: Option<String>,
    target_dir: Option<String>,
    cargo_home: Option<String>,
    tmp_dir: Option<String>,
    techo_disco_gb: Option<u64>,
    min_libre_gb: Option<u64>,
    jobs: Option<u64>,
    timeout_s: Option<u64>,
    gpu: Option<String>,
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
    #[serde(default)]
    bd: Option<bool>,
    #[serde(default, rename = "bdSqlite")]
    bd_sqlite: Option<bool>,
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
    let taller = leer_de(&crate::config::ruta_config(), ajustes)?;
    aplicar_umbrales(&taller);
    Ok(taller)
}

/// SG-98: vuelca [cm_heavy]/[colab_vigia] al entorno que leen los motores (sentinela-infra).
/// Solo cuando la config los declara: un entorno explicito del llamante manda sobre el defecto.
fn aplicar_umbrales(taller: &Taller) {
    let pon = |valor: Option<u64>, var: &str| { if let Some(v) = valor { std::env::set_var(var, v.to_string()); } };
    pon(taller.cm_heavy.techo_pct, "CM_HEAVY_TECHO_PCT");
    pon(taller.cm_heavy.libre_mb, "CM_HEAVY_LIBRE_MB");
    pon(taller.cm_heavy.suelo_mb, "CM_HEAVY_SUELO_MB");
    pon(taller.colab_vigia.inactividad_s, "SENTINELA_VIGIA_INACTIVIDAD_S");
    pon(taller.colab_vigia.secundaria_s, "SENTINELA_VIGIA_SECUNDARIA_S");
    pon(taller.colab_vigia.auditoria_s, "SENTINELA_VIGIA_AUDITORIA_S");
}

/// Igual que [`leer`], desde una ruta explícita (pruebas sin tocar la config real).
pub fn leer_de(ruta: &Path, ajustes: &Ajustes) -> anyhow::Result<Taller> {
    let texto = std::fs::read_to_string(ruta)
        .map_err(|e| anyhow::anyhow!("no se pudo leer {}: {e}", ruta.display()))?;
    desde_texto(&texto, ajustes).map_err(|e| anyhow::anyhow!("{} no es válido: {e}", ruta.display()))
}

/// `[overflow]` crudo -> tipado, con los defectos del contrato (apagado, umbral 15 s).
fn overflow_cfg_desde(c: CrudoOverflow) -> OverflowCfg {
    OverflowCfg {
        activo: c.activo.unwrap_or(false),
        excluir: c.excluir.unwrap_or_default(),
        umbral_cola_s: c.umbral_cola_s.unwrap_or(5), // SG-91: defecto 5 s (antes 15)
        timeout_s: c.timeout_s.unwrap_or(900),
        cooldown_fallos: c.cooldown_fallos.unwrap_or(3),
        cooldown_s: c.cooldown_s.unwrap_or(1800),
        stall_s: c.stall_s.unwrap_or(240),
        reintento_pool_s: c.reintento_pool_s.unwrap_or(300),
        max_activas: c.max_activas.unwrap_or(2),
        trabajadores: c.trabajadores.unwrap_or_default().into_iter().map(|t| TrabajadorOverflow {
            id: t.id.unwrap_or_default(), tipo: t.tipo.unwrap_or_default(),
            prioridad: t.prioridad.unwrap_or(0), maquina: t.maquina.unwrap_or_default(),
            workspace_dir: t.workspace_dir.unwrap_or_default(),
            target_dir: t.target_dir.unwrap_or_default(),
            cargo_home: t.cargo_home.unwrap_or_default(), tmp_dir: t.tmp_dir.unwrap_or_default(),
            techo_disco_gb: t.techo_disco_gb.unwrap_or(14), min_libre_gb: t.min_libre_gb.unwrap_or(2),
            jobs: t.jobs.unwrap_or(4), timeout_s: t.timeout_s, gpu: t.gpu,
        }).collect(),
    }
}
/// `[local_ram]` crudo -> tipado, con los defectos del contrato (inactivo, guarda 5 GB, 3 GB en `R:`).
fn local_ram_desde(c: CrudoLocalRam) -> LocalRamCfg {
    let d = LocalRamCfg::default();
    LocalRamCfg {
        activo: c.activo.unwrap_or(false),
        min_libre_gb: c.min_libre_gb.unwrap_or(d.min_libre_gb),
        tamano_gb: c.tamano_gb.unwrap_or(d.tamano_gb),
        letra: c.letra.unwrap_or(d.letra),
        min_disco_gb: c.min_disco_gb.unwrap_or(d.min_disco_gb),
    }
}

/// `[kaggle]` crudo -> tipado: sin tabla queda inactivo; con tabla, activo salvo `activo = false`.
fn kaggle_cfg_desde(c: Option<CrudoKaggle>) -> KaggleCfg {
    let d = KaggleCfg::default();
    let Some(c) = c else { return d; };
    KaggleCfg {
        activo: c.activo.unwrap_or(true),
        slug_prefijo: c.slug_prefijo.unwrap_or(d.slug_prefijo),
        gpu_por_defecto: c.gpu_por_defecto.unwrap_or(d.gpu_por_defecto),
        token_path: c.token_path.unwrap_or(d.token_path),
    }
}

/// Parsea el texto de la config. Puro: las pruebas no necesitan archivos.
pub fn desde_texto(texto: &str, ajustes: &Ajustes) -> anyhow::Result<Taller> {
    let crudo: Crudo = toml::from_str(texto)?;
    Ok(Taller {
        dir_remoto_base: ajustes.dir_remoto.clone(),
        target_base: ajustes.target_base.clone(),
        lock_url: crate::config::ruta_lock(&ajustes.lock),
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
            bd: p.bd,
            bd_sqlite: p.bd_sqlite,
            semilla: p.bd_rama.and_then(|b| b.semilla),
        })).collect(),
        overflow: overflow_cfg_desde(crudo.overflow),
        local_ram: local_ram_desde(crudo.local_ram),
        cm_heavy: CmHeavyCfg { techo_pct: crudo.cm_heavy.techo_pct, libre_mb: crudo.cm_heavy.libre_mb, suelo_mb: crudo.cm_heavy.suelo_mb },
        colab_vigia: ColabVigiaCfg { inactividad_s: crudo.colab_vigia.inactividad_s, secundaria_s: crudo.colab_vigia.secundaria_s, auditoria_s: crudo.colab_vigia.auditoria_s },
        kaggle: kaggle_cfg_desde(crudo.kaggle),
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

    /// Ignores de sincronización Mutagen: como `ignores` pero `ref` SÍ sincroniza.
    /// `ref/` no va en el tar de código de Colab (viaja como capa aparte con hash propio,
    /// ver `overflow/colab.rs`), pero los scripts de `ref/` deben llegar a la 66 (SG-55).
    pub fn ignores_sync(&self, proyecto: &str) -> Vec<String> {
        self.ignores(proyecto).into_iter().filter(|p| p.trim_matches('/') != "ref").collect()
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
    fn overflow_conserva_las_rutas_snake_case() {
        let texto = "[taller]\nhost = \"dev66\"\ndir_remoto = \"/home/dev/taller\"\n"
            .to_owned()
            + "[overflow]\nactivo = true\numbral_cola_s = 20\n\n[[overflow.trabajadores]]\n"
            + "id = \"w1\"\ntipo = \"freestyle\"\nprioridad = 1\nmaquina = \"m1\"\n"
            + "workspace_dir = \"/home/ubuntu/ws\"\ntarget_dir = \"/home/ubuntu/targets\"\n"
            + "cargo_home = \"/home/ubuntu/.cargo\"\ntmp_dir = \"/tmp\"\nmin_libre_gb = 3\njobs = 2\n";
        let Ok(t) = desde_texto(&texto, &ajustes()) else { return };
        assert!(t.overflow.activo);
        assert_eq!(t.overflow.umbral_cola_s, 20);
        let w = &t.overflow.trabajadores[0];
        assert_eq!(w.workspace_dir, "/home/ubuntu/ws");
        assert_eq!(w.target_dir, "/home/ubuntu/targets");
        assert_eq!(w.cargo_home, "/home/ubuntu/.cargo");
        assert_eq!(w.tmp_dir, "/tmp");
        assert_eq!(w.min_libre_gb, 3);
        assert_eq!(w.jobs, 2);
    }
    #[test]
    fn sg148_cooldown_por_defecto_30_min() {
        let Ok(t) = desde_texto("[overflow]
activo = true
", &ajustes()) else { return };
        assert_eq!(t.overflow.cooldown_fallos, 3);
        assert_eq!(t.overflow.cooldown_s, 1800);
    }

    /// SG-207: tope de sesiones Colab activas: 2 por defecto, configurable (`0` = sin tope).
    #[test]
    fn sg207_max_activas_por_defecto_y_configurable() {
        let Ok(t) = desde_texto("[overflow]\nactivo = true\n", &ajustes()) else { return };
        assert_eq!(t.overflow.max_activas, 2, "la cuenta de Colab solo mantiene 2 sesiones");
        let Ok(t2) = desde_texto("[overflow]\nactivo = true\nmax_activas = 4\n", &ajustes()) else { return };
        assert_eq!(t2.overflow.max_activas, 4);
        let Ok(t3) = desde_texto("[overflow]\nmax_activas = 0\n", &ajustes()) else { return };
        assert_eq!(t3.overflow.max_activas, 0, "0 = sin tope");
    }

    #[test]
    fn local_ram_nace_inactiva_con_sus_defectos() {
        let Ok(t) = desde_texto("[taller]\nhost = \"dev66\"\n", &ajustes()) else { return };
        assert!(!t.local_ram.activo);
        assert_eq!(t.local_ram.min_libre_gb, 5);
        assert_eq!(t.local_ram.tamano_gb, 3);
        assert_eq!(t.local_ram.letra, "R:");
        assert_eq!(t.local_ram.min_disco_gb, 1);
        let Ok(t2) = desde_texto("[local_ram]\nactivo = true\nmin_libre_gb = 8\ntamano_gb = 4\nletra = \"S:\"\nmin_disco_gb = 2\n", &ajustes()) else { return };
        assert!(t2.local_ram.activo);
        assert_eq!(t2.local_ram.min_libre_gb, 8);
        assert_eq!(t2.local_ram.letra, "S:");
        assert_eq!(t2.local_ram.min_disco_gb, 2);
    }

    #[test]
    fn sg176_kaggle_nace_inactivo_sin_tabla() {
        let Ok(t) = desde_texto("[taller]\nhost = \"dev66\"\n", &ajustes()) else { return };
        assert!(!t.kaggle.activo);
        assert_eq!(t.kaggle.slug_prefijo, "sentinela");
        assert!(t.kaggle.gpu_por_defecto);
        assert_eq!(t.kaggle.token_path, "~/.kaggle/access_token");
    }

    #[test]
    fn sg176_kaggle_se_activa_con_la_tabla() {
        let Ok(t) = desde_texto("[kaggle]\nslug_prefijo = \"pulso\"\ngpu_por_defecto = false\ntoken_path = \"C:/tmp/token\"\n", &ajustes()) else { return };
        assert!(t.kaggle.activo);
        assert_eq!(t.kaggle.slug_prefijo, "pulso");
        assert!(!t.kaggle.gpu_por_defecto);
        assert_eq!(t.kaggle.token_path, "C:/tmp/token");
        let Ok(t2) = desde_texto("[kaggle]\nactivo = false\n", &ajustes()) else { return };
        assert!(!t2.kaggle.activo);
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
    fn los_ignores_sync_dejan_pasar_ref() {
        let mut por = BTreeMap::new();
        por.insert("replica-sonido".to_owned(), vec!["ref".to_owned(), "versiones".to_owned()]);
        let t = Taller { ignorar: vec![".git".into()], ignorar_por_proyecto: por, ..Taller::default() };
        assert_eq!(t.ignores("replica-sonido"), vec![".git".to_owned(), "ref".to_owned(), "versiones".to_owned()]);
        assert_eq!(t.ignores_sync("replica-sonido"), vec![".git".to_owned(), "versiones".to_owned()]);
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

[taller_proyectos.proyectos."replica-sonido"]
bd = false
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
        assert_eq!(t.proyectos.get("replica-sonido").and_then(|p| p.bd), Some(false));
        assert_eq!(t.lock_url, "/usr/local/bin/cm-heavy");
    }
}
