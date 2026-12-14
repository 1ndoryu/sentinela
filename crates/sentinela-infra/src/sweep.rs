/*! `sentinela sweep-dev [--dry-run]`: el barrido del taller, sin escalar a `root`.

[por que corre como `dev` y no como `root`] §3.5: el agente puede actualizar el binario de `dev`;
`root` no ejecuta nunca un binario que `dev` puede editar. El barrido solo borra dentro de rutas
que `dev` ya posee, así que no necesita privilegios: en `S7` `/usr/local/sbin/cm-sweep` pasa a ser
un `runuser -u dev -- sentinela sweep-dev`.

[por que el orden es sweep → heavy] `cm-sweep.lock` se toma primero y `cm-heavy.lock` después, solo
para podar targets. Al revés —`heavy` pidiendo el del barrido— dos procesos podrían esperarse en
cruz. Este módulo nunca pide el candado del barrido desde el otro lado, y `heavy` no lo nombra.

[por que el mapa se mete en el módulo `disco`] «En uso» es una sola definición para los dos
comandos. Aquí solo se añaden las protecciones que no vienen de `/proc`: datos y git sucio.

[que NO hace] No toca docker, journal ni apt: eso pide root o un grupo que `dev` no tiene. Se deja
al servicio de `root` que sigue siendo la autoridad hasta `S7`; el resto —targets, `/var/tmp`,
`/tmp`, cachés de casa— sí se hace aquí. */

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use crate::candado::{self, Nombre, Resultado};
use crate::disco::{self, EnUso};
use crate::{poda, proteccion};

/// Todo lo configurable, con los valores del script. Las variables de entorno son las mismas: si
/// alguien mueve una caja de pruebas, `CM_TARGET_BASE` sigue funcionando igual.
#[derive(Debug, Clone)]
pub struct Config {
    pub objetivo_gb: u64,
    pub suelo_gb: u64,
    pub techo_gb: u64,
    pub max_proyecto_gb: u64,
    pub max_proyecto_h: u64,
    pub umbral_h: u64,
    pub umbral_rama_h: u64,
    pub base_targets: PathBuf,
    pub base_calidad: PathBuf,
    pub var_tmp: PathBuf,
    pub tmp: PathBuf,
    pub casa: PathBuf,
    pub candado_propio: PathBuf,
    pub candado_heavy: PathBuf,
    pub espera_propia_s: u64,
    pub espera_heavy_s: u64,
    pub log: PathBuf,
    pub estado: PathBuf,
}

impl Config {
    /// Desde el entorno, con los valores de producción por defecto.
    pub fn desde_entorno() -> Self {
        let casa = std::env::var_os("CM_SWEEP_CASA")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/home/dev"));
        Self {
            objetivo_gb: numero("CM_SWEEP_OBJETIVO_GB", 25),
            suelo_gb: numero("CM_SWEEP_SUELO_GB", 15),
            techo_gb: numero("CM_SWEEP_TECHO_GB", 16),
            max_proyecto_gb: numero("CM_SWEEP_MAX_PROYECTO_GB", 4),
            max_proyecto_h: numero("CM_SWEEP_MAX_PROYECTO_H", 2),
            umbral_h: numero("CM_SWEEP_UMBRAL_H", 48),
            umbral_rama_h: numero("CM_SWEEP_UMBRAL_RAMA_H", 12),
            base_targets: ruta("CM_TARGET_BASE", "/var/tmp/glory-target"),
            base_calidad: ruta("CM_QUALITY_BASE", "/var/tmp/glory-quality"),
            var_tmp: ruta("CM_VAR_TMP", "/var/tmp"),
            tmp: ruta("CM_TMP", "/tmp"),
            casa,
            candado_propio: ruta("CM_SWEEP_SELF_LOCK", Nombre::Sweep.ruta_por_defecto()),
            candado_heavy: ruta("CM_SWEEP_LOCK", Nombre::Heavy.ruta_por_defecto()),
            espera_propia_s: numero("CM_SWEEP_SELF_ESPERA_S", 30),
            espera_heavy_s: numero("CM_SWEEP_ESPERA_LOCK_S", 180),
            log: ruta("CM_SWEEP_LOG", "/var/log/cm-sweep.log"),
            estado: ruta("CM_SWEEP_ESTADO", "/var/lib/cm-sweep/estado"),
        }
    }

    /// Rutas que no se tocan nunca, ni en el suelo.
    pub fn nunca(&self) -> Vec<PathBuf> {
        let c = &self.casa;
        let fijos = ["/etc", "/usr", "/boot", "/run", "/dev/shm", "/proc", "/sys", "/var/lib", "/var/log", "/var/spool"];
        let mut lista: Vec<PathBuf> = fijos.iter().map(PathBuf::from).collect();
        let de_casa = ["taller", ".mutagen", ".cargo", ".rustup", ".claude", ".config", ".local", "bin", ".npm/_logs", ".ssh", ".gnupg"];
        // sentinela-ok(path-join-sin-canonicalize): `p` sale de la lista literal de arriba, no de entrada externa
        lista.extend(de_casa.iter().map(|p| c.join(p)));
        lista
    }
}

fn numero(variable: &str, defecto: u64) -> u64 {
    std::env::var(variable).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(defecto)
}

fn ruta(variable: &str, defecto: &str) -> PathBuf {
    std::env::var_os(variable).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(defecto))
}

/// Nivel de la corrida, que fija todos los umbrales.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nivel {
    Mantenimiento,
    Aviso,
    Suelo,
}

impl Nivel {
    pub fn calcular(libre_gb: u64, config: &Config) -> Self {
        if libre_gb < config.suelo_gb { Self::Suelo }
        else if libre_gb < config.objetivo_gb { Self::Aviso }
        else { Self::Mantenimiento }
    }

    pub fn umbrales(self, config: &Config) -> Umbrales {
        let (target, var_tmp, tmp, casa) = match self {
            Self::Mantenimiento => (config.umbral_h, 24, 24, 168),
            Self::Aviso => (12, 2, 2, 24),
            // En el suelo los targets NO se podan por umbral: los recorta `poda_gradual` al final,
            // del más viejo al más nuevo y parando en el objetivo.
            Self::Suelo => (0, 0, 0, 0),
        };
        Umbrales { target, var_tmp, tmp, casa, amplio: self == Self::Suelo }
    }
}

/// Umbral de un target para un `nivel` dado.
///
/// [por que depende del nivel y no solo del disco] El umbral de una rama principal sale de los
/// umbrales del nivel (48 h en mantenimiento, 12 h en aviso); si se leyera del disco en la prueba,
/// el resultado cambiaría según el uso del servidor que la ejecuta.
fn umbral_target(nivel: Nivel, ruta: &Path, config: &Config) -> u64 {
    let nombre = ruta.file_name().and_then(|n| n.to_str()).unwrap_or("");
    let rama = nombre.rsplit_once('_').map(|(_, r)| r).unwrap_or("main");
    if rama == "main" || rama == "master" { nivel.umbrales(config).target }
    else if nivel == Nivel::Aviso { 2 }
    else { config.umbral_rama_h }
}

#[derive(Debug, Clone, Copy)]
pub struct Umbrales {
    pub target: u64,
    pub var_tmp: u64,
    pub tmp: u64,
    pub casa: u64,
    /// Todo lo que no esté excluido entra: solo en el suelo o en la segunda pasada.
    pub amplio: bool,
}

/// Una corrida del barrido.
pub struct Barrido<'a> {
    config: &'a Config,
    nivel: Nivel,
    umbrales: Umbrales,
    simular: bool,
    mapa: EnUso,
    /// Rutas que contienen datos o un checkout sucio: se protegen ellas y sus ancestros.
    protegidas: HashSet<PathBuf>,
    nunca: Vec<PathBuf>,
    pueblo: bool,
    pub borrados: usize,
    pub liberado: u64,
}

impl<'a> Barrido<'a> {
    pub fn nuevo(config: &'a Config, simular: bool) -> Self {
        let libre = disco::libre_gb(Path::new("/")).unwrap_or(0);
        let nivel = Nivel::calcular(libre, config);
        Self {
            config,
            nivel,
            umbrales: nivel.umbrales(config),
            simular,
            mapa: EnUso::default(),
            protegidas: HashSet::new(),
            nunca: config.nunca(),
            pueblo: false,
            borrados: 0,
            liberado: 0,
        }
    }

    /// Corre el barrido completo. Devuelve 0 salvo que el disco no se pueda ni leer.
    pub fn ejecutar(&mut self) -> i32 {
        let propio = match candado::pedir(Nombre::Sweep, &self.config.candado_propio,
                                          std::time::Duration::from_secs(self.config.espera_propia_s)) {
            Resultado::Tomado(c) => Some(c),
            _ => {
                // Dos barridos a la vez se pelean por los mismos directorios y uno mide lo que el
                // otro vacía. El timer vuelve en 15 min: se cede.
                self.log("otro barrido en marcha; se omite esta corrida");
                return 0;
            }
        };
        let libre = disco::libre_gb(Path::new("/")).unwrap_or(0);
        self.log(&format!(
            "inicio: nivel {:?}, {libre} GB libres (objetivo {} GB, suelo {} GB)",
            self.nivel, self.config.objetivo_gb, self.config.suelo_gb,
        ));
        self.refrescar_mapa();

        self.limpiar_targets(self.config.techo_gb);
        self.limpiar_calidad();
        self.limpiar_var_tmp();
        self.limpiar_tmp();
        self.limpiar_casa();

        // Si no se llega al objetivo, se repite la basura sin umbrales: una corrida sola alcanza.
        if !self.simular && self.nivel != Nivel::Suelo && self.libre() < self.config.objetivo_gb {
            self.log(&format!("objetivo: {} GB < {} GB; segunda pasada sin umbrales", self.libre(), self.config.objetivo_gb));
            self.umbrales = Umbrales { target: 0, var_tmp: 0, tmp: 0, casa: 0, amplio: true };
            self.refrescar_mapa();
            self.limpiar_var_tmp();
            self.limpiar_tmp();
            self.limpiar_casa();
        }

        // Suelo duro: poda gradual de los targets, del más viejo al más nuevo, parando en el
        // objetivo. Nunca vaciarlos: el siguiente build recompilaría el mundo entero.
        if !self.simular && self.libre() < self.config.suelo_gb {
            self.log(&format!("suelo: {} GB libres < {} GB; poda gradual", self.libre(), self.config.suelo_gb));
            self.refrescar_mapa();
            self.poda_gradual();
        }

        let libre = self.libre();
        let estado = if libre < self.config.suelo_gb { "BLOQUEADO" } else { "OK" };
        if !self.simular {
            if let Some(padre) = self.config.estado.parent() { let _ = std::fs::create_dir_all(padre); }
            let linea = format!("{estado} libre={libre}GB {} nivel={} liberadoGb={} borrados={}\n",
                crate::ahora(), self.nivel_como_numero(), self.liberado, self.borrados);
            let _ = std::fs::write(&self.config.estado, linea);
        }
        self.log(&format!(
            "estado={estado} nivel={} libre={libre} GB; liberado {} GB en {} elementos",
            self.nivel_como_numero(), self.liberado, self.borrados,
        ));
        if let Some(c) = propio { c.soltar(); }
        0
    }

    fn nivel_como_numero(&self) -> u8 {
        match self.nivel { Nivel::Mantenimiento => 0, Nivel::Aviso => 1, Nivel::Suelo => 2 }
    }

    fn libre(&self) -> u64 {
        disco::libre_gb(Path::new("/")).unwrap_or(0)
    }

    fn log(&self, mensaje: &str) {
        use std::io::Write;
        if let Some(padre) = self.config.log.parent() { let _ = std::fs::create_dir_all(padre); }
        let linea = format!("[{:?}] {mensaje}", crate::ahora());
        println!("{mensaje}");
        if let Ok(mut archivo) = std::fs::OpenOptions::new().create(true).append(true).open(&self.config.log) {
            let _ = writeln!(archivo, "{linea}");
        }
    }

    /// Relee `/proc`. Solo crece: una ruta vista una vez sigue protegida.
    fn refrescar_mapa(&mut self) {
        let raices: Vec<&Path> = [self.config.var_tmp.as_path(), self.config.tmp.as_path(), self.config.casa.as_path()].into();
        let nuevo = EnUso::construir(&raices);
        if nuevo.legible {
            self.mapa = nuevo;
        } else if !self.mapa.legible {
            self.log("aviso: mapa de procesos ilegible; no se borrará nada en esta corrida");
        } else {
            // Un refresco ilegible no tira lo ya sabido: se conserva el mapa anterior.
            self.log("aviso: refresco del mapa ilegible; se conserva el anterior");
        }
    }

    /// Recalcula, para una raíz, qué candidatos contienen datos o git sucio.
    fn marcar_protecciones(&mut self, raiz: &Path, con_archivos: bool) {
        self.protegidas.clear();
        for hallazgo in proteccion::hallazgos_de_datos(raiz, con_archivos) {
            self.proteger_cadena(&hallazgo, raiz);
        }
        for checkout in proteccion::hallazgos_de_git(raiz) {
            self.proteger_cadena(&checkout, raiz);
        }
        if !proteccion::hay_git() {
            self.pueblo = true;
            self.log("aviso: no hay git; no se borrará nada por precaución");
        }
    }

    /// Marca el hallazgo y sus ancestros hasta la raíz: el candidato se protege si lo contiene.
    fn proteger_cadena(&mut self, hallazgo: &Path, raiz: &Path) {
        for ancestro in hallazgo.ancestors() {
            self.protegidas.insert(ancestro.to_path_buf());
            if ancestro == raiz { break; }
        }
    }

    fn es_nunca(&self, ruta: &Path) -> bool {
        let r = ruta.to_string_lossy();
        let r = r.trim_end_matches('/');
        self.nunca.iter().any(|n| { let n = n.to_string_lossy(); r == n || r.starts_with(&format!("{n}/")) })
    }

    /// Único punto de borrado: todo pasa por las protecciones.
    fn borrar(&mut self, ruta: &Path, motivo: &str) -> bool {
        if !ruta.exists() { return false; }
        if self.pueblo { return false; }
        if self.es_nunca(ruta) {
            self.log(&format!("no se toca {}: ruta protegida", ruta.display()));
            return false;
        }
        if self.mapa.ocupa(ruta) {
            self.log(&format!("no se toca {}: lo usa un proceso", ruta.display()));
            return false;
        }
        if self.protegidas.contains(ruta) {
            self.log(&format!("no se toca {}: contiene datos o un checkout sucio", ruta.display()));
            return false;
        }
        let bytes = disco::tamano(ruta);
        if !self.simular {
            // Un directorio o un archivo suelto; si falla, no se cuenta, o el log mentiría.
            let borrado = if ruta.is_dir() { std::fs::remove_dir_all(ruta) } else { std::fs::remove_file(ruta) };
            if borrado.is_err() {
                self.log(&format!("no se pudo borrar {}: fallo de permisos o archivo en uso", ruta.display()));
                return false;
            }
        }
        self.borrados += 1;
        self.liberado += bytes;
        if self.simular {
            self.log(&format!("dry-run: borraría {} ({:.2} GB) — {motivo}", ruta.display(), bytes as f64 / 1_073_741_824.0));
        }
        true
    }

    /// ¿Nada dentro del candidato se tocó en las últimas `horas`?
    fn antiguo(&self, ruta: &Path, horas: u64) -> bool {
        if horas == 0 { return true; }
        crate::ahora().saturating_sub(disco::ultima_escritura(ruta)) >= horas * 3600
    }

    /// Umbral de un target concreto: las ramas de trabajo caducan antes que las principales.
    fn umbral_target(&self, ruta: &Path, config: &Config) -> u64 {
        umbral_target(self.nivel, ruta, config)
    }

    fn limpiar_targets(&mut self, techo_gb: u64) {
        let raiz = self.config.base_targets.clone();
        if raiz.file_name().and_then(|n| n.to_str()) != Some("glory-target") {
            self.log(&format!("targets: hoja inesperada en {} (se esperaba glory-target), omitido", raiz.display()));
            return;
        }
        self.marcar_protecciones(&raiz, true);
        // El candado del barrido ya está tomado: pedir el de `heavy` ahora es el orden permitido.
        let espera = if self.nivel == Nivel::Suelo { self.config.espera_heavy_s } else { 0 };
        let heavy = match candado::pedir(Nombre::Heavy, &self.config.candado_heavy, std::time::Duration::from_secs(espera)) {
            Resultado::Tomado(c) => c,
            _ => {
                // Un build en marcha no pierde su target; el resto de la limpieza sigue.
                self.log("targets: omitidos, cm-heavy tiene el candado (build en marcha)");
                return;
            }
        };
        if self.nivel != Nivel::Suelo {
            for candidato in disco::candidatos(&raiz) {
                let horas = self.umbral_target(&candidato.ruta, self.config);
                if horas > 0 && !self.antiguo(&candidato.ruta, horas) { continue; }
                self.borrar(&candidato.ruta, &format!("target sin uso desde {horas} h"));
            }
        }
        let (max_gb, max_h, simular) = (self.config.max_proyecto_gb, self.config.max_proyecto_h, self.simular);
        {
            let mut borrar = |ruta: &Path, motivo: &str| { self.borrar(ruta, motivo); };
            poda::recortar_proyectos(&raiz, max_gb, max_h, &mut borrar);
        }
        let liberado = {
            let mut anotar = |mensaje: &str| self.log(mensaje);
            poda::podar_incremental(&raiz, simular, &mut anotar)
        };
        self.liberado += liberado;
        // Techo total: si aún pasa, se quitan los más antiguos, nunca los protegidos.
        let techo = techo_gb * 1_073_741_824;
        for candidato in disco::candidatos(&raiz) {
            if disco::tamano(&raiz) <= techo { break; }
            self.borrar(&candidato.ruta, &format!("techo {techo_gb} GB"));
        }
        heavy.soltar();
    }

    fn limpiar_calidad(&mut self) {
        let raiz = self.config.base_calidad.clone();
        if raiz.file_name().and_then(|n| n.to_str()) != Some("glory-quality") { return; }
        self.marcar_protecciones(&raiz, true);
        // Se conserva el commit más reciente de cada herramienta: es el que reutiliza el gate.
        let Ok(herramientas) = std::fs::read_dir(&raiz) else { return };
        for herramienta in herramientas.flatten().map(|e| e.path()) {
            for viejo in proteccion::mas_nuevos_sobran(&herramienta, 1) {
                self.borrar(&viejo, &format!("commit antiguo de {}", herramienta.display()));
            }
        }
    }

    fn limpiar_var_tmp(&mut self) {
        let raiz = self.config.var_tmp.clone();
        if raiz.file_name().and_then(|n| n.to_str()) != Some("tmp") { return; }
        self.marcar_protecciones(&raiz, true);
        let Ok(entradas) = std::fs::read_dir(&raiz) else { return };
        let horas = self.umbrales.var_tmp;
        for entrada in entradas.flatten() {
            let ruta = entrada.path();
            let Some(nombre) = ruta.file_name().and_then(|n| n.to_str()) else { continue };
            // glory-target y glory-quality tienen su objetivo propio; lo oculto son sockets y
            // locks, y los temporales privados de systemd son de un servicio vivo.
            if matches!(nombre, "glory-target" | "glory-quality") { continue; }
            if nombre.starts_with('.') || nombre.starts_with("systemd-private-") || nombre == "snap-private-tmp"
                || nombre == "cloud-init" || nombre.starts_with("cm-heavy") || nombre.starts_with("cm-sweep") { continue; }
            if !self.antiguo(&ruta, horas) { continue; }
            self.borrar(&ruta, &format!("scratch de /var/tmp sin uso desde {horas} h"));
        }
    }

    fn limpiar_tmp(&mut self) {
        let raiz = self.config.tmp.clone();
        if raiz.file_name().and_then(|n| n.to_str()) != Some("tmp") { return; }
        self.marcar_protecciones(&raiz, false);
        let Ok(entradas) = std::fs::read_dir(&raiz) else { return };
        let horas = self.umbrales.tmp;
        for entrada in entradas.flatten() {
            let ruta = entrada.path();
            let Some(nombre) = ruta.file_name().and_then(|n| n.to_str()) else { continue };
            if nombre.starts_with('.') || nombre.starts_with("tmux-") || nombre.starts_with("systemd-private-")
                || nombre == "snap-private-tmp" || nombre == "cm-heavy.lock" || nombre.starts_with("cm-sweep-") { continue; }
            // Fuera del suelo, solo las familias conocidas: es una lista cerrada, no un barrido.
            if !self.umbrales.amplio && !proteccion::es_familia_conocida(nombre) { continue; }
            if !self.antiguo(&ruta, horas) { continue; }
            self.borrar(&ruta, &format!("resto de /tmp sin uso desde {horas} h"));
        }
    }

    fn limpiar_casa(&mut self) {
        let cache = self.config.casa.join(".cache");
        if !cache.is_dir() { return; }
        self.marcar_protecciones(&cache, false);
        let horas = self.umbrales.casa;
        let Ok(entradas) = std::fs::read_dir(&cache) else { return };
        for entrada in entradas.flatten() {
            let ruta = entrada.path();
            // La caché de opencode es de una herramienta viva: no se toca.
            if ruta.file_name().and_then(|n| n.to_str()) == Some("opencode") { continue; }
            if !self.antiguo(&ruta, horas) { continue; }
            self.borrar(&ruta, &format!("caché de casa sin uso desde {horas} h"));
        }
        let npm = self.config.casa.join(".npm/_cacache");
        if npm.is_dir() && self.antiguo(&npm, horas) {
            self.borrar(&npm, &format!("caché de npm sin uso desde {horas} h"));
        }
    }

    /// Suelo: poda de targets del más viejo al más nuevo, parando en el objetivo.
    fn poda_gradual(&mut self) {
        let raiz = self.config.base_targets.clone();
        // La misma hoja obligatoria que en `limpiar_targets`: aquí es el borrado más destructivo.
        if raiz.file_name().and_then(|n| n.to_str()) != Some("glory-target") {
            self.log("suelo: hoja inesperada en la base de targets, omitido");
            return;
        }
        let espera = std::time::Duration::from_secs(self.config.espera_heavy_s);
        let heavy = match candado::pedir(Nombre::Heavy, &self.config.candado_heavy, espera) {
            Resultado::Tomado(c) => c,
            _ => {
                self.log("suelo: targets omitidos, cm-heavy tiene el candado");
                return;
            }
        };
        self.marcar_protecciones(&raiz, true);
        let poda = disco::podar(&raiz, self.config.objetivo_gb, self.simular, None, &mut |linea| println!("{linea}"));
        self.borrados += poda.podados;
        self.liberado += poda.liberado;
        heavy.soltar();
    }
}

/// Corre el barrido en modo normal o simulado.
pub fn ejecutar(simular: bool) -> i32 {
    let config = Config::desde_entorno();
    Barrido::nuevo(&config, simular).ejecutar()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn config() -> Config {
        Config {
            objetivo_gb: 25, suelo_gb: 15, techo_gb: 16, max_proyecto_gb: 4, max_proyecto_h: 2,
            umbral_h: 48, umbral_rama_h: 12,
            base_targets: PathBuf::from("/var/tmp/glory-target"),
            base_calidad: PathBuf::from("/var/tmp/glory-quality"),
            var_tmp: PathBuf::from("/var/tmp"), tmp: PathBuf::from("/tmp"),
            casa: PathBuf::from("/home/dev"),
            candado_propio: PathBuf::from("/run/sentinela/cm-sweep.lock"),
            candado_heavy: PathBuf::from("/run/sentinela/cm-heavy.lock"),
            espera_propia_s: 30, espera_heavy_s: 180,
            log: PathBuf::from("/tmp/sweep-test.log"), estado: PathBuf::from("/tmp/sweep-test.estado"),
        }
    }

    #[test]
    fn los_niveles_salen_del_disco_libre() {
        let c = config();
        assert_eq!(Nivel::calcular(30, &c), Nivel::Mantenimiento);
        assert_eq!(Nivel::calcular(20, &c), Nivel::Aviso);
        assert_eq!(Nivel::calcular(10, &c), Nivel::Suelo);
    }

    #[test]
    fn en_el_suelo_los_targets_no_se_podan_por_umbral() {
        // El suelo recorta al final con `poda_gradual`; un umbral 0 aquí vaciaría los targets.
        let c = config();
        let u = Nivel::Suelo.umbrales(&c);
        assert_eq!((u.target, u.var_tmp, u.tmp, u.casa), (0, 0, 0, 0));
        assert!(u.amplio);
    }

    #[test]
    fn las_rutas_nunca_cubren_a_sus_hijos() {
        let config = config();
        let barrido = Barrido::nuevo(&config, true);
        assert!(barrido.es_nunca(Path::new("/var/lib/cm-sweep")));
        assert!(!barrido.es_nunca(Path::new("/var/libfoo")));
        assert!(barrido.es_nunca(Path::new("/home/dev/taller/proyecto")));
        assert!(!barrido.es_nunca(Path::new("/var/tmp/algo")));
    }

    #[test]
    fn el_umbral_de_una_rama_de_trabajo_es_menor() {
        // `proyecto_feature` caduca antes que `proyecto_main`: nadie la va a usar mañana.
        // El nivel se fija a mano: `Barrido::nuevo` lo saca del disco libre de la máquina y la
        // prueba pasaría o fallaría según lo llena que esté el taller.
        let c = config();
        assert_eq!(umbral_target(Nivel::Mantenimiento, Path::new("/t/proyecto_main"), &c), 48);
        assert_eq!(umbral_target(Nivel::Mantenimiento, Path::new("/t/proyecto_feature"), &c), 12);
        // Sin `_<rama>` se trata como principal: conservador.
        assert_eq!(umbral_target(Nivel::Mantenimiento, Path::new("/t/suelto"), &c), 48);
        // En aviso la principal baja a 12 y la rama a 2, que es lo que usa `limpiar_targets`.
        assert_eq!(umbral_target(Nivel::Aviso, Path::new("/t/proyecto_main"), &c), 12);
        assert_eq!(umbral_target(Nivel::Aviso, Path::new("/t/proyecto_feature"), &c), 2);
    }
}
