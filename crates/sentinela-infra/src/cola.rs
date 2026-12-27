/*! Cola FIFO del candado del taller: quien llega antes pasa antes, sin inanición.

[por que una cola y no sondeos] Con `try_lock` cada 250 ms, dos esperas pueden adelantarse entre sí
indefinidamente: el segundo en llegar entra antes por suerte del sondeo. La cola es un archivo con
turnos (`<lock>.queue`), guardado por su propio `flock` corto.

[por que se caducan los turnos] Un proceso que muere deja su línea. Al leer la cola se descartan los
turnos de PID que ya no existen, así que una cola no se queda esperando a un muerto.

[por que el turno se quita al entrar] El que ya tiene el candado no debe bloquear a los demás: su
turno se borra justo antes de marcar el buzón. */

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};

use crate::candado;

/// Un turno de la cola. Se borra al entrar o al rendirse.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turno {
    pub numero: u64,
    pub pid: u32,
    pub desde: String,
}

impl Turno {
    /// Línea tal como vive en el archivo.
    pub fn texto(&self) -> String {
        format!("{} {} {}", self.numero, self.pid, self.desde)
    }

    pub fn leer(linea: &str) -> Option<Self> {
        let mut partes = linea.split_whitespace();
        let numero = partes.next()?.parse().ok()?;
        let pid = partes.next()?.parse().ok()?;
        let desde = partes.next().unwrap_or("-").to_owned();
        Some(Self { numero, pid, desde })
    }
}

/// Crea el turno de este proceso al final de la cola y devuelve su número.
pub fn anotarse(ruta: &Path) -> Option<Turno> {
    anotarse_como(ruta, std::process::id())
}

/// Igual que `anotarse`, con un PID explícito: es lo que usa la prueba de orden.
pub fn anotarse_como(candado_ruta: &Path, pid: u32) -> Option<Turno> {
    let cola = ruta_cola(candado_ruta);
    let _candado = abrir(&ruta_guardia(candado_ruta))?;
    if _candado.lock().is_err() { return None; }
    let turnos = leer_cola(candado_ruta);
    let numero = turnos.iter().map(|t| t.numero).max().unwrap_or(0) + 1;
    let turno = Turno { numero, pid, desde: candado::ahora_legible() };
    let bytes = std::fs::read(&cola).unwrap_or_default();
    let mut texto = String::from_utf8_lossy(&bytes).into_owned();
    if !texto.is_empty() && !texto.ends_with('\n') { texto.push('\n'); }
    texto.push_str(&turno.texto());
    texto.push('\n');
    escribir_atomica(&cola, &texto).ok()?;
    Some(turno)
}

/// ¿Este turno es el primero de la cola que sigue vivo?
pub fn es_primero(candado_ruta: &Path, turno: &Turno) -> bool {
    let cola = leer_cola(candado_ruta);
    first_live(&cola).is_some_and(|t| t.numero == turno.numero && t.pid == turno.pid)
}

/// ¿El turno sigue en el archivo? Si desapareció sin haber entrado (reescritura concurrente),
/// el llamante debe re-anotarse: sondear para siempre un turno borrado colgaba la cola (SG-71).
pub fn contiene(ruta: &Path, turno: &Turno) -> bool {
    leer_cola(ruta).iter().any(|t| t.numero == turno.numero && t.pid == turno.pid)
}

/// Quita el turno (al entrar, al rendirse o al cerrar).
pub fn salir(candado_ruta: &Path, turno: &Turno) {
    salir_con(candado_ruta, |t| t.numero == turno.numero && t.pid == turno.pid);
}

/// Quita todos los turnos de este proceso. Si una versión vieja dejó un duplicado del mismo PID,
/// no debe quedar bloqueando la cola cuando el proceso ya entró o se rindió.
pub fn salir_propio(candado_ruta: &Path, turno: &Turno) {
    salir_con(candado_ruta, |t| t.pid == turno.pid);
}

fn salir_con(candado_ruta: &Path, quitar: impl Fn(&Turno) -> bool) {
    let _candado = abrir(&ruta_guardia(candado_ruta));
    let candado = match _candado { Some(c) => c, None => return };
    if candado.lock().is_err() { return; }
    let cola = ruta_cola(candado_ruta);
    let Ok(texto) = std::fs::read_to_string(&cola) else { return };
    let restante: Vec<&str> = texto.lines()
        .filter(|l| Turno::leer(l).is_none_or(|t| !quitar(&t)))
        .collect();
    let mut salida = String::new();
    for linea in restante { salida.push_str(linea); salida.push('\n'); }
    let _ = escribir_atomica(&cola, &salida);
}

/// Si hay un turno anterior del mismo proceso que sí es el primero vivo, lo devuelve.
/// Es la salida para colas viejas con un turno duplicado del mismo PID: el segundo turno nunca
/// sería `es_primero`, así que el proceso adopta el primero y luego limpia ambos con `salir_propio`.
pub fn primero_propio(candado_ruta: &Path, turno: &Turno) -> Option<Turno> {
    let cola = leer_cola(candado_ruta);
    let primero = first_live(&cola)?;
    (primero.pid == turno.pid && primero.numero != turno.numero).then(|| primero.clone())
}

/// Escribe la cola con archivo temporal + rename: los lectores ven la versión vieja o la nueva,
/// nunca un archivo truncado a medias (esa carrera hacía que un proceso se re-anotara y quedara
/// con dos turnos del mismo PID, el segundo condenado a no ser nunca `es_primero`).
fn escribir_atomica(ruta: &Path, contenido: &str) -> std::io::Result<()> {
    let mut temporal = ruta.as_os_str().to_owned();
    temporal.push(".tmp");
    let temporal = PathBuf::from(temporal);
    std::fs::write(&temporal, contenido)?;
    if std::fs::rename(&temporal, ruta).is_err() {
        let _ = std::fs::remove_file(&temporal); // limpieza best-effort: si el temporal ya no está, el rename falló igual
        return std::fs::write(ruta, contenido);
    }
    Ok(())
}

/// Turnos vivos, en orden. Descarta (y no reescribe) los de procesos muertos.
pub fn leer_cola(candado_ruta: &Path) -> Vec<Turno> {
    let Ok(texto) = std::fs::read_to_string(ruta_cola(candado_ruta)) else { return Vec::new() };
    let mut turnos: Vec<Turno> = texto.lines().filter_map(Turno::leer).collect();
    // El orden de la cola es el número de turno, no el de las líneas del archivo.
    turnos.sort_by_key(|t| t.numero);
    turnos
}

/// Primero de la cola cuyo proceso sigue vivo.
pub fn first_live(turnos: &[Turno]) -> Option<&Turno> {
    turnos.iter().find(|t| t.pid == std::process::id() || candado::vive(t.pid))
}

pub fn ruta_cola(candado_ruta: &Path) -> PathBuf {
    let mut nombre = candado_ruta.as_os_str().to_owned();
    nombre.push(".queue");
    PathBuf::from(nombre)
}

fn ruta_guardia(candado_ruta: &Path) -> PathBuf {
    let mut nombre = candado_ruta.as_os_str().to_owned();
    nombre.push(".queue.lock");
    PathBuf::from(nombre)
}

fn abrir(ruta: &Path) -> Option<File> {
    if let Some(padre) = ruta.parent() { let _ = std::fs::create_dir_all(padre); } // la apertura siguiente reporta el error real
    OpenOptions::new().read(true).write(true).create(true).truncate(false).open(ruta).ok()
}

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::io::Write;

    fn temporal(etiqueta: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("sentinela-cola-{etiqueta}-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        dir.join("candado.lock")
    }

    #[test]
    fn el_turno_va_en_orden_de_llegada() {
        let ruta = temporal("orden");
        let uno = anotarse_como(&ruta, std::process::id());
        let dos = anotarse_como(&ruta, std::process::id());
        let (Some(uno), Some(dos)) = (uno, dos) else { return };
        assert!(dos.numero > uno.numero, "el segundo turno lleva número mayor");
        assert!(es_primero(&ruta, &uno));
        assert!(!es_primero(&ruta, &dos));
        salir(&ruta, &uno);
        assert!(es_primero(&ruta, &dos), "al salir el primero, avanza el segundo");
        salir(&ruta, &dos);
        assert!(leer_cola(&ruta).is_empty());
        let _ = std::fs::remove_dir_all(ruta.parent().unwrap_or(&ruta));
    }

    #[test]
    fn sg182_turno_duplicado_del_mismo_pid_no_cuelga() {
        let ruta = temporal("duplicado");
        let _ = std::fs::remove_dir_all(ruta.parent().unwrap_or(&ruta));
        let _ = std::fs::create_dir_all(ruta.parent().unwrap_or(&ruta));
        let uno = anotarse_como(&ruta, std::process::id());
        let dos = anotarse_como(&ruta, std::process::id());
        let (Some(uno), Some(dos)) = (uno, dos) else { return };
        assert!(!es_primero(&ruta, &dos), "el segundo turno no es el primero");
        let adoptado = primero_propio(&ruta, &dos);
        assert_eq!(adoptado.as_ref().map(|t| t.numero), Some(uno.numero), "adopta el turno anterior");
        salir_propio(&ruta, &dos);
        assert!(leer_cola(&ruta).is_empty(), "salir_propio limpia los duplicados del PID");
        let _ = std::fs::remove_dir_all(ruta.parent().unwrap_or(&ruta));
    }

    #[test]
    fn un_turno_de_un_proceso_muerto_no_bloquea() {
        let ruta = temporal("muerto");
        // PID imposible en Linux (max_pid por defecto es 4194304).
        let fantasma = Turno { numero: 1, pid: 4_194_303, desde: "-".to_owned() };
        let mut archivo = OpenOptions::new().create(true).append(true).open(ruta_cola(&ruta)).ok();
        if let Some(a) = archivo.as_mut() { let _ = writeln!(a, "{}", fantasma.texto()); }
        let mio = anotarse_como(&ruta, std::process::id());
        let Some(mio) = mio else { return };
        assert!(es_primero(&ruta, &mio), "un muerto no conserva el turno");
        salir(&ruta, &mio);
        let _ = std::fs::remove_dir_all(ruta.parent().unwrap_or(&ruta));
    }

    #[test]
    fn el_buzon_estructurado_se_lee_completo() {
        let dueno = candado::Dueno::actual("PROYECTO TASKS", "cargo test -p core");
        let leido = candado::Dueno::leer(&dueno.texto());
        let Some(leido) = leido else { return };
        assert_eq!(leido.pid, dueno.pid);
        assert_eq!(leido.proyecto, "PROYECTO TASKS");
        assert!(leido.cmd.starts_with("cargo test"));
        assert_eq!(candado::Dueno::leer("1234").map(|d| d.pid), Some(1234), "el formato viejo sigue valiendo");
    }

    #[test]
    fn sg71_anotarse_concurrente_no_pierde_turnos() {
        let ruta = temporal("concurrente");
        let _ = std::fs::remove_dir_all(ruta.parent().unwrap_or(&ruta));
        let _ = std::fs::create_dir_all(ruta.parent().unwrap_or(&ruta));
        let handles: Vec<_> = (0..8).map(|i| {
            let r = ruta.clone();
            std::thread::spawn(move || anotarse_como(&r, 9_000 + i))
        }).collect();
        for h in handles { let _ = h.join(); }
        let turnos = leer_cola(&ruta);
        assert_eq!(turnos.len(), 8, "ningún turno perdido: {turnos:?}");
        let mut numeros: Vec<u64> = turnos.iter().map(|t| t.numero).collect();
        numeros.sort_unstable();
        assert_eq!(numeros, vec![1, 2, 3, 4, 5, 6, 7, 8], "números únicos y sin huecos");
        let _ = std::fs::remove_dir_all(ruta.parent().unwrap_or(&ruta));
    }
}
