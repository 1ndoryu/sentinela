//! `sentinela leer`: lector seguro de archivos grandes (SG-114).
//! Nunca vuelca un archivo entero por defecto: cuenta en streaming (lineas,
//! linea maxima, anillo de ultimas lineas) y trunca cada linea a --max-linea
//! salvo --completo. Es la alternativa registrada a Get-Content -Tail de
//! PowerShell, que sobre una linea de ~2 MB se cuelga CPU (caso 2026-12-23).

use std::collections::VecDeque;
use std::io::{BufRead, BufReader};
use std::path::Path;

#[derive(Debug, Clone, Copy, Default)]
pub struct OpcionesLeer {
    pub tail: Option<usize>,
    pub resumen: bool,
    pub completo: bool,
    pub max_linea: Option<usize>,
}

#[derive(Debug, Clone)]
pub struct ResultadoLeer {
    pub bytes: u64,
    pub lineas: u64,
    pub linea_max: usize,
    pub primeras: Vec<String>,
    pub ultimas: Vec<String>,
}

/// Trunca una linea a max bytes por frontera de caracter, con marcador de lo omitido.
fn truncar(linea: &str, max: usize, completo: bool) -> String {
    if completo || linea.len() <= max { return linea.to_owned(); }
    let mut corte = max.min(linea.len());
    while corte > 0 && !linea.is_char_boundary(corte) { corte -= 1; }
    format!("{}{}[truncada: {} bytes]", &linea[..corte], "", linea.len() - corte)
}

/// Analiza el archivo en streaming: estadisticas y primeras/ultimas N lineas ya truncadas.
pub fn analizar(ruta: &Path, ultimas_n: usize, primeras_n: usize, max_linea: usize, completo: bool) -> std::io::Result<ResultadoLeer> {
    let archivo = std::fs::File::open(ruta)?;
    let bytes = archivo.metadata()?.len();
    let mut lector = BufReader::with_capacity(64 * 1024, archivo);
    let mut res = ResultadoLeer { bytes, lineas: 0, linea_max: 0, primeras: Vec::new(), ultimas: Vec::new() };
    let mut anillo: VecDeque<String> = VecDeque::new();
    let mut buf: Vec<u8> = Vec::new();
    loop {
        buf.clear();
        let leidos = lector.read_until(b'\n', &mut buf)?;
        if leidos == 0 { break; }
        let mut linea_bytes = &buf[..];
        if linea_bytes.last() == Some(&b'\n') { linea_bytes = &linea_bytes[..linea_bytes.len() - 1]; if linea_bytes.last() == Some(&b'\r') { linea_bytes = &linea_bytes[..linea_bytes.len() - 1]; } }
        res.lineas += 1;
        res.linea_max = res.linea_max.max(linea_bytes.len());
        let texto = String::from_utf8_lossy(linea_bytes).into_owned();
        let corta = truncar(&texto, max_linea, completo);
        if res.primeras.len() < primeras_n { res.primeras.push(corta.clone()); }
        anillo.push_back(corta);
        while anillo.len() > ultimas_n.max(1) { anillo.pop_front(); }
    }
    res.ultimas = anillo.into_iter().collect();
    if ultimas_n == 0 { res.ultimas.clear(); }
    Ok(res)
}

pub fn ejecutar(ruta: &str, op: &OpcionesLeer) -> i32 {
    let ruta_path = Path::new(ruta);
    let max_linea = op.max_linea.unwrap_or(4096);
    let n_tail = op.tail.unwrap_or(40);
    let (primeras_n, ultimas_n) = if op.resumen { (op.tail.unwrap_or(5), op.tail.unwrap_or(5)) } else { (0, n_tail) };
    let res = match analizar(ruta_path, ultimas_n, primeras_n, max_linea, op.completo) {
        Ok(r) => r,
        Err(e) => { eprintln!("sentinela leer: no se pudo leer {ruta}: {e}"); return 2; }
    };
    if op.resumen {
        println!("archivo: {ruta}");
        println!("bytes: {}", res.bytes);
        println!("lineas: {}", res.lineas);
        println!("linea_max: {} bytes", res.linea_max);
        match crate::transporte::sha256_local(ruta_path) { Ok(h) => println!("sha256: {h}"), Err(e) => println!("sha256: sin calcular ({e})"), }
        println!("primeras {} lineas:", res.primeras.len());
        for l in &res.primeras { println!("{l}"); }
        println!("ultimas {} lineas:", res.ultimas.len());
        for l in &res.ultimas { println!("{l}"); }
    } else {
        for l in &res.ultimas { println!("{l}"); }
    }
    if res.linea_max > 1_000_000 && !op.completo {
        eprintln!("sentinela leer: aviso: linea maxima de {} bytes truncada a {max_linea}; usa --completo solo si la necesitas entera", res.linea_max);
    }
    0
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn sg114_linea_gigante_truncada_y_resumen() {
        let dir = std::env::temp_dir().join(format!("sentinela-sg114-{}", std::process::id()));
        assert!(std::fs::create_dir_all(&dir).is_ok());
        let ruta = dir.join("salida.txt");
        let gigante = "x".repeat(1_960_000);
        assert!(std::fs::write(&ruta, format!("primera\n{gigante}\nultima\n")).is_ok());
        let r = analizar(&ruta, 40, 5, 4096, false);
        assert!(r.is_ok());
        if let Ok(r) = &r {
            assert_eq!(r.lineas, 3);
            assert_eq!(r.linea_max, 1_960_000);
            assert!(r.ultimas.iter().any(|l| l.len() < 4200 && l.contains("[truncada:")), "{r:?}");
            assert_eq!(primeras_de(r), "primera");
        }
        let completo = analizar(&ruta, 40, 5, 4096, true);
        assert!(completo.is_ok());
        if let Ok(c) = &completo { assert!(c.ultimas.iter().any(|l| l.len() == 1_960_000)); }
        assert!(analizar(&dir.join("no-existe.txt"), 40, 5, 4096, false).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn primeras_de(r: &ResultadoLeer) -> &str { r.primeras.first().map(String::as_str).unwrap_or("") }
}
