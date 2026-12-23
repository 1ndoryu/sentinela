/*! Túneles `ssh -L`/`-R` del portátil, sin `ControlMaster` ni `pwsh` de por medio.

[por que un ssh por conjunto de reenvíos] `ExitOnForwardFailure=yes` hace que el proceso muera si
cualquier puerto no se puede abrir. Ese es el comportamiento que se quiere: un túnel a medias
aceptaría conexiones que no llegan y parecería vivo. Lo que no se quiere es que un `-R` que choca
en el taller tumbe los `-L` que sí funcionan: por eso el inverso va en su propio ssh.

[por que keepalive más corto en el permanente] Es el túnel que la red del portátil tumba varias
veces al día. Con 15 s × 3 el proceso muere en ~45 s y el supervisor lo rearma, en vez de quedarse
~90 s aceptando conexiones muertas.

[por que no se reutiliza `ControlMaster`] El OpenSSH de Windows falla al usar un socket de control
compartido con procesos de otro padre; el túnel se caería por una razón ajena a la red. */

use std::path::Path;
// `PathBuf` solo lo usa la comprobación de `/proc`, que existe solo en Linux.
#[cfg(unix)]
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::config::Ajustes;

/// Opciones comunes a todos los túneles (sin keepalive: cada uno pone el suyo).
const BASE: &[&str] = &[
    "-N", "-o", "ExitOnForwardFailure=yes", "-o", "ControlMaster=no", "-o", "ControlPath=none",
    "-o", "BatchMode=yes", "-o", "ConnectTimeout=10",
];

/// Un túnel que ya está vivo, con su PID.
#[derive(Debug, Clone, Copy)]
pub struct Tunel {
    pub pid: u32,
}

/// Fragmento de reenvío que aparece en la línea de órdenes del ssh.
pub fn fragmento(local: u16, remoto: u16) -> String {
    format!("127.0.0.1:{local}:127.0.0.1:{remoto}")
}

/// Argumentos de un túnel directo hacia los pares `[local, remoto]`.
///
/// `permanente` usa el keepalive corto: es el que rearma el supervisor.
pub fn args_directo(ajustes: &Ajustes, pares: &[(u16, u16)], permanente: bool) -> Vec<String> {
    let mut args: Vec<String> = BASE.iter().map(|a| (*a).to_owned()).collect();
    let (intervalo, extra) = if permanente { ("15", true) } else { ("30", false) };
    args.push("-o".into());
    args.push(format!("ServerAliveInterval={intervalo}"));
    args.push("-o".into());
    args.push("ServerAliveCountMax=3".into());
    if extra {
        args.push("-o".into());
        args.push("TCPKeepAlive=yes".into());
    }
    for (local, remoto) in pares {
        args.push("-L".into());
        args.push(fragmento(*local, *remoto));
    }
    args.push(ajustes.host.clone());
    args
}

/// Argumentos del túnel inverso: el taller alcanza por su loopback un servicio del portátil.
pub fn args_inverso(ajustes: &Ajustes, pares: &[(u16, u16)]) -> Vec<String> {
    let mut args = args_directo(ajustes, &[], true);
    args.pop(); // el host, que se vuelve a poner al final
    for (en_89, en_portatil) in pares {
        args.push("-R".into());
        args.push(fragmento(*en_89, *en_portatil));
    }
    args.push(ajustes.host.clone());
    args
}

/// Cuenta los `-L <fragmento>` de una línea de órdenes.
///
/// [por que el número exacto] Un túnel de una versión anterior con reenvíos de más contiene todos
/// los marcadores esperados; se rechaza por exceso, porque si no queda huérfano ocupando el puerto
/// local que el `up` siguiente necesita.
pub fn cuenta_reenvios(orden: &str, bandera: &str) -> usize {
    let mut total = 0;
    let mut resto = orden;
    while let Some(i) = resto.find(bandera) {
        resto = &resto[i + bandera.len()..];
        total += 1;
    }
    total
}

/// Abre un túnel y espera a que exista como proceso. `None` si no llegó a nacer o murió en el acto.
///
/// [por que se espera con sondeo y no con un `sleep`] Con `ExitOnForwardFailure` un reenvío
/// imposible mata el ssh en menos de un segundo; una espera fija dejaría vivo un túnel que nunca
/// existió y un `up` fallido tardaría lo mismo que uno bueno.
/// Puertos locales que abrirán los `-L` de `args` (los `-R` escuchan en remoto: no cuentan).
/// Formas de `fragmento`: `<local>:<host>:<remoto>` o `<bind>:<local>:<host>:<remoto>`.
fn puertos_de_l(args: &[String]) -> Vec<u16> {
    let mut salida = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "-L" {
            if let Some(frag) = it.next() {
                let partes: Vec<&str> = frag.split(':').collect();
                let candidato = if partes.first().is_some_and(|p| p.contains('.')) { partes.get(1) } else { partes.first() };
                if let Some(p) = candidato.and_then(|s| s.parse::<u16>().ok()) { salida.push(p); }
            }
        }
    }
    salida
}

fn puerto_escucha(puerto: u16) -> bool {
    // SG-70 REV-28: la dirección es numérica; nada de resolverla por nombre en cada sondeo.
    let destino = std::net::SocketAddr::from(([127, 0, 0, 1], puerto));
    std::net::TcpStream::connect_timeout(&destino, Duration::from_millis(300)).is_ok()
}

/// Flags de desacople del ssh del tunel en Windows (SG-66): DETACHED_PROCESS |
/// CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW. Sin ellos, el ssh hereda los handles
/// del pipe del padre y PowerShell no ve EOF aunque `sentinela up` ya haya salido.
#[cfg(windows)]
const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
/// Desacople (SG-66) + breakaway del job del shell del agente (SG-80): sin el breakaway,
/// cerrar el shell mata el ssh aunque nazca desacoplado; si el job no lo permite, `abrir` reintenta sin él.
#[cfg(windows)]
const FLAGS_DESACOPLE: u32 = 0x0000_0008 | 0x0000_0200 | 0x0800_0000 | CREATE_BREAKAWAY_FROM_JOB;

/// Quita `HANDLE_FLAG_INHERIT` a los std handles propios (SG-66). Devuelve los handles
/// limpiados para rehabilitarlos tras el spawn. Sin esto, el ssh hereda el pipe de
/// PowerShell aunque sus stdio sean el log: el flag de desacople no lo impide.
#[cfg(windows)]
// unsafe acotado a los flags de herencia de los handles std propios
#[allow(unsafe_code)]
fn desheredar_std() -> Vec<isize> {
    use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE_FLAG_INHERIT};
    use windows_sys::Win32::System::Console::{GetStdHandle, STD_ERROR_HANDLE, STD_INPUT_HANDLE, STD_OUTPUT_HANDLE};
    let mut quitados = Vec::new();
    for cual in [STD_INPUT_HANDLE, STD_OUTPUT_HANDLE, STD_ERROR_HANDLE] {
        // SAFETY: GetStdHandle no transfiere propiedad ni invalida el handle; solo se mira
        // si es valido antes de jugar con su flag de herencia, y el proceso es el dueno.
        let h = unsafe { GetStdHandle(cual) } as isize;
        if h <= 0 { continue; }
        // SAFETY: h es un handle std valido de este proceso; bajarle INHERIT y volverlo a
        // subir tras el spawn no toca memoria ni afecta a otros procesos (la copia ya nacio).
        let ok = unsafe { SetHandleInformation(h as *mut _, HANDLE_FLAG_INHERIT, 0) };
        if ok != 0 { quitados.push(h); }
    }
    quitados
}

/// Devuelve `HANDLE_FLAG_INHERIT` a los handles que `desheredar_std` limpió.
#[cfg(windows)]
// unsafe acotado a los flags de herencia de los handles std propios
#[allow(unsafe_code)]
fn rehabilitar_std(quitados: &[isize]) {
    use windows_sys::Win32::Foundation::{SetHandleInformation, HANDLE_FLAG_INHERIT};
    for &h in quitados {
        // SAFETY: mismos handles std ya validados por `desheredar_std`; solo se restaura el flag.
        let _ = unsafe { SetHandleInformation(h as *mut _, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) };
    }
}

pub fn abrir(ajustes: &Ajustes, args: &[String], log: &Path, espera: Duration) -> anyhow::Result<Option<Tunel>> {
    // El host lo puso quien armó los args; aquí se comprueba otra vez que sea el del taller.
    if !crate::transporte::host_permitido(&ajustes.host, &ajustes.host) {
        anyhow::bail!("el host '{}' no puede recibir un túnel", ajustes.host);
    }
    if let Some(padre) = log.parent() { std::fs::create_dir_all(padre)?; }
    let archivo = std::fs::OpenOptions::new().create(true).append(true).open(log)
        .map_err(|e| anyhow::anyhow!("no se pudo abrir {}: {e}", log.display()))?;
    let err = archivo.try_clone()?;
    // SG-80: primer intento con breakaway (sobrevive al cierre del shell); si el job no lo
    // permite, reintento sin breakaway (el desacople SG-66 se conserva en ambos casos).
    let lanzar = |con_breakaway: bool| -> std::io::Result<std::process::Child> {
        let out = archivo.try_clone()?;
        let err2 = err.try_clone()?;
        let mut orden_tunel = Command::new(crate::transporte::cliente());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            let flags = if con_breakaway { FLAGS_DESACOPLE } else { FLAGS_DESACOPLE & !CREATE_BREAKAWAY_FROM_JOB };
            orden_tunel.creation_flags(flags);
        }
        #[cfg(not(windows))]
        let _ = con_breakaway;
        #[cfg(windows)]
        let quitados = desheredar_std();
        let res = orden_tunel
            .args(args)
            .stdin(Stdio::null()).stdout(Stdio::from(out)).stderr(Stdio::from(err2))
            .spawn();
        #[cfg(windows)]
        rehabilitar_std(&quitados);
        res
    };
    let hijo = match lanzar(true) {
        Ok(h) => h,
        Err(e1) => match lanzar(false) {
            Ok(h) => h,
            Err(_) => return Err(anyhow::anyhow!("no se pudo abrir el túnel: {e1}")),
        },
    };
    let pid = hijo.id();
    // El hijo queda desligado: vive lo que viva la sesión de la usuaria. `wait` no se llama nunca.
// Se suelta el Child (no `mem::forget`): cerrar su handle no mata al ssh desacoplado,
    // cuyo stdio ya es el log; `vivo(pid)` vigila al proceso por su PID.
    drop(hijo);
    // Vivo no basta: un ssh recién lanzado pasa la comprobación y puede morir después
    // (banner cortado, red caída) dejando la sonda quemando su ventana entera. Se exige que
    // el puerto local de cada `-L` escuche de verdad antes de dar el túnel por arriba.
    let puertos = puertos_de_l(args);
    let limite = Instant::now() + espera;
    let mut ausencias = 0;
    while Instant::now() < limite {
        std::thread::sleep(Duration::from_millis(600));
        if !vivo(pid) {
            ausencias += 1;
            // Dos ausencias seguidas: el proceso no llegó a existir o ya murió.
            if ausencias >= 2 { return Ok(None); }
            continue;
        }
        if puertos.is_empty() || puertos.iter().all(|p| puerto_escucha(*p)) { crate::procesos::invalidar_cache_ssh(); return Ok(Some(Tunel { pid })); }
    }
    let _ = matar(pid);
    Ok(None)
}

/// ¿Sigue vivo este PID? En Windows, `OpenProcess` + `GetExitCodeProcess`; en Linux, `/proc`.
#[allow(unsafe_code)]
// unsafe acotado a consultar el estado de un PID propio ya lanzado por nosotros
pub fn vivo(pid: u32) -> bool {
    #[cfg(windows)]
    {
        // SG-69 REV-07: sin lanzar `tasklist.exe` en cada sondeo (era un spawn por poll).
        use windows_sys::Win32::Foundation::CloseHandle;
        use windows_sys::Win32::System::Threading::{GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
        // SAFETY: OpenProcess con QUERY_LIMITED_INFORMATION no transfiere propiedad; el handle
        // se cierra siempre antes de salir y no se toca memoria del proceso vigilado.
        let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if h.is_null() { return false; }
        let mut codigo: u32 = 0;
        // SAFETY: `codigo` es un u32 local valido para la salida; el handle sigue abierto aqui.
        let ok = unsafe { GetExitCodeProcess(h, &mut codigo) };
        // SAFETY: handle recien abierto por OpenProcess en esta misma funcion, aun sin cerrar.
        let _ = unsafe { CloseHandle(h) };
        // STILL_ACTIVE (259): el proceso sigue en marcha.
        ok != 0 && codigo == 259
    }
    #[cfg(not(windows))]
    {
        PathBuf::from(format!("/proc/{pid}")).is_dir()
    }
}

/// Mata un túnel por PID (y su árbol en Windows, donde ssh.exe lanza hijos).
///
/// Nunca `pkill`: mataría también los procesos de otros agentes del taller.
pub fn matar(pid: u32) -> bool {
    #[cfg(windows)]
    let orden = Command::new("taskkill.exe").args(["/F", "/T", "/PID", &pid.to_string()])
        .stdout(Stdio::null()).stderr(Stdio::null()).status();
    #[cfg(not(windows))]
    let orden = Command::new("kill").args(["-TERM", &pid.to_string()])
        .stdout(Stdio::null()).stderr(Stdio::null()).status();
    let ok = orden.is_ok_and(|s| s.success());
    if ok { crate::procesos::invalidar_cache_ssh(); }
    ok
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn ajustes() -> Ajustes {
        Ajustes {
            lugar: "taller".into(), host: "dev66".into(), modo: "cohospedado".into(), dir_remoto: "/home/dev/taller".into(),
            target_base: "/var/tmp/glory-target".into(), lock: "cm-heavy".into(),
        }
    }

    #[test]
    fn el_directo_lleva_un_l_por_par_y_termina_en_el_host() {
        let a = args_directo(&ajustes(), &[(3100, 3100), (3101, 3102)], false);
        assert_eq!(a.iter().filter(|x| *x == "-L").count(), 2);
        assert_eq!(a.last().map(String::as_str), Some("dev66"));
        assert!(a.contains(&"127.0.0.1:3101:127.0.0.1:3102".to_owned()));
        assert!(a.contains(&"ServerAliveInterval=30".to_owned()));
    }

    #[test]
    fn el_permanente_cae_antes() {
        let a = args_directo(&ajustes(), &[(3100, 3100)], true);
        assert!(a.contains(&"ServerAliveInterval=15".to_owned()));
        assert!(a.contains(&"TCPKeepAlive=yes".to_owned()));
        assert!(!a.contains(&"ServerAliveInterval=30".to_owned()));
    }

    #[test]
    fn el_inverso_usa_r_y_no_l() {
        let a = args_inverso(&ajustes(), &[(8071, 8070)]);
        assert_eq!(a.iter().filter(|x| *x == "-R").count(), 1);
        assert_eq!(a.iter().filter(|x| *x == "-L").count(), 0);
        assert_eq!(a.last().map(String::as_str), Some("dev66"));
    }

    #[test]
    fn contar_reenvios_no_confunde_un_control_path() {
        let orden = "ssh -L 3100:127.0.0.1:3100 -o ControlPath=none -L 3101:127.0.0.1:3101 dev66";
        assert_eq!(cuenta_reenvios(orden, "-L"), 2);
        assert_eq!(cuenta_reenvios(orden, "-R"), 0);
    }

    #[cfg(windows)]
    #[test]
    fn sg66_flags_de_desacople() {
        assert_eq!(FLAGS_DESACOPLE, 0x0800_0208);
    }

    #[test]
    fn un_pid_inexistente_no_esta_vivo() {
        assert!(!vivo(4_000_000_000));
    }
}
