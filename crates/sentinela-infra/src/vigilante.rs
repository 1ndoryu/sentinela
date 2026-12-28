/*! `sentinela vigilar`: recrea las sesiones `tmux` caídas de los proyectos supervisados.

[por que no sabe arrancar proyectos] Repite lo que `Arranque up` grabó en
`~/.local/share/taller/supervisar/<sesion>.sh`. Duplicar aquí la lógica de arranque sería una vía
paralela al wrapper, sin `cm-heavy`, sin el target del taller y sin las protecciones de `cm-sweep`
(AGENTS §2). Este módulo solo mira si falta la sesión y la vuelve a crear igual.

[por que no se usa `source` ni `eval`] Un archivo que se lee con `source` es código ejecutándose con
los permisos de `dev`. Aquí se leen cinco líneas `CLAVE='base64'` con una lista blanca de claves y
solo se decodifica base64; cualquier otra cosa se ignora y se anota.

[por que un registro a medias no se adivina] Sin sesión, directorio o argumento no hay forma de
recrear la sesión sin inventar. Se avisa, se deja quieto y se reintenta: el directorio puede faltar
porque Mutagen todavía no ha llegado. */

use std::path::{Path, PathBuf};

/// Lo que `Arranque up` dejó grabado para una sesión.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Registro {
    pub archivo: PathBuf,
    pub sesion: String,
    pub dir: String,
    pub argumento: String,
    pub proyecto: String,
    pub puerto: String,
}

/// Claves del registro; cualquier otra línea se ignora.
const CLAVES: [&str; 5] = ["SESION", "DIR", "ARGUMENTO", "PROYECTO", "PUERTO"];

impl Registro {
    /// Lee un registro. `None` si falta la sesión, el directorio o el argumento.
    pub fn leer(archivo: &Path) -> Option<Self> {
        let texto = std::fs::read_to_string(archivo).ok()?;
        // `Option<String>` por clave; un valor que no es base64 puro se descarta.
        let mut valores: std::collections::HashMap<&str, String> = std::collections::HashMap::new();
        for linea in texto.lines() {
            let linea = linea.trim();
            let Some((clave, resto)) = linea.split_once('=') else { continue };
            let Some(clave) = CLAVES.iter().find(|c| **c == clave) else { continue };
            let Some(valor) = resto.strip_prefix('\'').and_then(|r| r.strip_suffix('\'')) else { continue };
            // Lista blanca del alfabeto base64: ni comillas, ni `$`, ni saltos de línea.
            if valor.is_empty() || !valor.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/' || b == b'=') {
                continue;
            }
            if let Some(decodificado) = base64(valor) { valores.insert(clave, decodificado); }
        }
        let campo = |c: &str| valores.get(c).cloned().unwrap_or_default();
        let sesion = campo("SESION");
        let dir = campo("DIR");
        let argumento = campo("ARGUMENTO");
        if sesion.is_empty() || dir.is_empty() || argumento.is_empty() { return None; }
        Some(Self { archivo: archivo.to_path_buf(), sesion, dir, argumento,
                    proyecto: campo("PROYECTO"), puerto: campo("PUERTO") })
    }
}

/// SG-65 Fase 5: una sesion `--dev` no permanente se apaga tras inactividad configurable
/// (SENTINELA_DEV_IDLE_H, 6 h). Las registradas en `supervisar/` son permanentes: ni se miran.
pub fn dev_ociosa(sesion: &str, actividad: u64, ahora: u64, umbral_h: u64, comando: &str, registrada: bool) -> bool {
    if registrada || actividad == 0 || !sesion.starts_with("dev-") { return false; }
    let es_dev = ["vite", "npm run dev", "pnpm dev", "bun run dev", "yarn dev"].iter().any(|m| comando.contains(m));
    es_dev && ahora.saturating_sub(actividad) > umbral_h.saturating_mul(3600)
}

/// Estado de una pasada del vigilante.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Pasada {
    pub recreadas: usize,
    pub ilegibles: usize,
    pub sin_directorio: usize,
    pub fallidas: usize,
    pub vivas: usize,
    pub apagadas_ociosas: usize,
}

/// Una pasada: recorre los registros y recrea lo que falte.
pub fn pasada(dir_registros: &Path, log: &mut dyn FnMut(&str)) -> Pasada {
    let mut estado = Pasada::default();
    let Ok(entradas) = std::fs::read_dir(dir_registros) else {
        log(&format!("no se puede leer {}; nada que vigilar", dir_registros.display()));
        return estado;
    };
    let mut registros: Vec<PathBuf> = entradas.flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("sh"))
        .collect();
    registros.sort();
    for archivo in registros {
        let Some(registro) = Registro::leer(&archivo) else {
            // Un registro a medias se avisa y se deja quieto: adivinar es arrancar otra cosa.
            estado.ilegibles += 1;
            log(&format!("registro ilegible, se ignora: {}", archivo.display()));
            continue;
        };
        if sesion_viva(&registro.sesion) { estado.vivas += 1; continue; }
        // El directorio puede faltar hasta que llegue el sync: se reintenta en la siguiente pasada
        // en vez de crear una sesión que moriría al instante.
        if !Path::new(&registro.dir).is_dir() {
            estado.sin_directorio += 1;
            log(&format!("{} (puerto {}): falta el directorio {}; se reintenta",
                registro.proyecto, registro.puerto, registro.dir));
            continue;
        }
        match recrear(&registro) {
            Ok(()) => {
                estado.recreadas += 1;
                log(&format!("{} (puerto {}): sesión {} recreada", registro.proyecto, registro.puerto, registro.sesion));
            }
            Err(e) => {
                estado.fallidas += 1;
                log(&format!("{} (puerto {}): no se pudo recrear {}: {e}",
                    registro.proyecto, registro.puerto, registro.sesion));
            }
        }
    }
    estado.apagadas_ociosas = apagar_dev_ociosas(dir_registros, log);
    estado
}

/// Corre el vigilante con la rotación del log (10 MB, una copia).
pub fn ejecutar() -> i32 {
    let casa = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/home/dev"));
    // SG-71 REV-12: el taller puede mover los registros con `SENTINELA_DIR_SUPERVISAR` (derivado de `dir_remoto`); sin él, la ruta de siempre.
    let registros = std::env::var_os("SENTINELA_DIR_SUPERVISAR").map(PathBuf::from).unwrap_or_else(|| casa.join(".local/share/taller/supervisar"));
    if std::fs::create_dir_all(&registros).is_err() { return 1; }
    let log = casa.join("taller/_logs/taller-vigilante.log");
    if let Some(padre) = log.parent() { let _ = std::fs::create_dir_all(padre); } // el log del vigilante es best-effort: si no hay carpeta, se pierde la línea
    rotar(&log, 10 * 1024 * 1024);
    let mut anotar = |mensaje: &str| {
        use std::io::Write;
        println!("{mensaje}");
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&log) {
            let _ = writeln!(f, "[{}] {mensaje}", crate::ahora()); // el log del vigilante es best-effort: un fallo de escritura no lo detiene
        }
    };
    let pasada = pasada(&registros, &mut anotar);
    if pasada.recreadas + pasada.fallidas + pasada.ilegibles + pasada.apagadas_ociosas > 0 {
        anotar(&format!(
            "pasada: {} recreadas, {} vivas, {} sin directorio, {} ilegibles, {} fallidas",
            pasada.recreadas, pasada.vivas, pasada.sin_directorio, pasada.ilegibles, pasada.fallidas,
        ));
    }
    crate::colab_vigia::vigilar(&casa, &mut anotar);
    0
}

/// Apaga las sesiones `--dev` ociosas no registradas. Devuelve cuantas cerro.
fn apagar_dev_ociosas(dir_registros: &Path, log: &mut dyn FnMut(&str)) -> usize {
    let registradas: std::collections::HashSet<String> = std::fs::read_dir(dir_registros)
        .map(|e| e.flatten().filter_map(|en| en.file_name().to_str().map(str::to_owned))
            .filter_map(|n| n.strip_suffix(".sh").map(str::to_owned)).collect())
        .unwrap_or_default();
    let salida = std::process::Command::new("tmux")
        .args(["list-sessions", "-F", "#{session_name}\t#{session_activity}"])
        .output();
    let Ok(salida) = salida else { return 0 };
    if !salida.status.success() { return 0; }
    let texto = String::from_utf8_lossy(&salida.stdout);
    let ahora = crate::ahora();
    let umbral_h: u64 = std::env::var("SENTINELA_DEV_IDLE_H").ok().and_then(|v| v.parse().ok()).unwrap_or(6);
    let mut cerradas = 0;
    for linea in texto.lines() {
        let mut p = linea.split('\t');
        let (Some(sesion), Some(act)) = (p.next(), p.next()) else { continue };
        let Ok(act) = act.trim().parse::<u64>() else { continue };
        let cmd = std::process::Command::new("tmux")
            .args(["display-message", "-p", "-t", sesion, "#{pane_start_command}"])
            .output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        if !dev_ociosa(sesion.trim(), act, ahora, umbral_h, &cmd, registradas.contains(sesion.trim())) { continue; }
        let r = std::process::Command::new("tmux").args(["kill-session", "-t", sesion.trim()]).status();
        if r.is_ok_and(|s| s.success()) {
            cerradas += 1;
            log(&format!("{}: sesion --dev ociosa apagada (sin actividad >{umbral_h} h, no permanente)", sesion.trim()));
        }
    }
    cerradas
}

fn rotar(log: &Path, limite: u64) {
    if std::fs::metadata(log).is_ok_and(|m| m.len() > limite) {
        let _ = std::fs::rename(log, log.with_extension("log.1")); // rotación best-effort: si falla, el log sigue creciendo hasta la próxima
    }
}

fn sesion_viva(sesion: &str) -> bool {
    std::process::Command::new("tmux").args(["has-session", "-t", sesion]).output().is_ok_and(|s| s.status.success())
}

/// Crea la sesión con el argumento grabado.
///
/// [por que `new-session` con `-d` y el argumento como un solo elemento] `tmux` lo pasa a `sh -c`
/// dentro de la sesión: es exactamente lo que hacía el script y es lo que `Arranque up` grabó. Se
/// pasa como un argumento de `Command`, sin pasar por un shell intermedio.
fn recrear(registro: &Registro) -> std::io::Result<()> {
    let salida = std::process::Command::new("tmux")
        .args(["new-session", "-d", "-s", &registro.sesion, "-c", &registro.dir, &registro.argumento])
        .output()?;
    if salida.status.success() { Ok(()) }
    else { Err(std::io::Error::other(String::from_utf8_lossy(&salida.stderr).trim().to_owned())) }
}

/// Base64 estándar. `None` si la longitud no es múltiplo de 4 o hay un carácter fuera del alfabeto.
pub fn base64(texto: &str) -> Option<String> {
    const ALFABETO: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes: Vec<u8> = texto.bytes().filter(|b| *b != b'\n' && *b != b'\r').collect();
    if !bytes.len().is_multiple_of(4) { return None; }
    let mut salida = Vec::with_capacity(bytes.len() / 4 * 3);
    for bloque in bytes.chunks(4) {
        let mut valores = [0u8; 4];
        let mut relleno = 0;
        for (i, b) in bloque.iter().enumerate() {
            if *b == b'=' {
                // El relleno solo vale al final del bloque y de la cadena.
                if i < 2 { return None; }
                relleno += 1;
                valores[i] = 0;
                continue;
            }
            if relleno > 0 { return None; }
            valores[i] = ALFABETO.iter().position(|c| c == b)? as u8;
        }
        let n = (u32::from(valores[0]) << 18) | (u32::from(valores[1]) << 12)
            | (u32::from(valores[2]) << 6) | u32::from(valores[3]);
        salida.push((n >> 16) as u8);
        if relleno < 2 { salida.push((n >> 8) as u8); }
        if relleno < 1 { salida.push(n as u8); }
    }
    String::from_utf8(salida).ok()
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// Escribe un registro temporal y lo devuelve.
    fn registro_temporal(nombre: &str, contenido: &str) -> PathBuf {
        // `create_dir_all` con el mismo nombre reutiliza la carpeta: se vacía para no arrastrar
        // registros de una corrida anterior.
        let dir = std::env::temp_dir().join(format!("sentinela-vigilante-{nombre}"));
        let _ = std::fs::create_dir_all(&dir);
        let ruta = dir.join("sesion.sh");
        let _ = std::fs::write(&ruta, contenido);
        ruta
    }

    #[test]
    fn sg65_dev_ociosa_respeta_permanentes_y_actividad() {
        let ahora = 1_000_000;
        assert!(super::dev_ociosa("dev-x", 100, ahora, 6, "vite", false));
        assert!(!super::dev_ociosa("dev-x", 100, ahora, 6, "vite", true), "permanente registrada");
        assert!(!super::dev_ociosa("dev-x", 999_999, ahora, 6, "vite", false), "con actividad reciente");
        assert!(!super::dev_ociosa("dev-x", 100, ahora, 6, "sleep 5", false), "no es --dev");
        assert!(!super::dev_ociosa("otra", 100, ahora, 6, "vite", false));
    }

    #[test]
    fn base64_decodifica_lo_que_graba_arranque() {
        // `echo -n dev-rest | base64` es lo que deja `Arranque up` en el registro.
        assert_eq!(base64("ZGV2LXJlc3Q=").as_deref(), Some("dev-rest"));
        assert_eq!(base64("L2hvbWUvZGV2L3RhbGxlci9yZXN0").as_deref(), Some("/home/dev/taller/rest"));
        assert_eq!(base64("").as_deref(), Some(""));
        // Longitud inválida y carácter fuera del alfabeto: `None`, no basura.
        assert_eq!(base64("abc"), None);
        assert_eq!(base64("ab$d"), None);
    }

    #[test]
    fn un_registro_completo_se_lee() {
        let ruta = registro_temporal("completo", concat!(
            "SESION='ZGV2LXJlc3Q='\n",
            "DIR='L2hvbWUvZGV2L3RhbGxlci9yZXN0'\n",
            "ARGUMENTO='YmFzaCAtbGMgIm5wbSBydW4gZGV2Ig=='\n",
            "PROYECTO='cmVzdA=='\n",
            "PUERTO='MzEwNQ=='\n",
        ));
        let registro = Registro::leer(&ruta);
        assert!(registro.is_some(), "un registro completo debe leerse");
        let registro = registro.unwrap_or_else(|| Registro { archivo: ruta.clone(), sesion: String::new(),
            dir: String::new(), argumento: String::new(), proyecto: String::new(), puerto: String::new() });
        assert_eq!(registro.sesion, "dev-rest");
        assert_eq!(registro.proyecto, "rest");
    }

    #[test]
    fn una_linea_que_no_es_base64_se_ignora() {
        // Si la sesión no se decodifica, el registro está a medias: `None`, nunca un `source`.
        let ruta = registro_temporal("inyectado", concat!(
            "SESION='$(rm -rf /)'\n",
            "DIR='L2hvbWUvZGV2'\n",
            "ARGUMENTO='ZWNobyBoaQ=='\n",
        ));
        assert!(Registro::leer(&ruta).is_none());
    }
}
