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

/// SG-138: backoff entre reparos del tunel (60 s): un tunel que no levanta no se reintenta en
/// cada `status --reparar`; pasado el minuto se vuelve a intentar. Puro y probado.
pub fn puede_reparar(ultimo_epoch: u64, ahora: u64) -> bool {
    ahora >= ultimo_epoch.saturating_add(60)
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

pub(crate) fn puerto_escucha(puerto: u16) -> bool {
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
/// Línea de órdenes para lanzar el ssh vía WMI: el propio ssh, sin `cmd.exe` intermedio
/// (vía WMI moría al instante sin escribir nada) y sin redirección (WMI no redirige; el
/// estado del túnel lo dan `status` y la sonda, no el log). Pura y probada; el lanzamiento no.
#[cfg_attr(not(windows), allow(dead_code))]
fn comando_wmi(cliente: &std::path::Path, args: &[String], _log: &std::path::Path) -> String {
    fn cita(token: &str) -> String { if token.contains([' ', '"']) || token.is_empty() { format!("\"{}\"", token.replace('"', "")) } else { token.to_owned() } }
    let mut cmd = cita(&cliente.to_string_lossy());
    for arg in args { cmd.push(' '); cmd.push_str(&cita(arg)); }
    cmd
}

/// Extrae el PID de la salida de `Win32_Process.Create` (último entero de la salida).
#[cfg_attr(not(windows), allow(dead_code))]
fn pid_de_salida_wmi(salida: &str) -> Option<u32> {
    salida.split_whitespace().rev().find_map(|t| t.parse::<u32>().ok())
}

/// Lanza el túnel vía WMI: el proceso nace del servicio winmgmt, fuera del job del shell que
/// invocó a sentinela, y sobrevive a su cierre. Devuelve el PID del ssh (hijo directo de winmgmt
/// y es el `pid` que `vivo`/`matar` ya conocen). Solo Windows; en otro sistema el llamante cae al spawn plano.
#[cfg(windows)]
fn lanzar_wmi(args: &[String], log: &std::path::Path) -> std::io::Result<u32> {
    use std::os::windows::process::CommandExt as _;
    let linea = comando_wmi(&crate::transporte::cliente(), args, log);
    // SW_HIDE ([uint16]0): sin esto, Windows Terminal abre una ventana por cada ssh en el escritorio.
    // SG-138: la linea viaja por entorno, no interpolada en el script (sin format! con datos).
    let script = "$e = $env:SENTINELA_TUNEL_CMD; $s = New-CimInstance -ClassName Win32_ProcessStartup -ClientOnly -Property @{ ShowWindow = [uint16]0 }; $r = Invoke-CimMethod -ClassName Win32_Process -MethodName Create -Arguments @{ CommandLine = $e; ProcessStartupInformation = $s }; if ($r.ReturnValue -ne 0) { exit 1 }; Write-Output $r.ProcessId";
    let mut orden_wmi = Command::new("powershell.exe");
    orden_wmi.env("SENTINELA_TUNEL_CMD", &linea);
    orden_wmi.creation_flags(0x0800_0000); // CREATE_NO_WINDOW: el ayudante no debe asomar en el escritorio
    let salida = orden_wmi.args(["-NoProfile", "-NonInteractive", "-Command", &script]).output()?;
    if !salida.status.success() { return Err(std::io::Error::new(std::io::ErrorKind::Other, "WMI rechazó el proceso")); }
    pid_de_salida_wmi(&String::from_utf8_lossy(&salida.stdout)).ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidData, "WMI sin PID"))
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
    // SG-80 (cierre): si el job del shell deniega el breakaway, el reintento plano nace hijo del
    // job y muere con el shell; antes de caer a eso se lanza vía WMI (hijo de winmgmt, fuera del job).
    let pid: u32 = match lanzar(true) {
        Ok(h) => { let p = h.id(); drop(h); p }
        Err(e1) => {
            #[cfg(windows)]
            let por_wmi = lanzar_wmi(args, log);
            #[cfg(windows)]
            // SG-103: si todo falla, el error nombra las tres vias (breakaway, WMI y plano).
            match por_wmi { Ok(p) => p, Err(ew) => match lanzar(false) { Ok(h) => { let p = h.id(); drop(h); p }, Err(e2) => return Err(anyhow::anyhow!("no se pudo abrir el túnel: breakaway: {e1}; wmi: {ew}; plano: {e2}")) } }
            #[cfg(not(windows))]
            match lanzar(false) { Ok(h) => { let p = h.id(); drop(h); p }, Err(_) => return Err(anyhow::anyhow!("no se pudo abrir el túnel: {e1}")) }
        }
    };
    // El lanzador queda desligado: el ssh vive lo que viva la sesión (nunca se hace `wait`);
    // `vivo(pid)` lo vigila por su PID y `matar` usa taskkill /T sobre el árbol.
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
    /// SG-138: el backoff de 60 s entre reparos (nunca = siempre se puede).
    #[test]
    fn sg138_backoff_entre_reparos() {
        assert!(super::puede_reparar(0, 1_700_000_000), "nunca reparado: epoch real siempre pasa");
        assert!(!super::puede_reparar(1000, 1059));
        assert!(super::puede_reparar(1000, 1060));
        assert!(super::puede_reparar(1000, 5000));
    }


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
        // SG-103: incluye CREATE_BREAKAWAY_FROM_JOB (SG-80) ademas del desacople SG-66.
        assert_eq!(FLAGS_DESACOPLE, 0x0900_0208);
    }

    #[test]
    fn sg80_comando_wmi_y_pid_de_salida() {
        let c = super::comando_wmi(std::path::Path::new("C:/Windows/System32/OpenSSH/ssh.exe"), &["-N".into(), "-L".into(), "127.0.0.1:3100:127.0.0.1:3100".into(), "dev66".into()], std::path::Path::new("C:/tmp/mi log.txt"));
        assert!(c.starts_with("C:/Windows/System32/OpenSSH/ssh.exe"), "{c}"); assert!(!c.contains("cmd.exe"), "sin cmd intermedio: {c}");
        assert!(c.contains("ssh.exe") && c.contains("127.0.0.1:3100:127.0.0.1:3100"), "{c}");
        assert_eq!(super::pid_de_salida_wmi("algo\n26196\n"), Some(26196));
        assert_eq!(super::pid_de_salida_wmi("sin pid"), None);
    }

    #[test]
    fn un_pid_inexistente_no_esta_vivo() {
        assert!(!vivo(4_000_000_000));
    }
}
