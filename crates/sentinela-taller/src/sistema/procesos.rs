/*! Procesos del portátil que importan al taller: los `ssh.exe` que son nuestros túneles.

[por que hace falta la tabla de procesos] Al cambiar de modo o tras un corte de red, el túnel viejo
sigue ocupando el puerto local aunque su forma ya no sea la del modo actual. `ExitOnForwardFailure`
hace fallar el túnel nuevo por ese choque, y cerrar solo el PID registrado deja vivo el real. Para
cerrarlo hay que reconocerlo: imagen `ssh`, el host del taller entre los argumentos y exactamente
los reenvíos esperados, ni uno más.

[por que PowerShell aquí y no para ssh] La prohibición de §3.6 es sobre lanzar `ssh` a través de un
intérprete, porque ahí se reinterpretan comillas y el Guard de SSH pide confirmación. Leer la tabla
de procesos es otra cosa: `Get-CimInstance` es la única vía sin `wmic` (retirado de Windows 11) y se
usa con argumentos fijos, sin nada del usuario dentro.

[por que se exige el número exacto de `-L`] Un túnel de una versión anterior contiene todos los
fragmentos esperados y además uno de más. Aceptarlo lo dejaría huérfano y `up` volvería a chocar. */

use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Un proceso vivo del portátil, con lo justo para reconocerlo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proceso {
    pub pid: u32,
    pub imagen: String,
    pub orden: String,
}

/// Fragmento de un reenvío tal como aparece en la línea de órdenes del ssh.
fn fragmento(local: u16, remoto: u16) -> String {
    format!("127.0.0.1:{local}:127.0.0.1:{remoto}")
}

/// Cuenta los `-L` de una línea de órdenes.
pub fn cuenta_l(orden: &str) -> usize {
    orden.split_whitespace().filter(|t| *t == "-L").count()
}

/// ¿Es este proceso el túnel de estos pares hacia este host?
pub fn es_tunel(proceso: &Proceso, host: &str, pares: &[(u16, u16)]) -> bool {
    let imagen = proceso.imagen.to_ascii_lowercase();
    if imagen != "ssh" && imagen != "ssh.exe" { return false; }
    if !proceso.orden.split_whitespace().any(|t| t == host) { return false; }
    if !pares.iter().all(|(l, r)| proceso.orden.contains(&fragmento(*l, *r))) { return false; }
    cuenta_l(&proceso.orden) == pares.len()
}

/// ¿Es un túnel nuestro que ocupa algún puerto local del proyecto, aunque su forma no sea la del
/// modo efectivo? Solo cuentan reenvíos a loopback del propio puerto local: un `-R` o un reenvío a
/// otra máquina no es de este proyecto y no se toca.
pub fn ocupa_puertos(proceso: &Proceso, host: &str, locales: &[u16]) -> bool {
    let imagen = proceso.imagen.to_ascii_lowercase();
    if imagen != "ssh" && imagen != "ssh.exe" { return false; }
    if !proceso.orden.split_whitespace().any(|t| t == host) { return false; }
    let tokens: Vec<&str> = proceso.orden.split_whitespace().collect();
    tokens.windows(2).any(|i| i[0] == "-L" && puerto_local_de(i[1]).is_some_and(|p| locales.contains(&p)))
}

/// Puerto del portátil de un reenvío `-L`: `3110:127.0.0.1:3100` o `127.0.0.1:3110:...`.
///
/// [por que se aceptan las dos formas] El bind explícito es opcional y `ssh` las trata igual;
/// exigir una dejaba fuera justo el túnel que había que cerrar (caso real de un cambio de modo).
pub fn puerto_local_de(reenvio: &str) -> Option<u16> {
    let sin_bind = reenvio.strip_prefix("127.0.0.1:").or_else(|| reenvio.strip_prefix("[::1]:")).unwrap_or(reenvio);
    let puerto = sin_bind.split(':').next()?;
    puerto.parse().ok()
}

/// Interpreta el JSON mínimo de `Get-CimInstance` (`[{ProcessId,CommandLine}]` o un solo objeto).
pub fn de_json_cim(texto: &str) -> Vec<Proceso> {
    let Ok(valor) = serde_json::from_str::<serde_json::Value>(texto.trim()) else { return Vec::new(); };
    let filas: Vec<&serde_json::Value> = match &valor {
        serde_json::Value::Array(a) => a.iter().collect(),
        serde_json::Value::Object(_) => vec![&valor],
        _ => Vec::new(),
    };
    filas.iter().filter_map(|f| {
        let pid = f.get("ProcessId").and_then(serde_json::Value::as_u64)? as u32;
        let orden = f.get("CommandLine").and_then(serde_json::Value::as_str)?.to_owned();
        Some(Proceso { pid, imagen: "ssh.exe".to_owned(), orden })
    }).collect()
}

/// Los `ssh` vivos del portátil. Un fallo devuelve vacío: es preferible un huérfano visible a un
/// error que impida arrancar.
/// Caché breve de la tabla de `ssh` (SG-69 REV-08): `status` global y `up` la pedían
/// decenas de veces por invocación (un PowerShell por llamada). 1,5 s basta para un barrido
/// y `tunel::abrir`/`matar` la invalidan al cambiar los túneles.
static CACHE_SSH: Mutex<Option<(Instant, Vec<Proceso>)>> = Mutex::new(None);

/// Los `ssh` vivos, servidos de la caché si se leyó hace menos de 1,5 s.
pub fn ssh_vivos() -> Vec<Proceso> {
    if let Ok(mut cache) = CACHE_SSH.lock() {
        if let Some((cuando, vivos)) = cache.as_ref() {
            if cuando.elapsed() < Duration::from_millis(1500) { return vivos.clone(); }
        }
        let frescos = ssh_vivos_frescos();
        *cache = Some((Instant::now(), frescos.clone()));
        frescos
    } else { ssh_vivos_frescos() }
}

/// Olvida la foto de `ssh_vivos`: lo siguiente la relee del sistema.
pub fn invalidar_cache_ssh() {
    if let Ok(mut cache) = CACHE_SSH.lock() { *cache = None; }
}

fn ssh_vivos_frescos() -> Vec<Proceso> {
    #[cfg(windows)]
    {
        let script = "$ErrorActionPreference='Stop'; @(Get-CimInstance Win32_Process -Filter \"Name='ssh.exe'\" | \
                      Select-Object ProcessId,CommandLine) | ConvertTo-Json -Compress -Depth 3";
        let salida = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .output();
        match salida {
            Ok(s) if s.status.success() => de_json_cim(&String::from_utf8_lossy(&s.stdout)),
            _ => Vec::new(),
        }
    }
    #[cfg(not(windows))]
    {
        // En Linux se lee `/proc` directamente: no hay intérprete de por medio.
        let mut salida = Vec::new();
        let Ok(dir) = std::fs::read_dir("/proc") else { return salida; };
        for entrada in dir.flatten() {
            let pid: u32 = entrada.file_name().to_string_lossy().parse().unwrap_or(0);
            if pid == 0 { continue; }
            let Ok(crudo) = std::fs::read(format!("/proc/{pid}/cmdline")) else { continue; };
            let orden = crudo.split(|b| *b == 0).map(|p| String::from_utf8_lossy(p).into_owned())
                .filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" ");
            if orden.split_whitespace().next().is_some_and(|p| p.ends_with("ssh")) {
                salida.push(Proceso { pid, imagen: "ssh".to_owned(), orden });
            }
        }
        salida
    }
}

/// Salida de `netstat -ano -p TCP` del portátil (para [`crate::sondas::pids_escuchando_local`]).
pub fn netstat() -> String {
    let args: &[&str] = if cfg!(windows) { &["-ano", "-p", "TCP"] } else { &["-ltn"] };
    Command::new(if cfg!(windows) { "netstat.exe" } else { "netstat" })
        .args(args).output().ok()
        .map(|s| String::from_utf8_lossy(&s.stdout).into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod pruebas {

    #[test]
    fn sg69_ssh_vivos_usa_la_cache_reciente() {
        super::invalidar_cache_ssh();
        let primera = super::ssh_vivos();
        let segunda = super::ssh_vivos();
        assert_eq!(primera, segunda, "dentro de la ventana la foto es la misma");
        super::invalidar_cache_ssh();
    }
    use super::*;

    fn proc(orden: &str) -> Proceso {
        Proceso { pid: 1, imagen: "ssh.exe".into(), orden: orden.into() }
    }

    #[test]
    fn reconoce_el_tunel_con_su_forma_exacta() {
        let p = proc("ssh -N -L 127.0.0.1:3110:127.0.0.1:3100 dev66");
        assert!(es_tunel(&p, "dev66", &[(3110, 3100)]));
        // Un reenvío de más es de otra versión: no es nuestro.
        let q = proc("ssh -N -L 127.0.0.1:3110:127.0.0.1:3100 -L 3202:127.0.0.1:3102 dev66");
        assert!(!es_tunel(&q, "dev66", &[(3110, 3100)]));
        // Otro host no es nuestro.
        assert!(!es_tunel(&p, "otro", &[(3110, 3100)]));
        // Ni otro programa.
        assert!(!es_tunel(&Proceso { imagen: "plink.exe".into(), ..p.clone() }, "dev66", &[(3110, 3100)]));
    }

    #[test]
    fn reconoce_el_huerfano_por_sus_puertos_locales() {
        let q = proc("ssh -N -L 3210:127.0.0.1:3100 -L 3211:127.0.0.1:3101 dev66");
        assert!(ocupa_puertos(&q, "dev66", &[3210, 3211]));
        assert!(!ocupa_puertos(&q, "dev66", &[3212]));
        // El inverso no ocupa puertos del portátil.
        assert!(!ocupa_puertos(&proc("ssh -N -R 8071:127.0.0.1:8070 dev66"), "dev66", &[8071]));
    }

    #[test]
    fn el_json_se_lee_con_una_o_varias_filas() {
        let uno = r#"[{"ProcessId":42,"CommandLine":"ssh -N -L 1:127.0.0.1:2 dev66"}]"#;
        assert_eq!(de_json_cim(uno).len(), 1);
        let muchos = r#"[{"ProcessId":42,"CommandLine":"a"},{"ProcessId":43,"CommandLine":"b"}]"#;
        assert_eq!(de_json_cim(muchos).len(), 2);
        // Sin `CommandLine` (proceso elevado) no hay nada que reconocer.
        assert!(de_json_cim(r#"[{"ProcessId":42}]"#).is_empty());
        assert!(de_json_cim("no es json").is_empty());
    }
}
