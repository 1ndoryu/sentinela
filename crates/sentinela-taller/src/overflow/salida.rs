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
    cmd.stdout(Stdio::piped()).stderr(Stdio::null()).stdin(Stdio::null());
    let mut hijo = cmd.spawn().map_err(|e| anyhow::anyhow!("no se pudo lanzar el ejecutor: {e}"))?;
    let stdout = hijo.stdout.take().ok_or_else(|| anyhow::anyhow!("sin stdout del ejecutor"))?;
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
    let codigo = hijo.wait().map(|s| s.code().unwrap_or(1)).unwrap_or(1);
    // SG-115: sin --out la salida se imprime igual, pero una linea gigante se avisa al final.
    if stats.linea_max > 1_000_000 {
        eprintln!("[sentinela] aviso: linea de salida de {} bytes; usa 'sentinela run --out <archivo>' y 'sentinela leer <archivo> --tail 40' (no Get-Content -Tail)", stats.linea_max);
    }
    Ok((codigo, cola.into_iter().collect::<Vec<_>>().join("\n")))
}

/// SG-115: como transmitir pero escribiendo la salida completa a un fichero (streaming) y
/// sin imprimirla; devuelve codigo, estadisticas y la cola corta para clasificar.
pub fn transmitir_a_fichero(mut cmd: Command, ruta: &std::path::Path) -> anyhow::Result<(i32, StatsSalida, String)> {
    use std::io::Write as _;
    cmd.stdout(Stdio::piped()).stderr(Stdio::null()).stdin(Stdio::null());
    let mut hijo = cmd.spawn().map_err(|e| anyhow::anyhow!("no se pudo lanzar el ejecutor: {e}"))?;
    let stdout = hijo.stdout.take().ok_or_else(|| anyhow::anyhow!("sin stdout del ejecutor"))?;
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
                acumula_stats(&buf, &mut stats);
                salida.write_all(&buf)?;
                let l = String::from_utf8_lossy(&buf).trim_end_matches(['\n', '\r']).to_owned();
                cola.push_back(l);
                if cola.len() > 200 { cola.pop_front(); }
            }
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
