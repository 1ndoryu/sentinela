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
            let ruido = (limpiar && super::preparacion::es_ruido_celda(l)) || super::preparacion::es_ruido_systemd(l);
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

/// SG-221: descarga pedida con `--traer` (`remoto:local`): archivo de la VM Colab y destino local.
#[derive(Debug, Clone, PartialEq)]
pub struct Descarga {
    pub remoto: String,
    pub local: std::path::PathBuf,
}

/// SG-221: prefijo de las líneas de control que emite la celda para `--traer`.
pub(crate) const MARCA_TRAER: &str = "__SENTINELA_COLAB_TRAER__=";

/// Estado de una descarga en curso mientras llegan sus trozos base64.
struct EnCurso {
    bytes: u64,
    sha: String,
    escrito: u64,
    archivo: std::fs::File,
    error: bool,
}

/// Decodifica una línea base64 estándar (con `=` de relleno); `None` si trae algo que no es base64.
fn base64_a_bytes(l: &str) -> Option<Vec<u8>> {
    let mut salida = Vec::with_capacity(l.len() / 4 * 3);
    let (mut acum, mut bits) = (0u32, 0u32);
    for b in l.bytes() {
        let v = match b { b'A'..=b'Z' => b - b'A', b'a'..=b'z' => b - b'a' + 26, b'0'..=b'9' => b - b'0' + 52, b'+' => 62, b'/' => 63, b'=' => break, _ => return None } as u32;
        acum = (acum << 6) | v; bits += 6;
        if bits >= 8 { bits -= 8; salida.push(((acum >> bits) & 0xff) as u8); acum &= (1 << bits) - 1; }
    }
    Some(salida)
}

/// Atiende una línea de control de `--traer` (INI/FIN/ERR) y devuelve la descarga en curso.
fn atender_marca_traer(
    resto: &str,
    descargas: &[Descarga],
    ok: &mut [bool],
    en_curso: Option<EnCurso>,
    cola: &mut std::collections::VecDeque<String>,
) -> Option<EnCurso> {
    use std::io::Write as _;
    let mut partes = resto.split_whitespace();
    let clase = partes.next().unwrap_or("");
    let idx: usize = partes.next().and_then(|s| s.parse().ok()).unwrap_or(usize::MAX);
    let Some(d) = descargas.get(idx) else { return en_curso };
    match clase {
        "INI" => {
            let bytes: u64 = partes.next().and_then(|s| s.parse().ok()).unwrap_or(0);
            let sha = partes.next().unwrap_or("").to_owned();
            if let Some(padre) = d.local.parent() {
                // Si la carpeta no se puede crear, File::create de abajo falla y se reporta.
                if !padre.as_os_str().is_empty() { let _ = std::fs::create_dir_all(padre); }
            }
            match std::fs::File::create(&d.local) {
                Ok(archivo) => Some(EnCurso { bytes, sha, escrito: 0, archivo, error: false }),
                Err(_) => { ok[idx] = false; cola.push_back(format!("[traer] no se pudo crear {}", d.local.display())); None }
            }
        }
        "FIN" => {
            let c = en_curso?;
            let EnCurso { bytes, sha, escrito, mut archivo, error } = c;
            let _ = archivo.flush(); drop(archivo);
            let bien = !error && escrito == bytes && crate::transporte::sha256_local(&d.local).is_ok_and(|h| h == sha);
            ok[idx] = bien;
            let linea = if bien { format!("[traer] {} -> {}: {} bytes, sha256 ok", d.remoto, d.local.display(), escrito) } else { format!("[traer] {} -> {}: llegaron {} de {} bytes (sha256 esperado {sha}); descarga fallida", d.remoto, d.local.display(), escrito, bytes) };
            println!("{linea}");
            cola.push_back(linea);
            None
        }
        "ERR" => {
            ok[idx] = false;
            let motivo: Vec<&str> = partes.collect();
            let linea = format!("[traer] {}: no se pudo bajar ({})", d.remoto, motivo.join(" "));
            println!("{linea}");
            cola.push_back(linea);
            en_curso
        }
        _ => en_curso,
    }
}

/// Escribe un trozo base64 a la descarga en curso; marca error si la línea o el disco fallan.
fn trozo_a_descarga(c: &mut EnCurso, l: &str) {
    use std::io::Write as _;
    if l.is_empty() { return; }
    match base64_a_bytes(l) {
        Some(bytes) if c.archivo.write_all(&bytes).is_ok() => c.escrito += bytes.len() as u64,
        _ => c.error = true,
    }
}

/// SG-221: valida y parsea `--traer REMOTO:LOCAL`; solo con `--colab` y sin `--solo-subir`.
///
/// El remoto es absoluto de la VM (`/content/…`); el local puede ser de Windows (`C:/tmp/…`),
/// así que se parte en el primer `:`.
pub fn descargas_de(en_colab: bool, solo_subir: bool, items: &[String]) -> Result<Vec<Descarga>, String> {
    if items.is_empty() { return Ok(Vec::new()); }
    if !en_colab { return Err("--traer solo vale con --colab (baja archivos de la VM al terminar el comando)".to_owned()); }
    if solo_subir { return Err("--traer no se combina con --solo-subir (no hay comando que ejecutar)".to_owned()); }
    let mut salida = Vec::new();
    for item in items {
        let Some((remoto, local)) = item.split_once(':') else {
            return Err(format!("--traer espera REMOTO:LOCAL y llegó '{item}'"));
        };
        if !remoto.starts_with('/') || remoto.contains(['\n', '\r', '\0']) {
            return Err(format!("--traer: la ruta remota debe ser absoluta de la VM (empezar por /): '{remoto}'"));
        }
        if local.trim().is_empty() || local.contains('\0') {
            return Err(format!("--traer: falta la ruta local en '{item}'"));
        }
        salida.push(Descarga { remoto: remoto.to_owned(), local: std::path::PathBuf::from(local) });
    }
    Ok(salida)
}

/// SG-221: como `transmitir_a_fichero`/`transmitir`, pero además baja en trozos los archivos de `--traer`.
///
/// La celda emite `__SENTINELA_COLAB_TRAER__=INI <i> <bytes> <sha256>`, líneas base64 de hasta 1 MiB y
/// `=FIN <i>` (o `=ERR <i> <motivo>`). Los trozos se decodifican y escriben al destino local según
/// llegan: no se imprimen ni entran en la cola, así que la bajada no depende de un buffer fijo del
/// llamante, y el archivo se verifica (tamaño y sha256) al cerrar. Devuelve también si todo llegó.
pub(crate) fn transmitir_con_traer(
    mut cmd: Command,
    salida: Option<&std::path::Path>,
    limpiar: bool,
    descargas: &[Descarga],
) -> anyhow::Result<(i32, StatsSalida, String, bool)> {
    use std::io::Write as _;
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
            match lector.read_until(b'\n', &mut buf) { Ok(0) | Err(_) => break, Ok(_) => lineas.push(String::from_utf8_lossy(&buf).into_owned()) }
        }
        lineas
    }));
    let mut archivo_out = match salida {
        Some(ruta) => {
            if let Some(padre) = ruta.parent() { if !padre.as_os_str().is_empty() { std::fs::create_dir_all(padre)?; } }
            Some(std::io::BufWriter::new(std::fs::File::create(ruta)?))
        }
        None => None,
    };
    let mut cola: std::collections::VecDeque<String> = std::collections::VecDeque::new();
    let mut stats = StatsSalida::default();
    let mut ok = vec![true; descargas.len()];
    let mut en_curso: Option<EnCurso> = None;
    let mut lector = BufReader::new(stdout);
    let mut buf: Vec<u8> = Vec::new();
    loop {
        buf.clear();
        if let Ok(0) | Err(_) = lector.read_until(b'\n', &mut buf) { break; }
        let l = String::from_utf8_lossy(&buf).trim_end_matches(['\n', '\r']).to_owned();
        if let Some(resto) = l.strip_prefix(MARCA_TRAER) {
            en_curso = atender_marca_traer(resto, descargas, &mut ok, en_curso, &mut cola);
            continue;
        }
        if let Some(c) = en_curso.as_mut() {
            trozo_a_descarga(c, &l);
            continue;
        }
        match archivo_out.as_mut() {
            Some(w) => escribir_linea(&buf, l, limpiar, w, &mut stats, &mut cola)?,
            None => linea_a_stdout(&buf, l, &mut stats, &mut cola),
        }
    }
    if let Some(hilo) = hilo_err {
        for linea in &hilo.join().unwrap_or_default() {
            linea_a_stderr(linea, limpiar, archivo_out.as_mut(), &mut stats, &mut cola)?;
        }
    }
    if let Some(w) = archivo_out.as_mut() { w.flush()?; }
    let codigo = hijo.wait().map(|s| s.code().unwrap_or(1)).unwrap_or(1);
    Ok((codigo, stats, cola.into_iter().collect::<Vec<_>>().join("\n"), ok.iter().all(|x| *x)))
}

/// Vuelca una línea de stderr: al fichero si hay --out (salvo ruido con limpiar) y siempre a la cola.
fn linea_a_stderr(linea: &str, limpiar: bool, archivo_out: Option<&mut std::io::BufWriter<std::fs::File>>, stats: &mut StatsSalida, cola: &mut std::collections::VecDeque<String>) -> anyhow::Result<()> {
    use std::io::Write as _;
    let l = linea.trim_end_matches(['\n', '\r']);
    let ruido = (limpiar && super::preparacion::es_ruido_celda(l)) || super::preparacion::es_ruido_systemd(l);
    match archivo_out {
        Some(w) if !ruido => {
            acumula_stats(linea.as_bytes(), stats);
            w.write_all(linea.as_bytes())?;
            if !linea.ends_with('\n') { w.write_all(b"\n")?; }
        }
        Some(_) => {}
        None => { acumula_stats(linea.as_bytes(), stats); println!("{l}"); }
    }
    cola.push_back(l.to_owned());
    if cola.len() > 200 { cola.pop_front(); }
    Ok(())
}

/// Sin --out: vuelca la línea a stdout y a la cola, que se mantiene acotada a 200.
fn linea_a_stdout(buf: &[u8], l: String, stats: &mut StatsSalida, cola: &mut std::collections::VecDeque<String>) {
    acumula_stats(buf, stats);
    println!("{l}");
    cola.push_back(l);
    if cola.len() > 200 { cola.pop_front(); }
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

/// SG-221: base64 estándar (con relleno; otro carácter invalida) y trozos al destino sin pasar por la cola.
#[test]
fn sg221_traer_baja_por_trozos_y_verifica() {
    use super::{base64_a_bytes, transmitir_con_traer, Descarga};
    assert_eq!(base64_a_bytes("aG9sYQ=="), Some(b"hola".to_vec()));
    assert_eq!(base64_a_bytes("YWI="), Some(b"ab".to_vec()));
    assert_eq!(base64_a_bytes("@@"), None);
    let dir = std::env::temp_dir().join(format!("sentinela-sg221-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(std::fs::create_dir_all(&dir).is_ok());
    let origen = dir.join("origen.bin");
    let datos: Vec<u8> = (0..2_500_000u32).map(|i| (i % 251) as u8).collect();
    assert!(std::fs::write(&origen, &datos).is_ok());
    let destino = dir.join("sub/destino.bin");
    let script = "F=\"$1\"; S=$(stat -c %s \"$F\"); H=$(sha256sum \"$F\" | cut -d' ' -f1); echo \"__SENTINELA_COLAB_TRAER__=INI 0 $S $H\"; base64 -w 1048576 \"$F\"; echo \"__SENTINELA_COLAB_TRAER__=FIN 0\"; echo normal";
    let mut cmd = Command::new("sh");
    cmd.args(["-c", script, "_"]).arg(&origen);
    let descargas = [Descarga { remoto: "/content/origen.bin".into(), local: destino.clone() }];
    let res = transmitir_con_traer(cmd, None, true, &descargas);
    assert!(res.is_ok(), "{res:?}");
    if let Ok((codigo, stats, cola, ok)) = &res {
        assert_eq!(*codigo, 0);
        assert!(*ok, "descarga fallida: {cola}");
        assert!(stats.linea_max < 2_000_000, "los trozos no cuentan como linea gigante: {}", stats.linea_max);
        assert!(cola.contains("normal"), "{cola}");
        assert!(!cola.contains("__SENTINELA_COLAB_TRAER__"), "las marcas no van a la cola: {cola}");
    }
    assert_eq!(std::fs::read(&destino).unwrap_or_default(), datos);
    let _ = std::fs::remove_dir_all(&dir);
}

/// SG-221: `--traer` exige `--colab`, no va con `--solo-subir` y valida `REMOTO:LOCAL`.
#[test]
fn sg221_descargas_de_valida_remoto_local() {
    let ok = super::descargas_de(true, false, &["/content/a.bin:C:/tmp/a.bin".into()]).unwrap_or_default();
    assert_eq!((ok.len(), ok[0].remoto.as_str(), ok[0].local.to_string_lossy().as_ref()), (1, "/content/a.bin", "C:/tmp/a.bin"));
    for malo in ["sin-dos-puntos", "relativo/a:/tmp/a", "/content/a:"] {
        assert!(super::descargas_de(true, false, &[malo.into()]).is_err(), "{malo}");
    }
    assert!(super::descargas_de(false, false, &["/content/a:/tmp/a".into()]).is_err());
    assert!(super::descargas_de(true, true, &["/content/a:/tmp/a".into()]).is_err());
}

/// SG-221: un archivo ausente en la VM o un sha que no cuadra dejan la descarga en fallo.
#[test]
fn sg221_traer_archivo_ausente_o_corrupto_marca_fallo() {
    use super::{transmitir_con_traer, Descarga};
    let dir = std::env::temp_dir().join(format!("sentinela-sg221-malo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(std::fs::create_dir_all(&dir).is_ok());
    let descargas = [Descarga { remoto: "/content/x.bin".into(), local: dir.join("no-llega.bin") }];
    let mut cmd = Command::new("sh");
    cmd.args(["-c", "echo \"__SENTINELA_COLAB_TRAER__=ERR 0 no existe en la VM\""]);
    let r1 = transmitir_con_traer(cmd, None, true, &descargas);
    assert!(matches!(&r1, Ok((_, _, c, false)) if c.contains("no se pudo bajar")), "{r1:?}");
    // Trozo con sha que no corresponde al contenido: FIN debe rechazarlo.
    let mut cmd = Command::new("sh");
    cmd.args(["-c", "echo \"__SENTINELA_COLAB_TRAER__=INI 0 4 0000000000000000000000000000000000000000000000000000000000000000\"; echo aG9sYQ==; echo \"__SENTINELA_COLAB_TRAER__=FIN 0\""]);
    let r2 = transmitir_con_traer(cmd, None, true, &descargas);
    assert!(matches!(&r2, Ok((_, _, c, false)) if c.contains("descarga fallida")), "{r2:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// SG-223: `run --out` de un binario sale byte a byte aunque `systemd-run` escriba su aviso en stderr.
#[test]
fn sg223_out_binario_intacto_sin_ruido_de_systemd() {
    let destino = std::env::temp_dir().join(format!("sentinela-sg223-{}.bin", std::process::id()));
    let mut cmd = Command::new("sh");
    cmd.args(["-c", "head -c 256 /dev/zero; printf 'Running as unit: run-u42.service; invocation ID: abc123\\n' >&2"]);
    let res = transmitir_a_fichero(cmd, &destino, false);
    let contenido = std::fs::read(&destino).unwrap_or_default();
    assert!(res.is_ok() && contenido.len() == 256 && contenido.iter().all(|b| *b == 0), "{res:?} {} bytes", contenido.len());
    let _ = std::fs::remove_file(&destino);
}

}
