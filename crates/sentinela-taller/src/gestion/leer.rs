//! `sentinela leer`: lector seguro de archivos grandes (SG-114).
//! Nunca vuelca un archivo entero por defecto: cuenta en streaming (lineas,
//! linea maxima, anillo de ultimas lineas) y trunca cada linea a --max-linea
//! salvo --completo. Es la alternativa registrada a Get-Content -Tail de
//! PowerShell, que sobre una linea de ~2 MB se cuelga CPU (caso 2026-12-23).

use std::collections::VecDeque;
use std::io::Read;
use std::path::Path;

const TROZO: usize = 8 * 1024;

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

#[derive(Default)]
struct Linea {
    total: usize,
    conservado: Vec<u8>,
    ultimo: Option<u8>,
}

impl Linea {
    fn agregar(&mut self, byte: u8, max_linea: usize, completo: bool) {
        self.total += 1;
        self.ultimo = Some(byte);
        if completo || self.conservado.len() < max_linea { self.conservado.push(byte); }
    }

    fn cerrar(&mut self, fin_con_salto: bool, max_linea: usize, completo: bool) -> (String, usize) {
        let mut total = self.total;
        if fin_con_salto && self.ultimo == Some(b'\r') {
            total -= 1;
            if self.conservado.len() > total { self.conservado.truncate(total); }
        }
        let texto = construir_linea(&self.conservado, total, max_linea, completo);
        self.total = 0;
        self.ultimo = None;
        self.conservado.clear();
        (texto, total)
    }
}

/// Construye la linea ya truncada; `total` es la longitud real sin `\n` ni `\r` final.
fn construir_linea(conservado: &[u8], total: usize, max_linea: usize, completo: bool) -> String {
    if completo || total <= max_linea { return String::from_utf8_lossy(conservado).into_owned(); }
    let texto = String::from_utf8_lossy(conservado);
    let mut corte = max_linea.min(texto.len());
    while corte > 0 && !texto.is_char_boundary(corte) { corte -= 1; }
    format!("{}[truncada: {} bytes]", &texto[..corte], total.saturating_sub(corte))
}

fn guardar(res: &mut ResultadoLeer, anillo: &mut VecDeque<String>, texto: String, largo: usize, primeras_n: usize, ultimas_n: usize) {
    res.lineas += 1;
    res.linea_max = res.linea_max.max(largo);
    if res.primeras.len() < primeras_n { res.primeras.push(texto.clone()); }
    anillo.push_back(texto);
    while anillo.len() > ultimas_n.max(1) { anillo.pop_front(); }
}

/// Analiza el archivo en streaming: estadisticas y primeras/ultimas N lineas ya truncadas.
pub fn analizar(ruta: &Path, ultimas_n: usize, primeras_n: usize, max_linea: usize, completo: bool) -> std::io::Result<ResultadoLeer> {
    let mut archivo = std::fs::File::open(ruta)?;
    let bytes = archivo.metadata()?.len();
    let mut res = ResultadoLeer { bytes, lineas: 0, linea_max: 0, primeras: Vec::new(), ultimas: Vec::new() };
    let mut anillo: VecDeque<String> = VecDeque::new();
    let mut linea = Linea::default();
    let mut trozo = [0u8; TROZO];
    loop {
        let leidos = archivo.read(&mut trozo)?;
        if leidos == 0 { break; }
        for &byte in &trozo[..leidos] {
            if byte == b'\n' {
                let (texto, largo) = linea.cerrar(true, max_linea, completo);
                guardar(&mut res, &mut anillo, texto, largo, primeras_n, ultimas_n);
            } else {
                linea.agregar(byte, max_linea, completo);
            }
        }
    }
    if linea.total > 0 {
        let (texto, largo) = linea.cerrar(false, max_linea, completo);
        guardar(&mut res, &mut anillo, texto, largo, primeras_n, ultimas_n);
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

    #[test]
    fn sg136_linea_de_20mb_streaming_crlf_y_ultima_sin_salto() {
        let dir = std::env::temp_dir().join(format!("sentinela-sg136-{}", std::process::id()));
        assert!(std::fs::create_dir_all(&dir).is_ok());
        let ruta = dir.join("salida.txt");
        let gigante = "x".repeat(20_000_000);
        assert!(std::fs::write(&ruta, format!("primera\r\n{gigante}\r\nultima")).is_ok());
        let r = analizar(&ruta, 40, 5, 4096, false);
        assert!(r.is_ok());
        if let Ok(r) = &r {
            assert_eq!(r.lineas, 3);
            assert_eq!(r.linea_max, 20_000_000);
            assert_eq!(r.primeras.first().map(String::as_str), Some("primera"));
            assert!(r.primeras.iter().any(|l| l.len() < 4200 && l.contains("[truncada: 19995904 bytes]")), "{r:?}");
            assert_eq!(r.ultimas.last().map(String::as_str), Some("ultima"));
            assert!(r.ultimas.iter().any(|l| l.contains("[truncada: 19995904 bytes]")), "{r:?}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn primeras_de(r: &ResultadoLeer) -> &str { r.primeras.first().map(String::as_str).unwrap_or("") }
}
