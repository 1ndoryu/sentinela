/*! Sondas de arranque: ¿escucha el puerto?, ¿responde el health check?, ¿está libre?

[por que un GET a mano y no un cliente HTTP] Lo único que hace falta es un `GET` a loopback con
`Host` fijo y cortar a los 64 KB: una dependencia HTTP completa (TLS, redirecciones, chunked) sería
código que este binario no usa y que habría que mantener auditado. El servidor del taller responde
HTTP/1.1 plano en el puerto de la ficha.

[por que se reintenta en vez de esperar un tiempo fijo] Un build en frío tarda entre 4 y 5 minutos
y uno caliente, segundos. Esperar el máximo siempre cuesta minutos por arranque; sondear cada
segundo devuelve verde en cuanto lo hay. */

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

use crate::comandos;
use crate::config::Ajustes;
use crate::transporte;

/// Un intento de GET a `127.0.0.1:<puerto><ruta>`. `None` si no conecta o no responde.
pub fn get_local(puerto: u16, ruta: &str) -> Option<(u16, String)> {
    let direccion = format!("127.0.0.1:{puerto}");
    let destino = direccion.to_socket_addrs().ok()?.next()?;
    // V191: en Windows un puerto local cerrado agota el timeout (2 s por puerto y proyecto en deriva);
    // en loopback el saludo TCP lo cierra el núcleo, así que 500 ms no descartan un servidor sano.
    let mut flujo = TcpStream::connect_timeout(&destino, Duration::from_millis(500)).ok()?;
    flujo.set_read_timeout(Some(Duration::from_millis(2_000))).ok()?;
    let peticion = format!("GET {ruta} HTTP/1.1\r\nHost: 127.0.0.1:{puerto}\r\nConnection: close\r\n\r\n");
    flujo.write_all(peticion.as_bytes()).ok()?;
    let mut datos = Vec::new();
    // 64 KB es suficiente para la cabecera y el `<title>`; un cuerpo mayor se ignora.
    flujo.take(64 * 1024).read_to_end(&mut datos).ok()?;
    let texto = String::from_utf8_lossy(&datos);
    let (cabecera, cuerpo) = texto.split_once("\r\n\r\n").unwrap_or((&texto, ""));
    let codigo = cabecera.split_whitespace().nth(1)?.parse().ok()?;
    Some((codigo, cuerpo.to_owned()))
}

/// ¿Acepta este puerto? El health check da verde con 200 y, si hay marcador, con el marcador.
pub fn acepta_local(puerto: u16, ruta: &str, marcador: Option<&str>) -> bool {
    get_local(puerto, ruta).is_some_and(|(codigo, cuerpo)| {
        codigo == 200 && marcador.is_none_or(|m| cuerpo.contains(m))
    })
}

/// Espera a que el health check responda, sondeando cada segundo hasta el límite.
pub fn esperar_sonda(puerto: u16, ruta: &str, limite: Duration, marcador: Option<&str>) -> bool {
    let inicio = Instant::now();
    let fin = inicio + limite;
    let mut intentos = 0u32;
    loop {
        intentos += 1;
        if acepta_local(puerto, ruta, marcador) { return true; }
        if intentos.is_multiple_of(15) { eprintln!("[sonda] puerto {puerto} sin respuesta todavía ({}s, intento {intentos})...", inicio.elapsed().as_secs()); }
        if Instant::now() >= fin { return false; }
        std::thread::sleep(Duration::from_millis(1_000));
    }
}

/// Igual, pero la sonda corre en el taller (proyecto sin túnel: su loopback es el que sirve).
pub fn esperar_sonda_remota(ajustes: &Ajustes, puerto: u16, ruta: &str, limite: Duration, marcador: Option<&str>) -> bool {
    let orden = comandos::orden_sonda(puerto, ruta, marcador);
    let inicio = Instant::now();
    let fin = inicio + limite;
    let mut intentos = 0u32;
    loop {
        intentos += 1;
        if let Ok(s) = transporte::correr(&ajustes.host, &orden, &[], ajustes) {
            if s.stdout.trim() == "200" { return true; }
        }
        if intentos.is_multiple_of(15) { eprintln!("[sonda] puerto {puerto} (remota) sin respuesta todavía ({}s, intento {intentos})...", inicio.elapsed().as_secs()); }
        if Instant::now() >= fin { return false; }
        std::thread::sleep(Duration::from_millis(1_000));
    }
}

/// Una línea de `ss -ltnH`: `<estado> <recv-q> <send-q> <local> <peer>`.
pub fn direccion_de_ss(linea: &str) -> Option<String> {
    linea.split_whitespace().nth(3).map(str::to_owned)
}

/// ¿Es una dirección de escucha pública (no loopback)?
pub fn es_publica(direccion: &str) -> bool {
    let host = direccion.rsplit_once(':').map_or(direccion, |(h, _)| h);
    !(host.starts_with("127.") || host == "[::1]")
}

/// ¿Alguna de estas direcciones es una escucha pública (no loopback)?
///
/// [por que cuenta] Un backend que escucha en `0.0.0.0` queda expuesto en el taller sin firewall: el
/// `up` lo dice antes de dar verde, no después de que alguien lo encuentre.
pub fn hay_publica(salida_ss: &str) -> bool {
    salida_ss.lines().filter_map(direccion_de_ss).any(|d| es_publica(&d))
}

/// ¿Escucha ESTE puerto fuera de loopback? Solo el puerto del proyecto cuenta: el taller sirve otros.
pub fn publica_en(salida_ss: &str, puerto: u16) -> bool {
    salida_ss.lines().filter_map(direccion_de_ss)
        .any(|d| d.ends_with(&format!(":{puerto}")) && es_publica(&d))
}

/// ¿Escucha este puerto en esta salida de `ss -ltnH`?
pub fn escucha(salida_ss: &str, puerto: u16) -> bool {
    salida_ss.lines().filter_map(direccion_de_ss).any(|d| d.ends_with(&format!(":{puerto}")))
}

/// Espera a que todos los puertos escuchen y ninguno quede público.
///
/// Devuelve `Err(motivo)` con el primer fallo que impide el verde: público, o tiempo agotado.
pub fn esperar_escucha(ajustes: &Ajustes, puertos: &[u16], limite: Duration) -> Result<(), String> {
    let orden = "ss -ltnH";
    let fin = Instant::now() + limite;
    loop {
        let salida = transporte::correr(&ajustes.host, orden, &[], ajustes)
            .map_err(|e| format!("no se pudo leer `ss` en {}: {e}", ajustes.host))?;
        if salida.codigo != 0 { return Err(format!("`ss` falló en {}: {}", ajustes.host, salida.stderr.trim())); }
        // Solo los puertos de este proyecto: otro servicio del taller puede escuchar público sin
        // que este `up` tenga nada que ver.
        if let Some(p) = puertos.iter().find(|p| publica_en(&salida.stdout, **p)) {
            return Err(format!("el puerto {p} escucha fuera de loopback en {}", ajustes.host));
        }
        if puertos.iter().all(|p| escucha(&salida.stdout, *p)) { return Ok(()); }
        if Instant::now() >= fin { return Err(format!("no escuchan los puertos {puertos:?} en {}", ajustes.host)); }
        std::thread::sleep(Duration::from_millis(1_000));
    }
}

/// Espera a que ninguno de estos puertos escuche (antes de restaurar la BD, por ejemplo).
pub fn esperar_libre(ajustes: &Ajustes, puertos: &[u16], limite: Duration) -> Result<(), String> {
    let fin = Instant::now() + limite;
    loop {
        let salida = transporte::correr(&ajustes.host, "ss -ltnH", &[], ajustes)
            .map_err(|e| format!("no se pudo leer `ss` en {}: {e}", ajustes.host))?;
        if !puertos.iter().any(|p| escucha(&salida.stdout, *p)) { return Ok(()); }
        if Instant::now() >= fin { return Err(format!("los puertos {puertos:?} siguen ocupados en {}", ajustes.host)); }
        std::thread::sleep(Duration::from_millis(1_000));
    }
}

/// PIDs que escuchan en estos puertos según `netstat -ano -p TCP` (lado portátil).
///
/// Se exige `127.0.0.1`/`[::1]` local y conexión no establecida: un cliente conectado a ese puerto
/// no es el túnel, y una escucha en `0.0.0.0` no es el nuestro.
pub fn pids_escuchando_local(netstat: &str, puertos: &[u16]) -> Vec<u32> {
    let mut pids = Vec::new();
    for linea in netstat.lines() {
        let campos: Vec<&str> = linea.split_whitespace().collect();
        // Formato de `netstat -ano -p TCP`: Proto, Local, Remota, Estado, PID.
        if campos.len() < 5 || !campos[0].eq_ignore_ascii_case("TCP") { continue; }
        let local = campos[1];
        let remoto = campos[2];
        let pid = campos[4].parse().unwrap_or(0);
        if pid == 0 { continue; }
        let puerto_ok = puertos.iter().any(|p| local.ends_with(&format!(":{p}")));
        let loopback = local.starts_with("127.") || local.starts_with("[::1]");
        let no_establecida = remoto.ends_with(":0");
        if puerto_ok && loopback && no_establecida && !pids.contains(&pid) { pids.push(pid); }
    }
    pids
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn ss_publica_y_privada() {
        let ss = "LISTEN 0 4096 0.0.0.0:3100 0.0.0.0:*\nLISTEN 0 4096 127.0.0.1:3101 0.0.0.0:*\n";
        assert!(hay_publica(ss));
        assert!(escucha(ss, 3101));
        let solo_local = "LISTEN 0 4096 127.0.0.1:3101 0.0.0.0:*\nLISTEN 0 4096 [::1]:3102 [::]:*\n";
        assert!(!hay_publica(solo_local));
        assert!(escucha(solo_local, 3102));
    }

    #[test]
    fn netstat_solo_cuenta_escuchas_de_loopback() {
        let netstat = "  TCP    127.0.0.1:3100   0.0.0.0:0   LISTENING   4321\n  \
                       TCP    0.0.0.0:3100     0.0.0.0:0   LISTENING   9999\n  \
                       TCP    127.0.0.1:3100   127.0.0.1:55123  ESTABLISHED 5555\n";
        assert_eq!(pids_escuchando_local(netstat, &[3100]), vec![4321]);
        assert!(pids_escuchando_local(netstat, &[4000]).is_empty());
    }

    #[test]
    fn un_puerto_cerrado_no_responde() {
        // 1 en loopback casi nunca tiene un HTTP del taller: si responde, no es 200 de un servicio nuestro.
        assert!(get_local(1, "/").is_none_or(|(c, _)| c != 200));
    }
}
