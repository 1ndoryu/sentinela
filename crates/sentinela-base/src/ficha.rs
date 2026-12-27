/*! Ficha de un proyecto tal como la declara la tabla `[registro]` de `config.toml`.

[por que se lee de la config] Desde `S7` `config.toml` es la única fuente de qué proyectos existen,
cómo se arrancan y en qué puertos; `sentinela` no lee nada de `workspace-manager/config/`.

[por que `deny_unknown_fields` fuera] El registro lleva claves que `sentinela` no usa hoy
(`tokenPulse`, `despliegue`, `higieneRust`…). Rechazarlas convertiría una mejora del tablero en un
`up` roto sin relación con el cambio.

[por que el modo `build` se materializa aquí] `entradaEfectiva` sustituye puertos, botones y
healths del bloque `build`; el resto del ciclo trabaja sobre la ficha ya resuelta y no repite esa
decisión en cada paso. */

use std::collections::BTreeSet;

use serde::Deserialize;

/// Un comando: lista de argumentos. `cargo run --bin x` es `["cargo","run","--bin","x"]`.
pub type Argv = Vec<String>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Modo {
    Dev,
    Build,
}

impl Modo {
    pub fn como_texto(self) -> &'static str {
        match self {
            Modo::Dev => "dev",
            Modo::Build => "build",
        }
    }
}

/// Un health check: puerto, ruta y, si el 200 no basta, el texto que debe aparecer.
#[derive(Debug, Clone, Deserialize)]
pub struct Health {
    pub puerto: u16,
    #[serde(default = "raiz_health")]
    pub ruta: String,
    #[serde(default)]
    pub marcador: Option<String>,
}

fn raiz_health() -> String { "/".to_owned() }

/// Bloque de modo `build`: puertos y botones distintos del modo dev.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BloqueBuild {
    #[serde(default)]
    pub puertos: Vec<u16>,
    #[serde(default)]
    pub puertos_locales: Option<Vec<u16>>,
    #[serde(default)]
    pub boton: Option<Vec<Argv>>,
    #[serde(default)]
    pub healths: Option<Vec<Health>>,
    #[serde(default)]
    pub construir_front: Vec<Argv>,
    #[serde(default)]
    pub dist_front: Option<String>,
    /// Carpeta del front en el proyecto (`build.front`); si falta se deriva de `distFront`.
    #[serde(default)]
    pub front: Option<String>,
    #[serde(default)]
    pub autologin_dev: bool,
}

impl BloqueBuild {
    /// Carpeta del front: `front` si la ficha lo declara; si no, el padre de `distFront`
    /// (`interfaz/dist` → `interfaz`); si no hay ninguno, `frontend` (SG-68 REV-04).
    pub fn carpeta_front(&self) -> String {
        if let Some(f) = self.front.as_deref().map(str::trim).filter(|s| !s.is_empty()) { return f.to_owned(); }
        if let Some(d) = self.dist_front.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            let d = d.trim_end_matches('/');
            if let Some(i) = d.rfind('/') { if i > 0 { return d[..i].to_owned(); } }
        }
        "frontend".to_owned()
    }
}

/// `bdDesdeLocal`: el proyecto refresca su base del taller desde el portátil y estas tablas se contean.
#[derive(Debug, Clone, Deserialize)]
pub struct BdDesdeLocal {
    #[serde(default)]
    pub verificar: Vec<String>,
}

/// Lo que la ficha declara de su aplicación de escritorio (`appEscritorio` en `config.toml`: `srcTauri`, `front`, `instalado`).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppEscritorio {
    #[serde(default)]
    pub src_tauri: Option<String>,
    #[serde(default)]
    pub front: Option<String>,
    #[serde(default)]
    pub instalado: Option<String>,
}

/// Entrada del registro, con lo que consume el mando del taller.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Ficha {
    pub id: String,
    #[serde(default)]
    pub ruta: String,
    /// `activo` (por defecto), `ignorado` o `legacy`: los dos últimos quedan fuera de los barridos.
    #[serde(default)]
    pub estado: Option<String>,
    #[serde(default)]
    pub host: Option<String>,
    #[serde(default)]
    pub boton: Vec<Argv>,
    #[serde(default)]
    pub boton_remoto: Option<Vec<Argv>>,
    #[serde(default)]
    pub puertos: Vec<u16>,
    #[serde(default)]
    pub puertos_remotos: Option<Vec<u16>>,
    #[serde(default)]
    pub puertos_locales: Option<Vec<u16>>,
    #[serde(default)]
    pub healths: Vec<Health>,
    #[serde(default)]
    pub modo: Option<Modo>,
    #[serde(default)]
    pub build: Option<BloqueBuild>,
    #[serde(default)]
    pub tunel_ssh: Option<bool>,
    #[serde(default)]
    pub tuneles_extra: Vec<[u16; 2]>,
    #[serde(default)]
    pub tunel_portatil: Vec<[u16; 2]>,
    #[serde(default)]
    pub tunel_inverso: Vec<[u16; 2]>,
    #[serde(default)]
    pub env: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub env_remoto: Option<EnvRemoto>,
    #[serde(default)]
    pub precompilar: Vec<Argv>,
    #[serde(default)]
    pub dependencias: Vec<String>,
    #[serde(default)]
    pub arranque_ms: Option<u64>,
    #[serde(default)]
    pub permanente: bool,
    /// Alias deprecado de `permanente`; el registro antiguo lo usa.
    #[serde(default)]
    pub supervisar: bool,
    #[serde(default)]
    pub sin_servicio: bool,
    #[serde(default)]
    pub bd_desde_local: Option<BdDesdeLocal>,
    /// `bdSqlite` (SG-93): el proyecto usa SQLite embebido con su propia `DATABASE_URL`:
    /// no se crea base PostgreSQL del taller ni se sustituye su URL en el entorno.
    #[serde(default)]
    pub bd_sqlite: Option<bool>,
    #[serde(default)]
    pub consume_artefacto: Option<ConsumoArtefacto>,
    #[serde(default)]
    pub app_escritorio: Option<AppEscritorio>,
    /// Binario CLI de Windows (sin ventana): `sentinela app` lo compila y lo instala igual.
    #[serde(default)]
    pub app_cli: Option<AppCli>,
    /// Binario GUI de Windows: se prueba por hash, sin lanzarlo (SG-20).
    #[serde(default)]
    pub app_gui: Option<AppGui>,
    /// Fuera de los barridos sin salir de la gestion (SG-7).
    #[serde(default)]
    pub sin_escanear: bool,
    /// Comandos declarados de la ficha: build, gate, test-archivo, typecheck (SG-8).
    #[serde(default)]
    pub comandos: std::collections::BTreeMap<String, String>,
}

/// `appCli`: un `.exe` de consola que se compila con `cargo xwin` y se prueba con `--version`.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppCli {
    /// Nombre del binario dentro del crate (`[[bin]] name`).
    pub binario: String,
    /// Ruta local donde queda instalado (con `.exe`).
    pub instalado: String,
    /// Paquete del workspace, si el binario no está en el paquete raíz.
    #[serde(default)]
    pub paquete: Option<String>,
    /// Carpeta de `lld-link` en el taller (`/usr/lib/llvm-18/bin`), si no está en el PATH.
    #[serde(default)]
    pub prepath: Option<String>,
    /// Variables `K=V` para el build (una por elemento).
    #[serde(default)]
    pub env: Vec<String>,
}

/// `appGui`: un `.exe` con ventana que no contesta `--version`; se verifica por hash.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppGui {
    /// Paquete del workspace que contiene el binario.
    pub paquete: String,
    /// Nombre del binario dentro del crate (sin `.exe`).
    pub binario: String,
    /// Ruta local donde queda instalado (con `.exe`).
    pub instalado: String,
    /// Carpeta del front que el plugin empotra, si la hay.
    #[serde(default)]
    pub front: Option<String>,
    /// Carpeta de `lld-link` en el taller, si no esta en el PATH.
    #[serde(default)]
    pub prepath: Option<String>,
    /// Variables `K=V` para el build (una por elemento).
    #[serde(default)]
    pub env: Vec<String>,
}

/// `"todo"` o la lista de claves que viajan al taller.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum EnvRemoto {
    Todo(String),
    Claves(Vec<String>),
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConsumoArtefacto {
    pub proyecto: String,
    #[serde(default)]
    pub ruta: Option<String>,
    #[serde(default)]
    pub producto: Option<String>,
    #[serde(default)]
    pub instalado: Option<String>,
}

/// Raíz del registro tal como la escribe el tablero.
#[derive(Debug, Clone, Deserialize)]
pub struct Registro {
    #[serde(default)]
    pub proyectos: Vec<Ficha>,
}

/// La config entera lleva `[registro]` entre otras tablas: se deserializa solo esa sección.
#[derive(Deserialize)]
struct ConRegistro {
    registro: Registro,
}

impl Registro {
    /// Lee `[[registro.proyectos]]` de `config.toml` (la ruta de `SENTINELA_CONFIG` o la del usuario).
    pub fn leer() -> anyhow::Result<Self> {
        let ruta = crate::config::ruta_config();
        let texto = std::fs::read_to_string(&ruta)
            .map_err(|e| anyhow::anyhow!("no se pudo leer {}: {e}", ruta.display()))?;
        let con: ConRegistro = toml::from_str(&texto)
            .map_err(|e| anyhow::anyhow!("{} no tiene un [registro] válido: {e}", ruta.display()))?;
        Ok(con.registro)
    }

    /// Busca por id exacto. El registro no promete orden, así que no se asume.
    pub fn por_id(&self, id: &str) -> Option<&Ficha> {
        self.proyectos.iter().find(|p| p.id == id)
    }
}

impl Ficha {
    /// Modo a usar: el pedido por la línea de órdenes, el declarado, o `build` si hay bloque.
    ///
    /// [por que `build` por defecto] En el taller se sirve el front compilado; `dev` es lo excepcional
    /// y se pide a propósito (AGENTS §2).
    pub fn modo_efectivo(&self, pedido: Option<Modo>) -> Modo {
        pedido.or(self.modo).unwrap_or(if self.build.is_some() { Modo::Build } else { Modo::Dev })
    }

    /// Puertos que escuchal taller en este modo.
    pub fn puertos_remotos(&self, modo: Modo) -> Vec<u16> {
        match (modo, &self.build) {
            (Modo::Build, Some(b)) => b.puertos.clone(),
            _ => self.puertos_remotos.clone().unwrap_or_else(|| self.puertos.clone()),
        }
    }

    /// Puerto del portátil para cada puerto remoto, alineado por índice.
    pub fn puertos_locales(&self, modo: Modo) -> Vec<u16> {
        let remotos = self.puertos_remotos(modo);
        let locales = match (modo, &self.build) {
            (Modo::Build, Some(b)) => b.puertos_locales.clone().or_else(|| self.puertos_locales.clone()),
            _ => self.puertos_locales.clone(),
        };
        remotos.iter().enumerate()
            .map(|(i, p)| locales.as_ref().and_then(|l| l.get(i)).copied().unwrap_or(*p))
            .collect()
    }

    /// Botones que el taller ejecuta en este modo.
    pub fn botones(&self, modo: Modo) -> Vec<Argv> {
        match (modo, &self.build) {
            (Modo::Build, Some(b)) if b.boton.is_some() => b.boton.clone().unwrap_or_default(),
            _ => self.boton_remoto.clone().unwrap_or_else(|| self.boton.clone()),
        }
    }

    /// Health checks del modo.
    pub fn healths(&self, modo: Modo) -> Vec<Health> {
        match (modo, &self.build) {
            (Modo::Build, Some(b)) => b.healths.clone().unwrap_or_default(),
            _ => self.healths.clone(),
        }
    }

    /// El túnel se usa por defecto: `tunelSsh: false` es la excepción de un proyecto que se expone
    /// por Cloudflare desdel taller y no necesita reenvíos al portátil.
    pub fn usa_tunel(&self) -> bool { self.tunel_ssh.unwrap_or(true) }

    pub fn es_permanente(&self) -> bool { self.permanente || self.supervisar }

    /// Ruta de sondeo de un puerto: la de su health check o `/`.
    pub fn ruta_sonda(&self, modo: Modo, puerto: u16) -> (String, Option<String>) {
        self.healths(modo).into_iter().find(|h| h.puerto == puerto)
            .map_or_else(|| ("/".to_owned(), None), |h| (h.ruta, h.marcador))
    }

    /// Puertos de los dos modos: al cambiar de modo, la sesión del otro queda viva y hay que pararla.
    pub fn puertos_todos(&self) -> Vec<u16> {
        let mut todos: BTreeSet<u16> = self.puertos_remotos(Modo::Dev).into_iter().collect();
        todos.extend(self.puertos_remotos(Modo::Build));
        todos.into_iter().collect()
    }

    /// Puertos locales de los dos modos, para cerrar túneles huérfanos al cambiar de modo.
    pub fn locales_todos(&self) -> Vec<u16> {
        let mut todos: BTreeSet<u16> = self.puertos_locales(Modo::Dev).into_iter().collect();
        todos.extend(self.puertos_locales(Modo::Build));
        todos.into_iter().collect()
    }

    /// Pares `[local, remoto]` que el túnel del portátil debe llevar en este modo.
    pub fn pares_tunel(&self, modo: Modo) -> Vec<(u16, u16)> {
        let mut pares: Vec<(u16, u16)> = Vec::new();
        if self.usa_tunel() {
            for (l, r) in self.puertos_locales(modo).into_iter().zip(self.puertos_remotos(modo)) {
                pares.push((l, r));
            }
        }
        for [l, r] in &self.tunel_portatil { pares.push((*l, *r)); }
        // Deduplicar conservando el orden: dos `-L` al mismo puerto local hacen fallar el ssh.
        let mut vistos = BTreeSet::new();
        pares.retain(|par| vistos.insert(*par));
        pares
    }

    /// Pares `[puerto del taller, puerto portátil]` del túnel inverso (`-R`).
    pub fn pares_inversos(&self) -> Vec<(u16, u16)> {
        let mut vistos = BTreeSet::new();
        self.tunel_inverso.iter().map(|[a, b]| (*a, *b)).filter(|p| vistos.insert(*p)).collect()
    }

    /// Tiempo de arranque tolerado antes de declarar el `up` fallido.
    pub fn arranque_ms(&self) -> u64 { self.arranque_ms.unwrap_or(60_000) }
}

#[cfg(test)]
mod pruebas {

    #[test]
    fn sg68_carpeta_front_desde_front_o_dist() {
        let por_dist = super::BloqueBuild { dist_front: Some("interfaz/dist".to_owned()), ..Default::default() };
        assert_eq!(por_dist.carpeta_front(), "interfaz");
        let declarada = super::BloqueBuild { front: Some("ui".to_owned()), dist_front: Some("interfaz/dist".to_owned()), ..Default::default() };
        assert_eq!(declarada.carpeta_front(), "ui");
        assert_eq!(super::BloqueBuild::default().carpeta_front(), "frontend");
    }
    use super::*;

    fn ficha(json: &str) -> anyhow::Result<Ficha> { Ok(serde_json::from_str(json)?) }

    #[test]
    fn el_modo_build_sustituye_puertos_y_botones() -> anyhow::Result<()> {
        let f = ficha(r#"{"id":"x","puertos":[3100],"boton":[["npm","run","dev"]],
            "build":{"puertos":[3200],"boton":[["cargo","run"]],"construirFront":[["npm","run","build"]]}}"#)?;
        assert_eq!(f.modo_efectivo(None), Modo::Build);
        assert_eq!(f.puertos_remotos(Modo::Build), vec![3200]);
        assert_eq!(f.puertos_remotos(Modo::Dev), vec![3100]);
        assert_eq!(f.botones(Modo::Build), vec![vec!["cargo".to_owned(), "run".to_owned()]]);
        Ok(())
    }

    #[test]
    fn sin_bloque_build_el_modo_es_dev() -> anyhow::Result<()> {
        let f = ficha(r#"{"id":"y","puertos":[3100],"boton":[["npm","run","dev"]]}"#)?;
        assert_eq!(f.modo_efectivo(None), Modo::Dev);
        assert_eq!(f.modo_efectivo(Some(Modo::Build)), Modo::Build);
        Ok(())
    }

    #[test]
    fn los_puertos_locales_se_alinean_por_indice() -> anyhow::Result<()> {
        let f = ficha(r#"{"id":"z","puertos":[3100,3101],"puertosLocales":[4100],"boton":[]}"#)?;
        assert_eq!(f.puertos_locales(Modo::Dev), vec![4100, 3101]);
        Ok(())
    }

    #[test]
    fn el_tunel_no_repite_reenvios() -> anyhow::Result<()> {
        let f = ficha(r#"{"id":"w","puertos":[3100],"boton":[],"tunelPortatil":[[3100,3100],[5000,5000]]}"#)?;
        assert_eq!(f.pares_tunel(Modo::Dev), vec![(3100, 3100), (5000, 5000)]);
        let sin = ficha(r#"{"id":"v","puertos":[3100],"boton":[],"tunelSsh":false}"#)?;
        assert!(sin.pares_tunel(Modo::Dev).is_empty());
        Ok(())
    }

    #[test]
    fn app_gui_comandos_y_sin_escanear_se_leen_de_la_ficha() -> anyhow::Result<()> {
        let texto = "[[registro.proyectos]]\nid = \"x\"\nsinEscanear = true\n[registro.proyectos.appGui]\npaquete = \"p\"\nbinario = \"b\"\ninstalado = \"C:/x/b.exe\"\n[registro.proyectos.comandos]\ngate = \"sh -c 'cargo check' gate\"\n";
        let con: ConRegistro = toml::from_str(texto)?;
        let f = &con.registro.proyectos[0];
        assert!(f.sin_escanear);
        let gui = f.app_gui.as_ref().ok_or_else(|| anyhow::anyhow!("falta appGui"))?;
        assert_eq!(gui.paquete, "p");
        assert_eq!(gui.binario, "b");
        assert_eq!(gui.instalado, "C:/x/b.exe");
        assert_eq!(f.comandos.get("gate").map(String::as_str), Some("sh -c 'cargo check' gate"));
        Ok(())
    }

    #[test]
    fn app_escritorio_lee_src_tauri_en_camel_case() -> anyhow::Result<()> {
        // La config usa `[registro.proyectos.appEscritorio]` con `srcTauri`; sin camelCase se caía
        // al valor por defecto `src-tauri` y `sentinela app` decía que no era app de escritorio.
        let con: ConRegistro = toml::from_str(
            "[[registro.proyectos]]\nid = \"x\"\n[registro.proyectos.appEscritorio]\nfront = \"clients/desktop\"\nsrcTauri = \"clients/desktop/src-tauri\"\ninstalado = \"C:/x/x.exe\"\n",
        )?;
        let app = con.registro.proyectos[0].app_escritorio.as_ref()
            .ok_or_else(|| anyhow::anyhow!("falta appEscritorio"))?;
        assert_eq!(app.src_tauri.as_deref(), Some("clients/desktop/src-tauri"));
        assert_eq!(app.front.as_deref(), Some("clients/desktop"));
        assert_eq!(app.instalado.as_deref(), Some("C:/x/x.exe"));
        Ok(())
    }

    #[test]
    fn bloque_build_lee_construir_front_y_dist_front_en_camel_case() -> anyhow::Result<()> {
        // La config usa `[registro.proyectos.build]` con `construirFront` y `distFront`; sin
        // camelCase el campo quedaba vacio y `sentinela up` fallaba diciendo que faltaba.
        let con: ConRegistro = toml::from_str(
            "[[registro.proyectos]]\nid = \"x\"\nmodo = \"build\"\n[registro.proyectos.build]\nconstruirFront = [[\"npm\", \"run\", \"build\"]]\ndistFront = \"interfaz/dist\"\npuertosLocales = [14175]\npuertos = [4175]\n",
        )?;
        let build = con.registro.proyectos[0].build.as_ref()
            .ok_or_else(|| anyhow::anyhow!("falta build"))?;
        assert_eq!(build.construir_front, vec![vec!["npm".to_owned(), "run".to_owned(), "build".to_owned()]]);
        assert_eq!(build.dist_front.as_deref(), Some("interfaz/dist"));
        assert_eq!(build.puertos_locales, Some(vec![14175]));
        Ok(())
    }

    #[test]
    fn los_puertos_de_los_dos_modos_se_unen_sin_repetir() -> anyhow::Result<()> {
        let f = ficha(r#"{"id":"u","puertos":[3100],"boton":[],"build":{"puertos":[3100,3200],"construirFront":[]}}"#)?;
        assert_eq!(f.puertos_todos(), vec![3100, 3200]);
        Ok(())
    }
}
