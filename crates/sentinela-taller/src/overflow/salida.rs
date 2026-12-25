//! SG-115: transmitir la salida de un ejecutor (a stdout o a fichero) con estadisticas.
//! Vive fuera de mod.rs para que ese archivo no pase de 450 lineas efectivas.

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};

/// SG-115: estadisticas de una salida transmitida (bytes, lineas, linea maxima).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StatsSalida { pub bytes: u64, pub lineas: u64, pub linea_max: usize }

pub(super) fn acumula_stats(linea: &[u8], stats: &mut StatsSalida) {
    let mut cuerpo = linea;
    if cuerpo.last() == Some(&b'\n') { cuerpo = &cuerpo[..cuerpo.len() - 1]; }
    stats.bytes += linea.len() as u64;
    stats.lineas += 1;
    stats.linea_max = stats.linea_max.max(cuerpo.len());
}

pub(crate) fn transmitir(mut cmd: Command) -> anyhow::Result<(i32, String)> {
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(Stdio::null());
    let mut hijo = cmd.spawn().map_err(|e| anyhow::anyhow!("no se pudo lanzar el ejecutor: {e}"))?;
    let stdout = hijo.stdout.take().ok_or_else(|| anyhow::anyhow!("sin stdout del ejecutor"))?;
    let stderr = hijo.stderr.take();
    let hilo_err = stderr.map(|e| std::thread::spawn(move || {
        let mut lector = BufReader::new(e);
        let mut lineas: Vec<String> = Vec::new();
        let mut buf: Vec<u8> = Vec::new();
        loop {
            buf.clear();
            match lector.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => lineas.push(String::from_utf8_lossy(&buf).trim_end_matches(['\n', '\r']).to_owned()),
            }
        }
        lineas
    }));
    let mut cola: std::collections::VecDeque<String> = std::collections::VecDeque::new();
    let mut stats = StatsSalida::default();
    let mut lector = BufReader::new(stdout);
    let mut buf: Vec<u8> = Vec::new();
    loop {
        buf.clear();
        match lector.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                acumula_stats(&buf, &mut stats);
                let l = String::from_utf8_lossy(&buf).trim_end_matches(['\n', '\r']).to_owned();
                println!("{l}");
                cola.push_back(l);
                if cola.len() > 200 { cola.pop_front(); }
            }
        }
    }
    // SG-161: el stderr no se descarta; se imprime y entra en la cola para que la causa
    // de un fallo de ssh/CLI no se pierda cuando no se usa `--out`.
    if let Some(hilo) = hilo_err {
        for l in hilo.join().unwrap_or_default() {
            acumula_stats(l.as_bytes(), &mut stats);
            println!("{l}");
            cola.push_back(l);
            if cola.len() > 200 { cola.pop_front(); }
        }
    }
    let codigo = hijo.wait().map(|s| s.code().unwrap_or(1)).unwrap_or(1);
    // SG-115: sin --out la salida se imprime igual, pero una linea gigante se avisa al final.
    if stats.linea_max > 1_000_000 {
        eprintln!("[sentinela] aviso: linea de salida de {} bytes; usa 'sentinela run --out <archivo>' y 'sentinela leer <archivo> --tail 40' (no Get-Content -Tail)", stats.linea_max);
    }
    Ok((codigo, cola.into_iter().collect::<Vec<_>>().join("\n")))
}

/// SG-115 + SG-135: como transmitir pero escribiendo la salida completa a un fichero
/// (streaming) y sin imprimirla; devuelve codigo, estadisticas y la cola corta para clasificar.
/// SG-135: el stderr tambien va al fichero (antes se perdia en la 66) y, con `limpiar`, las
/// lineas de infraestructura de Colab (marcadores, `[colab]`, saldo) no ensucian ni cuentan.
/// SG-145: el ruido no va al fichero, pero si a la cola: ahi viven los marcadores
/// __SENTINELA_COLAB_RC__/BOOT/BYTES y el saldo que usa la clasificacion.
fn escribir_linea(
    buf: &[u8],
    l: String,
    limpiar: bool,
    salida: &mut impl std::io::Write,
    stats: &mut StatsSalida,
    cola: &mut std::collections::VecDeque<String>,
) -> anyhow::Result<()> {
    let ruido = limpiar && super::preparacion::es_ruido_celda(&l);
    if !ruido {
        acumula_stats(buf, stats);
        salida.write_all(buf)?;
    }
    cola.push_back(l);
    if cola.len() > 200 { cola.pop_front(); }
    Ok(())
}

pub fn transmitir_a_fichero(mut cmd: Command, ruta: &std::path::Path, limpiar: bool) -> anyhow::Result<(i32, StatsSalida, String)> {
    use std::io::Write as _;
    cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(Stdio::null());
    let mut hijo = cmd.spawn().map_err(|e| anyhow::anyhow!("no se pudo lanzar el ejecutor: {e}"))?;
    let stdout = hijo.stdout.take().ok_or_else(|| anyhow::anyhow!("sin stdout del ejecutor"))?;
    // SG-135: el stderr se drena en un hilo (si nadie lo lee, el hijo se bloquea al llenar la tuberia).
    let stderr = hijo.stderr.take();
    let hilo_err = stderr.map(|e| std::thread::spawn(move || {
        let mut lector = BufReader::new(e);
        let mut lineas: Vec<String> = Vec::new();
        let mut buf: Vec<u8> = Vec::new();
        loop {
            buf.clear();
            match lector.read_until(b'\n', &mut buf) { Ok(0) | Err(_) => break, Ok(_) => lineas.push(String::from_utf8_lossy(&buf).into_owned()) }
        }
        lineas
    }));
    if let Some(padre) = ruta.parent() { if !padre.as_os_str().is_empty() { std::fs::create_dir_all(padre)?; } }
    let mut salida = std::io::BufWriter::new(std::fs::File::create(ruta)?);
    let mut cola: std::collections::VecDeque<String> = std::collections::VecDeque::new();
    let mut stats = StatsSalida::default();
    let mut lector = BufReader::new(stdout);
    let mut buf: Vec<u8> = Vec::new();
    loop {
        buf.clear();
        match lector.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let l = String::from_utf8_lossy(&buf).trim_end_matches(['\n', '\r']).to_owned();
                escribir_linea(&buf, l, limpiar, &mut salida, &mut stats, &mut cola)?;
            }
        }
    }
    // SG-135: stderr completo al fichero tras el stdout (la intercalacion se pierde;
    // el contenido y la causa ya no se pierden, que era el bug de la 66).
    if let Some(hilo) = hilo_err {
        let lineas_err = hilo.join().unwrap_or_default();
        for linea in &lineas_err {
            let l = linea.trim_end_matches(['\n', '\r']);
            let ruido = limpiar && super::preparacion::es_ruido_celda(l);
            if !ruido {
                acumula_stats(linea.as_bytes(), &mut stats);
                salida.write_all(linea.as_bytes())?;
                if !linea.ends_with('\n') { salida.write_all(b"\n")?; }
            }
            cola.push_back(l.to_owned());
            if cola.len() > 200 { cola.pop_front(); }
        }
    }
    salida.flush()?;
    let codigo = hijo.wait().map(|s| s.code().unwrap_or(1)).unwrap_or(1);
    Ok((codigo, stats, cola.into_iter().collect::<Vec<_>>().join("\n")))
}

/// SG-115: resumen de una salida guardada con --out (bytes, lineas, linea_max, sha256, aviso).
pub fn resumen_salida(ruta: &std::path::Path, stats: &StatsSalida) {
    let sha = crate::transporte::sha256_local(ruta).unwrap_or_else(|_| "sin-calcular".to_owned());
    println!("salida: bytes={} lineas={} linea_max={} sha256={} ruta={}", stats.bytes, stats.lineas, stats.linea_max, sha, ruta.display());
    if stats.linea_max > 1_000_000 {
        eprintln!("aviso: linea maxima de {} bytes; leela con 'sentinela leer {} --tail 40' (no uses Get-Content -Tail)", stats.linea_max, ruta.display());
    }
}


#[cfg(test)]
mod pruebas {
    use std::process::Command;

    use super::{transmitir, transmitir_a_fichero};

/// SG-161: sin `--out`, `transmitir` tambien conserva stderr en la cola para la causa.
#[test]
fn sg161_transmitir_conserva_stderr() {
    let mut cmd = Command::new("sh");
    cmd.args(["-c", "printf 'salida\\n'; printf 'error-err\\n' >&2"]);
    let (codigo, cola) = transmitir(cmd).expect("transmitir");
    assert_eq!(codigo, 0);
    assert!(cola.contains("salida"), "{cola}");
    assert!(cola.contains("error-err"), "stderr perdido: {cola}");
}

/// SG-135: con limpiar, el fichero guarda stdout+stderr reales y ninguna linea de ruido;
/// sin limpiar, el stderr tambien se conserva (antes se perdia en Stdio::null).
#[test]
fn sg135_out_conserva_stderr_y_limpia_marcadores() {
        let dir = std::env::temp_dir().join(format!("sentinela-sg135-{}", std::process::id()));
        assert!(std::fs::create_dir_all(&dir).is_ok());
        let script = "printf 'salida-real\\n'; printf 'error-real\\n' >&2; printf '__SENTINELA_COLAB_RC__=0\\n'; printf '[colab] Session READY.\\n'; printf 'Current balance: 560 CU\\n'";
        for (limpiar, debe, nombre) in [(true, true, "limpio.txt"), (false, false, "sucio.txt")] {
            let destino = dir.join(nombre);
            let mut cmd = Command::new("sh");
            cmd.args(["-c", script]);
            let res = transmitir_a_fichero(cmd, &destino, limpiar);
            assert!(res.is_ok(), "{res:?}");
            let contenido = std::fs::read_to_string(&destino).unwrap_or_default();
            assert!(contenido.contains("salida-real"), "{contenido}");
            assert!(contenido.contains("error-real"), "stderr perdido: {contenido}");
            assert_eq!(contenido.contains("__SENTINELA_COLAB_RC__"), !debe, "limpiar={limpiar}: {contenido}");
            assert_eq!(contenido.contains("Current balance"), !debe, "limpiar={limpiar}: {contenido}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

#[test]
fn sg145_out_conserva_rc_en_cola_sin_ensuciar_fichero() {
        let dir = std::env::temp_dir().join(format!("sentinela-sg145-{}", std::process::id()));
        assert!(std::fs::create_dir_all(&dir).is_ok());
        let destino = dir.join("limpio.txt");
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "printf 'salida-real\\n'; printf '__SENTINELA_COLAB_RC__=0\\n'; printf 'Current balance: 560 CU\\n'"]);
        let res = transmitir_a_fichero(cmd, &destino, true);
        assert!(res.is_ok(), "{res:?}");
        if let Ok((_, _, cola)) = &res {
            assert!(cola.contains("__SENTINELA_COLAB_RC__=0"), "la cola debe conservar el RC: {cola}");
            assert!(cola.contains("Current balance: 560 CU"), "la cola debe conservar el saldo: {cola}");
        }
        let contenido = std::fs::read_to_string(&destino).unwrap_or_default();
        assert!(contenido.contains("salida-real"), "{contenido}");
        assert!(!contenido.contains("__SENTINELA_COLAB_RC__"), "el fichero debe quedar limpio: {contenido}");
        assert!(!contenido.contains("Current balance"), "el fichero debe quedar limpio: {contenido}");
        let _ = std::fs::remove_dir_all(&dir);
    }
    
    
#[test]
fn sg115_transmitir_a_fichero_linea_gigante() {
        let dir = std::env::temp_dir().join(format!("sentinela-sg115-{}", std::process::id()));
        assert!(std::fs::create_dir_all(&dir).is_ok());
        let destino = dir.join("salida.txt");
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "printf 'ok\\n'; head -c 1960000 /dev/zero | tr '\\0' 'x'; printf '\\nfin\\n'"] );
        let res = transmitir_a_fichero(cmd, &destino, false);
        assert!(res.is_ok());
        if let Ok((codigo, stats, _cola)) = &res {
            assert_eq!(*codigo, 0);
            assert_eq!(stats.linea_max, 1_960_000);
            assert!(stats.bytes > 1_960_000);
        }
        let contenido = std::fs::read(&destino).unwrap_or_default();
        assert_eq!(contenido.len(), 1_960_000 + 8);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
