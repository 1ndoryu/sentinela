/*! Réplica laptop → taller por Mutagen, antes de cualquier orden remota.

[por que aquí y no en un script aparte] `Arranque`/`rcargo.mjs` son la única vía del taller
(AGENTS §2): un `sentinela cargo` que sincronizara por su cuenta sería una segunda vía con sus
propios patrones ignorados y su propio `flush`, y la réplica se escribiría a dos velocidades. Este
módulo es el puerto Rust de `asegurarSesion`, con la misma decisión: si la sesión ignora otros
patrones que los declarados, se recrea.

[por que se compara el conjunto de ignores] Mutagen no promete conservar el orden de los
`--ignore`, y una sesión creada antes de añadir un patrón seguiría enviando lo que ya no debe
viajar (`.env`, `target`, datos locales). Comparar la lista tal cual la devuelve el CLI daría
falsos desalineados en cada arranque.

[por que la réplica va en un solo sentido] El taller nunca escribe de vuelta: lo que se compila allí
se copia por `scp`, no por sync. Un modo bidireccional convertiría cualquier artefacto de build en
un cambio del portátil. */

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::cita::cita;
use crate::config::Ajustes;
use crate::transporte;

/// Espera máxima del `flush`. Un flush sano tarda segundos; cinco minutos cubren un árbol grande
/// sin dejar el gate colgado para siempre.
const ESPERA_FLUSH: Duration = Duration::from_secs(300);

/// Una sesión de Mutagen tal como la ve el CLI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sesion {
    pub nombre: String,
    pub ignores: Vec<String>,
}

/// Una sesión de Mutagen detenida porque su raíz local ya no existe (basura demostrable).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SesionDetenida {
    pub nombre: String,
    pub ruta: String,
}

/// Sesiones `halted-on-root-deletion` de `mutagen sync list --template '{{json .}}'`.
pub fn sesiones_detenidas_de_salida(salida: &str) -> Vec<SesionDetenida> {
    let Ok(valor) = serde_json::from_str::<serde_json::Value>(salida) else { return Vec::new(); };
    let Some(sesiones) = valor.as_array() else { return Vec::new(); };
    sesiones.iter().filter_map(|s| {
        if s.get("status").and_then(serde_json::Value::as_str) != Some("halted-on-root-deletion") { return None; }
        let nombre = s.get("name").and_then(serde_json::Value::as_str)?.to_owned();
        let ruta = s.get("alpha").and_then(|a| a.get("path")).and_then(serde_json::Value::as_str).unwrap_or("").to_owned();
        Some(SesionDetenida { nombre, ruta })
    }).collect()
}

/// Nombre de sesión válido para Mutagen: `[A-Za-z0-9._-]`, un `-` por cada tramo inválido.
///
/// [por que] Mutagen rechaza nombres con espacio («invalid name character at index 15: ' '») y los
/// ids del taller los llevan (`PROYECTO TASKS`). Misma regla que `slugSesion` de
/// `sesion-sync.mjs`; si una cambia, cambia la otra o las sesiones se duplican.
pub fn slug(valor: &str) -> String {
    let mut salida = String::with_capacity(valor.len());
    let mut en_tramo = false;
    for c in valor.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
            salida.push(c);
            en_tramo = false;
        } else if !en_tramo {
            salida.push('-');
            en_tramo = true;
        }
    }
    salida
}

/// Nombre de la sesión de un proyecto: `taller-<slug>`.
pub fn nombre_sesion(proyecto: &str) -> String {
    format!("taller-{}", slug(proyecto))
}

/// Argumentos de `mutagen sync create` para la réplica de un proyecto.
///
/// El destino remoto lleva el nombre del proyecto **sin** slug: es la carpeta real en `~/taller`,
/// y quien compila allí espera `~/taller/MN-Inmobiliaria`, no `~/taller/mn-inmobiliaria`.
pub fn args_crear(proyecto: &str, ruta_local: &Path, ignores: &[String], ajustes: &Ajustes) -> Vec<String> {
    let destino = format!("{}:{}/{}", ajustes.host, ajustes.dir_remoto.trim_end_matches('/'), proyecto);
    let mut args = vec!["sync".into(), "create".into(), "--name".into(), nombre_sesion(proyecto)];
    for patron in ignores {
        args.push("--ignore".into());
        args.push(patron.clone());
    }
    // `canonicalize()` en Windows deja `\\?\` y Mutagen rechaza ese origen; se limpia en el borde.
    args.push(crate::contexto::sin_prefijo_verbatim(ruta_local.to_path_buf()).display().to_string());
    args.push(destino);
    args
}

/// Interpreta `mutagen sync list --template '{{json .}}'`: la primera sesión y sus rutas ignoradas.
///
/// `None` si la salida no es legible. Un fallo de lectura no autoriza a recrear nada: recrear una
/// sesión sana porque su JSON cambió de forma borra la réplica y la rehace entera.
pub fn ignores_de_salida(salida: &str) -> Option<Vec<String>> {
    let valor: serde_json::Value = serde_json::from_str(salida).ok()?;
    let sesion = valor.as_array()?.first()?;
    let rutas = sesion.get("ignore")?.get("paths")?.as_array()?;
    rutas.iter().map(|v| v.as_str().map(str::to_owned)).collect()
}

/// ¿La sesión ignora exactamente los patrones declarados? Se compara como conjunto.
pub fn ignores_al_dia(esperados: &[String], vivos: &[String]) -> bool {
    esperados.len() == vivos.len() && esperados.iter().all(|p| vivos.contains(p))
}

/// Huella de la config y de los ignores declarados: si no cambió, la sesión sigue al día
/// y basta un `flush` (Fase 2: se evita el `sync list` en cada comando).
fn huella_config(ruta: &Path, ignores: &[String]) -> Option<String> {
    let meta = std::fs::metadata(ruta).ok()?;
    let mtime = meta.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    Some(format!("{mtime}:{}:{}", meta.len(), ignores.join("\u{1f}")))
}

fn ruta_marcador(casa: &Path, proyecto: &str) -> PathBuf {
    let base = casa.join(".local").join("share").join("sentinela").join("mutagen-ok");
    let base = base.canonicalize().unwrap_or_else(|_| base.to_path_buf());
    base.join(format!("{}.txt", slug(proyecto)))
}

fn casa_local() -> PathBuf {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))
        .map_or_else(|| PathBuf::from("."), PathBuf::from)
}

fn marcador_al_dia_en(ruta_marcador: &Path, huella: &str) -> bool {
    std::fs::read_to_string(ruta_marcador).is_ok_and(|h| h.trim() == huella)
}

fn guardar_marcador_en(ruta_marcador: &Path, huella: &str) {
    if let Some(padre) = ruta_marcador.parent() {
        // El marcador es una caché: si no se puede crear la carpeta, se reintenta en la próxima corrida.
        let _ = std::fs::create_dir_all(padre);
    }
    // El marcador es una caché: un fallo de escritura no debe tumbar la sincronización.
    let _ = std::fs::write(ruta_marcador, huella);
}

/// Deja la sesión viva y sincronizada. `Ok(true)` si hubo que crearla o recrearla.
pub fn asegurar(mutagen: &str, proyecto: &str, ruta_local: &Path, ignores: &[String], ajustes: &Ajustes) -> anyhow::Result<bool> {
    // SG-1: Mutagen vive en el portatil; dentro del taller la replica ya es el arbol local
    // y no hay binario que invocar (la ruta de config es la del portatil: os error 2).
    if cfg!(not(target_os = "windows")) { return Ok(false); }
    let sesion = nombre_sesion(proyecto);
    // Atajo Fase 2: config e ignores sin cambios desde la última vez -> directo a `flush`.
    // Si el `flush` falla, se sigue el flujo completo de abajo (list y recreación si hace falta).
    let huella = huella_config(&crate::config::ruta_config(), ignores);
    if let Some(h) = &huella {
        let marca = ruta_marcador(&casa_local(), proyecto);
        if marcador_al_dia_en(&marca, h) {
            let flush = correr_con_espera(mutagen, &["sync", "flush", &sesion], ESPERA_FLUSH)?;
            if flush.codigo == 0 { return Ok(false); }
        }
    }
    let listado = correr(mutagen, &["sync", "list", "--template", "{{json .}}", &sesion])?;
    let vivos = if listado.codigo == 0 { ignores_de_salida(&listado.stdout) } else { None };
    let desalineada = vivos.as_ref().is_some_and(|v| !ignores_al_dia(ignores, v));
    if desalineada {
        let _ = correr(mutagen, &["sync", "terminate", &sesion])?;
    }
    let mut creada = false;
    if listado.codigo != 0 || desalineada {
        // El directorio remoto tiene que existir antes de que Mutagen cree la sesión: si no, el CLI
        // falla y la sesión queda a medias.
        let dir = format!("{}/{}", ajustes.dir_remoto.trim_end_matches('/'), proyecto);
        let orden = format!("mkdir -p {}", cita(&dir));
        let salida = transporte::correr(&ajustes.host, &orden, &[], ajustes)?;
        if salida.codigo != 0 {
            anyhow::bail!("no se pudo crear {dir} en {}: {}", ajustes.host, salida.stderr.trim());
        }
        let args = args_crear(proyecto, ruta_local, ignores, ajustes);
        let creado = correr_largo(mutagen, &args)?;
        if creado.codigo != 0 {
            anyhow::bail!("mutagen no creó la sesión {sesion}: {}", creado.stderr.trim());
        }
        creada = true;
    }
    let flush = correr_con_espera(mutagen, &["sync", "flush", &sesion], ESPERA_FLUSH)?;
    if flush.codigo != 0 {
        anyhow::bail!("mutagen no pudo sincronizar {sesion}: {}", flush.stderr.trim());
    }
    if let Some(h) = &huella { guardar_marcador_en(&ruta_marcador(&casa_local(), proyecto), h); }
    Ok(creada)
}

/// Ruta del binario de Mutagen: en el portátil vive fuera del `PATH` del usuario.
///
/// [por que no basta `"mutagen"`] El instalador de Windows deja el CLI en
/// `%USERPROFILE%\bin\mutagen\mutagen.exe` y un proceso lanzado desde Git Bash no lo encuentra;
/// el daemon sí existe, así que el fallo se ve como «program not found» con la réplica viva.
pub fn binario() -> String {
    if let Some(ruta) = std::env::var_os("MUTAGEN") { return ruta.to_string_lossy().into_owned(); }
    if cfg!(windows) {
        let casa = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"));
        if let Some(casa) = casa {
            let ruta = std::path::PathBuf::from(casa).join("bin").join("mutagen").join("mutagen.exe");
            if ruta.is_file() { return ruta.to_string_lossy().into_owned(); }
        }
    }
    "mutagen".to_owned()
}

/// Flush de una sesión ya creada, sin rehacer ignores (`sentinela run`).
///
/// Devuelve `false` si la sesión no existe: sin réplica no hay nada que subir, y `run` sigue —
/// el comando pesado puede no necesitar el árbol sincronizado.
pub fn flush(mutagen: &str, proyecto: &str) -> anyhow::Result<bool> {
    let sesion = nombre_sesion(proyecto);
    if correr(mutagen, &["sync", "list", &sesion])?.codigo != 0 { return Ok(false); }
    let r = correr_con_espera(mutagen, &["sync", "flush", &sesion], ESPERA_FLUSH)?;
    if r.codigo != 0 {
        anyhow::bail!("mutagen no pudo sincronizar {sesion}: {}", r.stderr.trim());
    }
    Ok(true)
}

/// Corre Mutagen sin espera propia (el `flush` ya trae la suya).
fn correr(mutagen: &str, args: &[&str]) -> anyhow::Result<transporte::Salida> {
    correr_con_espera(mutagen, args, Duration::ZERO)
}

fn correr_largo(mutagen: &str, args: &[String]) -> anyhow::Result<transporte::Salida> {
    let prestados: Vec<&str> = args.iter().map(String::as_str).collect();
    correr_con_espera(mutagen, &prestados, Duration::ZERO)
}

fn correr_con_espera(programa: &str, args: &[&str], espera: Duration) -> anyhow::Result<transporte::Salida> {
    let hijo = Command::new(programa)
        .args(args)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .map_err(|e| anyhow::anyhow!("no se pudo ejecutar {programa}: {e}"))?;
    // [por que un hilo] `wait_with_output` no tiene plazo: un flush atascado por una réplica enorme
    // dejaría el gate esperando sin límite. Aquí se espera con tope y, si vence, se mata.
    let salida = if espera.is_zero() {
        hijo.wait_with_output()
    } else {
        let (tx, rx) = std::sync::mpsc::channel();
        let id = hijo.id();
        std::thread::spawn(move || { let _ = tx.send(hijo.wait_with_output()); });
        match rx.recv_timeout(espera) {
            Ok(r) => r,
            Err(_) => {
                let _ = matar(id);
                anyhow::bail!("{programa} no terminó en {} s", espera.as_secs());
            }
        }
    };
    let salida = salida.map_err(|e| anyhow::anyhow!("{programa} terminó mal: {e}"))?;
    Ok(transporte::Salida {
        codigo: salida.status.code().unwrap_or(1),
        stdout: String::from_utf8_lossy(&salida.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&salida.stderr).into_owned(),
    })
}

/// Mata un hijo por PID. Nunca se usa `pkill`: mataría también lo de otros agentes.
#[cfg(windows)]
fn matar(pid: u32) -> std::io::Result<()> {
    Command::new("taskkill.exe").args(["/F", "/T", "/PID", &pid.to_string()])
        .stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null())
        .status().map(|_| ())
}

#[cfg(not(windows))]
fn matar(pid: u32) -> std::io::Result<()> {
    Command::new("kill").args(["-TERM", &pid.to_string()]).status().map(|_| ())
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_slug_deja_pasar_lo_valido_y_cambia_lo_demas() {
        assert_eq!(slug("MN-Inmobiliaria"), "MN-Inmobiliaria");
        assert_eq!(slug("PROYECTO TASKS"), "PROYECTO-TASKS");
        assert_eq!(slug("a  b"), "a-b");
        assert_eq!(slug("ñandú"), "-and-");
        assert_eq!(nombre_sesion("PROYECTO TASKS"), "taller-PROYECTO-TASKS");
    }

    #[test]
    fn los_ignores_se_comparan_como_conjunto() {
        let declarados = vec!["target".to_owned(), ".env*".to_owned()];
        assert!(ignores_al_dia(&declarados, &[".env*".to_owned(), "target".to_owned()]));
        assert!(!ignores_al_dia(&declarados, &["target".to_owned()]));
        assert!(!ignores_al_dia(&declarados, &["target".to_owned(), "data".to_owned()]));
    }

    #[test]
    fn la_salida_ilegible_no_autoriza_a_recrear() {
        assert!(ignores_de_salida("no es json").is_none());
        assert!(ignores_de_salida("[]").is_none());
        assert_eq!(
            ignores_de_salida(r#"[{"ignore":{"paths":["target",".env*"]}}]"#),
            Some(vec!["target".to_owned(), ".env*".to_owned()]),
        );
    }

    #[test]
    fn sg186_detecta_sesiones_detenidas_por_raiz_borrada() {
        let json = r#"[{"name":"taller-ok","status":"watching","alpha":{"path":"C:\\area"}},{"name":"taller-vieja","status":"halted-on-root-deletion","alpha":{"path":"C:\\tmp\\vieja"}}]"#;
        let detenidas = sesiones_detenidas_de_salida(json);
        assert_eq!(detenidas.len(), 1);
        assert_eq!(detenidas[0].nombre, "taller-vieja");
        assert_eq!(detenidas[0].ruta, "C:\\tmp\\vieja");
        assert!(sesiones_detenidas_de_salida("no es json").is_empty());
        assert!(sesiones_detenidas_de_salida("[]").is_empty());
    }

    #[test]
    fn el_marcador_de_ignores_se_escribe_y_se_lee() {
        let dir = std::env::temp_dir().join(format!("sentinela-mutagen-ok-{}", std::process::id()));
        let marca = ruta_marcador(&dir, "PROYECTO TASKS");
        assert!(!marcador_al_dia_en(&marca, "1:2:x"));
        guardar_marcador_en(&marca, "1:2:x");
        assert!(marcador_al_dia_en(&marca, "1:2:x"));
        assert!(!marcador_al_dia_en(&marca, "1:2:y"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn el_destino_remoto_conserva_el_nombre_real() {
        let a = Ajustes {
            lugar: "taller".into(), host: "dev66".into(), modo: "cohospedado".into(), dir_remoto: "/home/dev/taller".into(),
            target_base: "/var/tmp/glory-target".into(), lock: "cm-heavy".into(),
        };
        let args = args_crear("PROYECTO TASKS", Path::new("C:/area/PROYECTO TASKS"), &["target".into()], &a);
        assert_eq!(args[args.len() - 1], "dev66:/home/dev/taller/PROYECTO TASKS");
        assert!(args.contains(&"taller-PROYECTO-TASKS".to_owned()));
        assert!(args.windows(2).any(|p| p == ["--ignore", "target"]));
    }

    #[test]
    fn el_origen_no_lleva_prefijo_verbatim() {
        let a = Ajustes {
            lugar: "taller".into(), host: "dev66".into(), modo: "cohospedado".into(), dir_remoto: "/home/dev/taller".into(),
            target_base: "/var/tmp/glory-target".into(), lock: "cm-heavy".into(),
        };
        let args = args_crear("demo", Path::new(r"\\?\C:\area\demo"), &[], &a);
        assert_eq!(args[args.len() - 2], r"C:\area\demo");
        assert!(args.iter().all(|x| !x.contains(r"\\?\")));
    }
}
