/*! El candado del taller: exclusión exclusiva con dueño visible y espera acotada.

[por que un solo módulo] Los dos candados del taller (`cm-heavy.lock`, `cm-sweep.lock`) solo son
seguros si el orden es siempre el mismo. Aquí no hay forma de tomarlos al revés salvo escribirlo a
mano, y `pedir` dice con qué orden se pidió para que la prueba de deadlock lo pueda comprobar.

[por que `File::lock` de std] Desde Rust 1.89 `std::fs::File` tiene `lock`/`try_lock`/`unlock`
sobre `flock(2)`. El crate prohíbe `unsafe_code`, así que `libc` o `fs2` (que lo traen) no son una
opción: con std el candado es seguro por construcción y no añade una dependencia que pueda fallar
en el taller sin red.

[por que el buzón del dueño va aparte] Un `flock` no guarda quién lo tiene. Escribir el PID en el
mismo archivo del candado mezcla contenido y bloqueo, y truncarlo antes de tomarlo deja al siguiente
leyendo basura. `<lock>.owner` es un archivo distinto que se escribe justo después de adquirir. */

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Los dos candados del taller, en el único orden permitido: sweep antes que heavy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Nombre {
    /// Serializa las corridas del barrido entre sí. No es el dueño de los targets.
    Sweep,
    /// Dueño único de `/var/tmp/glory-target`. Lo toma quien va a compilar o podar targets.
    Heavy,
}

impl Nombre {
    pub fn ruta_por_defecto(self) -> &'static str {
        match self {
            // `/run/sentinela` (0755 dev:dev, sin sticky) lo crea tmpfiles.d en S7.2: en
            // `/run/lock` (sticky) un `.owner` de root deja a dev con EACCES por protected_regular=2.
            Self::Sweep => "/run/sentinela/cm-sweep.lock",
            Self::Heavy => "/run/sentinela/cm-heavy.lock",
        }
    }
}

/// Quién tiene el candado. Se escribe en `<lock>.owner` para que quien espera sepa a quién.
#[derive(Debug, Clone, Default)]
pub struct Dueno {
    pub pid: u32,
    pub proyecto: String,
    pub cmd: String,
    pub desde: String,
}

impl Dueno {
    /// Datos del proceso que pide el candado, con `proyecto` y `cmd` recortados.
    pub fn actual(proyecto: &str, cmd: &str) -> Self {
        Self {
            pid: std::process::id(),
            proyecto: proyecto.chars().take(40).collect(),
            cmd: cmd.chars().take(160).collect(),
            desde: ahora_legible(),
        }
    }

    /// Una línea con un dato por campo, separados por tabulador: `proyecto` y `cmd` llevan
    /// espacios, así que separar por espacio rompería el formato.
    pub fn texto(&self) -> String {
        format!("pid={}\tproyecto={}\tcmd={}\tdesde={}", self.pid, self.proyecto, self.cmd, self.desde)
    }

    /// Lee el buzón: acepta el formato viejo (solo el PID) y el nuevo.
    pub fn leer(texto: &str) -> Option<Self> {
        let t = texto.trim();
        if let Ok(pid) = t.parse::<u32>() { return Some(Self { pid, ..Self::default() }); }
        let campo = |clave: &str| {
            t.split('\t').find_map(|parte| parte.strip_prefix(&format!("{clave}="))).map(str::to_owned)
        };
        Some(Self {
            pid: campo("pid")?.parse().ok()?,
            proyecto: campo("proyecto").unwrap_or_default(),
            cmd: campo("cmd").unwrap_or_default(),
            desde: campo("desde").unwrap_or_default(),
        })
    }
}

/// Marca de tiempo local para el buzón: misma forma que `date '+%Y-%m-%d %H:%M:%S'`.
///
/// SG-70 REV-22: el offset local se pregunta a `date +%z` una sola vez por proceso
/// (antes: un spawn de `date` por adquisición del candado) y el resto es aritmética.
pub fn ahora_legible() -> String {
    let epoch = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    legible_desde(epoch, offset_local_s())
}

/// Offset local en segundos (de `date +%z`, cacheado por proceso; 0 si no se pudo).
fn offset_local_s() -> i64 {
    static OFFSET: std::sync::OnceLock<i64> = std::sync::OnceLock::new();
    *OFFSET.get_or_init(|| {
        let salida = std::process::Command::new("date").arg("+%z").output().ok();
        salida.filter(|s| s.status.success())
            .and_then(|s| parse_offset_z(&String::from_utf8_lossy(&s.stdout)))
            .unwrap_or(0)
    })
}

/// `+HHMM`/`-HHMM` de `date +%z` a segundos de offset.
fn parse_offset_z(texto: &str) -> Option<i64> {
    let texto = texto.trim();
    let (signo, resto) = match texto.strip_prefix('-') { Some(r) => (-1i64, r), None => (1i64, texto.strip_prefix('+')?) };
    if resto.len() != 4 { return None; }
    let horas: i64 = resto[..2].parse().ok()?;
    let minutos: i64 = resto[2..].parse().ok()?;
    Some(signo * (horas * 3600 + minutos * 60))
}

/// `AAAA-MM-DD HH:MM:SS` desde epoch+offset, sin pasar por la zona del sistema
/// (algoritmo civil de Howard Hinnant). Puro: se prueba con épocas conocidas.
fn legible_desde(epoch_s: i64, offset_s: i64) -> String {
    let local = epoch_s + offset_s;
    let dias = local.div_euclid(86400);
    let segs = local.rem_euclid(86400);
    let (hh, mm, ss) = (segs / 3600, (segs % 3600) / 60, segs % 60);
    let z = dias + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let mut anio = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let dia = doy - (153 * mp + 2) / 5 + 1;
    let mes = if mp < 10 { mp + 3 } else { mp - 9 };
    if mes <= 2 { anio += 1; }
    format!("{anio:04}-{mes:02}-{dia:02} {hh:02}:{mm:02}:{ss:02}")
}

/// Un candado tomado. Lo suelta al caer (el `File` se cierra y `flock` se va con él).
#[derive(Debug)]
pub struct Candado {
    pub nombre: Nombre,
    archivo: File,
    pub ruta: PathBuf,
    /// Quién lo tiene, tal como se escribió en el buzón.
    pub dueno: Dueno,
}

/// Cómo terminó el intento: el llamador decide si seguir sin candado o rendirse.
#[derive(Debug)]
pub enum Resultado {
    /// Se tomó sin esperar.
    Tomado(Candado),
    /// Había otro dueño y se agotó la espera; trae su PID cuando el buzón se puede leer.
    Ocupado { dueno: Option<u32> },
    /// No se pudo siquiera abrir el archivo: permisos o un sistema que no tiene `/run/lock`.
    SinArchivo(String),
}

impl PartialEq for Resultado {
    /// Dos `Tomado` son iguales aunque sus descriptores no lo sean: lo que se pregunta es «¿hay
    /// candado?», no si es el mismo objeto. `Candado` tiene un `File` y no puede derivar `Eq`.
    fn eq(&self, otro: &Self) -> bool {
        match (self, otro) {
            (Self::Tomado(_), Self::Tomado(_)) => true,
            (Self::Ocupado { dueno: a }, Self::Ocupado { dueno: b }) => a == b,
            (Self::SinArchivo(a), Self::SinArchivo(b)) => a == b,
            _ => false,
        }
    }
}

impl Eq for Resultado {}

impl Resultado {
    pub fn tomado(self) -> Option<Candado> {
        match self {
            Self::Tomado(c) => Some(c),
            _ => None,
        }
    }

    /// El motivo para el log, sin distinguir «ocupado» de «no se pudo»: ambos se cuentan igual.
    pub fn motivo(&self) -> String {
        match self {
            Self::Tomado(_) => "tomado".to_owned(),
            Self::Ocupado { dueno: Some(pid) } => format!("ocupado por PID {pid}"),
            Self::Ocupado { dueno: None } => "ocupado".to_owned(),
            Self::SinArchivo(e) => format!("sin archivo de candado: {e}"),
        }
    }
}

/// Pide un candado esperando como mucho `espera`. Con `espera == 0` es un `try_lock`.
///
/// [por que se mira el buzón antes de bloquear] `flock -w` sin aviso deja al agente mirando un
/// comando que parece colgado. Saber el PID del dueño convierte «esperando» en algo accionable.
pub fn pedir(nombre: Nombre, ruta: &Path, espera: Duration) -> Resultado {
    let archivo = match abrir(ruta) {
        Ok(a) => a,
        Err(e) => return Resultado::SinArchivo(e.to_string()),
    };
    if archivo.try_lock().is_ok() {
        let candado = Candado {
            nombre, archivo, ruta: ruta.to_path_buf(),
            dueno: Dueno::actual(&proyecto_por_defecto(), ""),
        };
        candado.marcar_dueno();
        return Resultado::Tomado(candado);
    }
    if espera.is_zero() { return Resultado::Ocupado { dueno: leer_dueno(ruta) }; }
    let dueno = leer_dueno(ruta);
    // `lock()` de std bloquea sin límite de tiempo, así que la espera la damos nosotros: sondeos
    // cortos. El candado se pelea entre segundos, no entre milisegundos.
    let inicio = Instant::now();
    while inicio.elapsed() < espera {
        std::thread::sleep(Duration::from_millis(250));
        if archivo.try_lock().is_ok() {
            let candado = Candado {
                nombre, archivo, ruta: ruta.to_path_buf(),
                dueno: Dueno::actual(&proyecto_por_defecto(), ""),
            };
            candado.marcar_dueno();
            return Resultado::Tomado(candado);
        }
    }
    Resultado::Ocupado { dueno }
}

fn abrir(ruta: &Path) -> std::io::Result<File> {
    OpenOptions::new().read(true).write(true).create(true).truncate(false).open(ruta)
}

impl Candado {
    /// Deja el PID en `<lock>.owner` para que quien espere sepa a quién espera.
    ///
    /// [por que no falla] Un buzón que no se puede escribir no invalida el candado: el build ya
    /// está autorizado. Se pierde el diagnóstico, no la exclusión.
    fn marcar_dueno(&self) {
        let Ok(mut archivo) = File::create(buzon(&self.ruta)) else { return };
        let _ = writeln!(archivo, "{}", self.dueno.texto()); // buzon de diagnostico: si no se escribe, el candado manda igual
    }

    /// Cambia el buzón por los datos completos del dueño (proyecto, comando, desde).
    ///
    /// [por que después de tomarlo] El candado se toma sin saber aún el comando; el buzón rico se
    /// escribe en cuanto se conoce, y quien espera ve qué build le bloquea, no solo un PID.
    pub fn con_dueno(mut self, dueno: Dueno) -> Self {
        self.dueno = dueno;
        self.marcar_dueno();
        self
    }

    /// Suelta el candado ahora. Sin esto, se suelta al final del ámbito.
    pub fn soltar(self) {
        // Soltar es best-effort: el flock queda libre al cerrar el descriptor.
        let _ = self.archivo.unlock();
        let _ = std::fs::remove_file(buzon(&self.ruta)); // buzon de diagnostico: si ya no esta, no importa
    }
}

fn buzon(ruta: &Path) -> PathBuf {
    let mut nombre = ruta.as_os_str().to_owned();
    nombre.push(".owner");
    PathBuf::from(nombre)
}

/// PID de quien tiene el candado, si el buzón existe y es un número.
pub fn leer_dueno(ruta: &Path) -> Option<u32> {
    Dueno::leer(&std::fs::read_to_string(buzon(ruta)).ok()?).map(|d| d.pid)
}

/// Dueño completo (proyecto, comando, desde) para el aviso de cola.
pub fn leer_dueno_completo(ruta: &Path) -> Option<Dueno> {
    Dueno::leer(&std::fs::read_to_string(buzon(ruta)).ok()?)
}

/// SG-42: segundos desde que se adquirió el candado (mtime del buzón, escrito al tomarlo).
pub fn edad_dueno(ruta: &Path) -> Option<u64> {
    let meta = std::fs::metadata(buzon(ruta)).ok()?;
    meta.modified().ok()?.elapsed().ok().map(|d| d.as_secs())
}

/// SG-49: nombre de proyecto desde una ruta; sube por los ancestros y nunca devuelve `"?"`.
fn proyecto_desde_ruta(dir: Option<&Path>) -> String {
    let mut actual = dir;
    while let Some(p) = actual {
        if let Some(n) = p.file_name().map(|n| n.to_string_lossy().into_owned()) { if !n.trim().is_empty() { return n; } }
        actual = p.parent();
    }
    "sin-proyecto".to_owned()
}

/// Proyecto del proceso: `CM_PROYECTO` o el nombre de la carpeta actual.
pub fn proyecto_por_defecto() -> String {
    if let Ok(p) = std::env::var("CM_PROYECTO") { if !p.trim().is_empty() { return p; } }
    proyecto_desde_ruta(std::env::current_dir().ok().as_deref())
}

/// ¿Ese PID sigue vivo? Un buzón viejo de un proceso muerto no debe asustar a nadie.
pub fn vive(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

#[cfg(test)]
mod pruebas {

    #[test]
    fn sg70_legible_desde_epoch_conocido() {
        assert_eq!(super::legible_desde(0, 0), "1970-01-01 00:00:00");
        assert_eq!(super::legible_desde(1_700_000_000, 0), "2023-11-14 22:13:20");
        assert_eq!(super::legible_desde(1_700_000_000, 3600), "2023-11-14 23:13:20");
        assert_eq!(super::legible_desde(-1, 0), "1969-12-31 23:59:59");
        assert_eq!(super::parse_offset_z("+0530"), Some(19_800));
        assert_eq!(super::parse_offset_z("-0400"), Some(-14_400));
        assert_eq!(super::parse_offset_z("basura"), None);
    }
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// Archivo temporal propio por prueba: dos pruebas en paralelo no deben compartir candado.
    fn temporal(etiqueta: &str) -> PathBuf {
        static N: AtomicU32 = AtomicU32::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("sentinela-candado-{etiqueta}-{n}"));
        let _ = std::fs::create_dir_all(&dir);
        dir.join("candado.lock")
    }

    #[test]
    fn un_candado_libre_se_toma_y_se_suelta() {
        let ruta = temporal("libre");
        let token = pedir(Nombre::Heavy, &ruta, Duration::ZERO).tomado();
        // `assert!` y no `panic!`: el workspace deniega `panic` también en las pruebas.
        assert!(token.is_some(), "un candado libre debe tomarse");
        assert_eq!(leer_dueno(&ruta), Some(std::process::id()));
        if let Some(c) = token { c.soltar(); }
        assert!(matches!(pedir(Nombre::Heavy, &ruta, Duration::ZERO), Resultado::Tomado(_)));
    }

    #[test]
    fn el_segundo_intento_ve_al_dueno() {
        let ruta = temporal("dueno");
        // El token se guarda: un `Option<Candado>` consumido suelta el candado al morir y el
        // segundo intento lo tomaría, con lo que la prueba pasaría midiendo lo contrario.
        let primero = pedir(Nombre::Heavy, &ruta, Duration::ZERO).tomado();
        assert!(primero.is_some(), "el primer intento debe tomar el candado");
        assert!(matches!(
            pedir(Nombre::Heavy, &ruta, Duration::from_millis(50)),
            Resultado::Ocupado { dueno: Some(pid) } if pid == std::process::id()
        ));
        drop(primero);
    }

    #[test]
    fn un_buzon_ajeno_no_se_confunde_con_el_dueno() {
        let ruta = temporal("ajeno");
        let _ = std::fs::write(buzon(&ruta), "no-es-un-pid\n");
        assert_eq!(leer_dueno(&ruta), None);
    }

    #[test]
    fn sg49_el_proyecto_nunca_sale_como_interrogacion() {
        assert_eq!(proyecto_desde_ruta(Some(Path::new("/"))), "sin-proyecto");
        assert_eq!(proyecto_desde_ruta(None), "sin-proyecto");
        assert_eq!(proyecto_desde_ruta(Some(Path::new("/home/dev/taller/sentinela"))), "sentinela");
        assert_ne!(proyecto_desde_ruta(Some(Path::new("/"))), "?");
    }

    #[test]
    fn el_sweep_va_antes_que_el_heavy() {
        // Es el invariante §3.3: el orden del enum es el orden de adquisición. Si alguien lo
        // cambia, esta prueba lo dice antes de que haya un deadlock en producción.
        assert!(Nombre::Sweep < Nombre::Heavy);
    }
}
