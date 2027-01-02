//! Resolución de path-deps hermanas (`../<hermana>`) para empaquetar en overflow (E0).
//!
//! SG-202 P1: un worktree fuera del área (p. ej. `C:/tmp/.../granulador-vst`) no tiene a sus
//! hermanas en `raiz.parent()`; se buscan también en el área, donde viven los proyectos
//! registrados (`plugin-base` junto a `granulador-vst`).
//! V202: también vive aquí el empaque (`empaquetar`) y el reintento de `tar` cuando una entrada
//! no existe (bsdtar en Windows aborta el directorio entero ante una unión o enlace colgante).

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::contexto::Contexto;

use super::estado::sanitiza_segmento;
use super::exclusiones_de;

/// Hermana declarada por ruta: nombre de carpeta y carpeta desde la que se empaqueta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Hermana {
    pub nombre: String,
    pub padre: PathBuf,
}

fn manifiestos(raiz: &Path) -> Vec<(Vec<String>, String)> {
    let mut v: Vec<(Vec<String>, String)> = vec![(Vec::new(),
        std::fs::read_to_string(raiz.join("Cargo.toml")).unwrap_or_default())];
    // `crates/*` (workspaces del taller) y `*/` (miembros como `plugin/` o `wasm/`).
    let crates = raiz.join("crates");
    for (base, prefijo) in [(crates, vec!["crates".to_owned()]), (raiz.to_path_buf(), Vec::new())] {
        let Ok(le) = std::fs::read_dir(&base) else { continue };
        for e in le.flatten() {
            if !e.path().is_dir() { continue; }
            let nom = e.file_name().to_string_lossy().into_owned();
            let txt = std::fs::read_to_string(e.path().join("Cargo.toml")).unwrap_or_default();
            if txt.is_empty() { continue; }
            let mut dir = prefijo.clone();
            dir.push(nom);
            v.push((dir, txt));
        }
    }
    v
}

/// Ruta normalizada de un path-dep como pila de componentes desde la raiz (`..` si sale).
pub(super) fn normaliza(dir_rel: &[String], ruta: &str) -> Vec<String> {
    let mut pila: Vec<String> = dir_rel.to_vec();
    for seg in ruta.split('/') {
        match seg {
            "" | "." => {}
            ".." => { if pila.last().is_some_and(|u| u != "..") { pila.pop(); } else { pila.push("..".to_owned()); } }
            s => pila.push(s.to_owned()),
        }
    }
    pila
}

/// Hermanas declaradas por ruta (un nivel sobre la raíz): primero junto al proyecto
/// (`raiz.parent()`), y si no está ahí, en el área (worktrees fuera del área).
pub(super) fn hermanas_con_origen(raiz: &Path, area: Option<&Path>) -> Vec<Hermana> {
    let padre = raiz.parent();
    let padre_real = padre.and_then(|p| p.canonicalize().ok());
    let area_real = area.and_then(|a| a.canonicalize().ok());
    let mut salida: Vec<Hermana> = Vec::new();
    for (dir_rel, txt) in manifiestos(raiz) {
        for linea in txt.lines().filter(|l| l.contains("path")) {
            let Some(ruta) = linea.split('"').nth(1) else { continue };
            let pila = normaliza(&dir_rel, ruta);
            if pila.len() < 2 || pila[0] != ".." || pila[1] == ".." { continue; }
            let nombre = &pila[1];
            if salida.iter().any(|h| &h.nombre == nombre) { continue; }
            let junto = padre_real.as_ref().is_some_and(|pr| pr.join(nombre).canonicalize().is_ok_and(|c| c.starts_with(pr)));
            if junto {
                if let Some(p) = padre { salida.push(Hermana { nombre: nombre.clone(), padre: p.to_path_buf() }); }
                continue;
            }
            let en_area = area_real.as_ref().is_some_and(|ar| ar.join(nombre).canonicalize().is_ok_and(|c| c.starts_with(ar)));
            if en_area {
                if let Some(a) = area { salida.push(Hermana { nombre: nombre.clone(), padre: a.to_path_buf() }); }
            }
        }
    }
    salida
}

/// Nombres de carpetas hermanas (un nivel sobre la raiz) a empaquetar con el proyecto (E0).
pub(super) fn hermanas_de(raiz: &Path, area: Option<&Path>) -> Vec<String> {
    hermanas_con_origen(raiz, area).into_iter().map(|h| h.nombre).collect()
}

/// Argumentos de `tar` para el proyecto y sus hermanas: cada hermana se empaqueta desde su
/// propia carpeta (`-C`), así una hermana del área entra aunque el worktree esté fuera (SG-202 P1).
pub(super) fn argumentos_tar(destino: &Path, dir_proy: &str, padre: &Path, hermanas: &[Hermana], exclusiones: &[String]) -> Vec<String> {
    let mut args: Vec<String> = vec!["-czf".to_owned(), destino.to_string_lossy().into_owned()];
    let mut tops = vec![dir_proy.to_owned()];
    tops.extend(hermanas.iter().map(|h| h.nombre.clone()));
    for p in exclusiones {
        if p.contains('/') { for top in &tops { args.push(format!("--exclude={top}/{p}")); } }
        args.push(format!("--exclude={p}"));
    }
    args.push("-C".to_owned());
    args.push(padre.to_string_lossy().into_owned());
    args.push(dir_proy.to_owned());
    for h in hermanas.iter().filter(|h| h.padre.as_path() == padre) { args.push(h.nombre.clone()); }
    for h in hermanas.iter().filter(|h| h.padre.as_path() != padre) {
        args.push("-C".to_owned());
        args.push(h.padre.to_string_lossy().into_owned());
        args.push(h.nombre.clone());
    }
    args
}

/// V202: rutas que `tar` no pudo leer por no existir (`Cannot stat: No such file or directory`),
/// tal como las imprime en stderr (`tar: <ruta>: ...` o `tar.exe: <ruta>: ...`). bsdtar (Windows)
/// aborta el resto del directorio ante una union o enlace colgante; el empaque las excluye y reintenta.
pub(super) fn rutas_cannot_stat(stderr: &str) -> Vec<String> {
    let mut rutas: Vec<String> = Vec::new();
    for linea in stderr.lines() {
        let Some((antes, despues)) = linea.split_once(": Cannot stat: ") else { continue };
        if !despues.trim_end().ends_with("No such file or directory") { continue; }
        let ruta = antes.split_once(": ").map_or(antes, |(_, r)| r).trim();
        if !ruta.is_empty() && !rutas.iter().any(|r| r == ruta) { rutas.push(ruta.to_owned()); }
    }
    rutas
}

/// V202: tope de reintentos de `empaquetar` excluyendo rutas que tar no puede leer.
const MAX_ROTAS_TAR: usize = 8;

/// V202: `tar` para empaquetar. En Windows el del sistema es bsdtar, que ante una union o enlace
/// colgante aborta el directorio entero («Cannot stat: No such file or directory») y deja el tar
/// incompleto, y su `--exclude` no lo salta; si Git trae su GNU tar se usa ese (con `--force-local`
/// porque el destino `C:\...` lleva dos puntos). En Linux/macOS, el `tar` del PATH.
fn tar_del_sistema() -> (String, bool) {
    if cfg!(windows) {
        for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            let Some(base) = std::env::var_os(var) else { continue };
            let mut p = PathBuf::from(base);
            if var == "LOCALAPPDATA" { p.push("Programs"); }
            let p = p.join("Git").join("usr").join("bin").join("tar.exe");
            if p.is_file() { return (p.to_string_lossy().into_owned(), true); }
        }
    }
    ("tar".to_owned(), false)
}

/// V202: corre `tar` con `args_de(&excl)`; si falla por rutas inexistentes (`Cannot stat: No
/// such file or directory`), las excluye y reintenta. `destino` se borra entre intentos (tar deja
/// un parcial). Con bsdtar (sin GNU tar) el reintento no salta el enlace colgante y se corta solo.
fn tar_con_reintentos(destino: &Path, excl: &mut Vec<String>, mut args_de: impl FnMut(&[String]) -> Vec<String>) -> anyhow::Result<()> {
    let (tar, gnu_win) = tar_del_sistema();
    let mut intento = 0usize;
    loop {
        let mut args = args_de(excl);
        if gnu_win { args.insert(0, "--force-local".to_owned()); }
        let out = Command::new(&tar).args(&args).output().map_err(|e| anyhow::anyhow!("no se pudo abrir tar: {e}"))?;
        if out.status.success() { return Ok(()); }
        let err = String::from_utf8_lossy(&out.stderr).into_owned();
        let nuevas: Vec<String> = rutas_cannot_stat(&err).into_iter().filter(|r| !excl.contains(r)).collect();
        let _ = std::fs::remove_file(destino); // tar dejo un archivo parcial: no debe quedar en tmp
        if nuevas.is_empty() || intento >= MAX_ROTAS_TAR { anyhow::bail!("tar del árbol salió {}: {}", out.status, err.trim()); }
        for r in &nuevas { eprintln!("sentinela: tar omite {r} (no existe o enlace roto); reintento del empaque"); }
        excl.extend(nuevas);
        intento += 1;
    }
}

/// SG-204: empaqueta el árbol de `raiz` (cargo y `run --colab` en caja comparten el tar).
/// V202: usa GNU tar si está y, si tar no puede leer una entrada, la excluye y reintenta.
pub(crate) fn empaquetar(ctx: &Contexto, id: &str, raiz: &Path, trabajador: &str) -> anyhow::Result<PathBuf> {
    let nombre = sanitiza_segmento(&format!("sentinela-overflow-{trabajador}-{id}.tar.gz"));
    let destino = ruta_tar_temporal(ctx, &nombre);
    let dir_proy = raiz.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| id.to_owned());
    let padre = raiz.parent().ok_or_else(|| anyhow::anyhow!("el proyecto no tiene carpeta padre"))?;
    let hermanas = hermanas_con_origen(raiz, Some(&ctx.area));
    let mut excl = exclusiones_de(ctx, id);
    tar_con_reintentos(&destino, &mut excl, |ex| argumentos_tar(&destino, &dir_proy, padre, &hermanas, ex))?;
    Ok(destino)
}

fn ruta_tar_temporal(ctx: &Contexto, nombre: &str) -> PathBuf {
    let limpio = sanitiza_segmento(nombre);
    if crate::ram::sesion_activa(&ctx.taller.local_ram) {
        let dir = PathBuf::from(&ctx.taller.local_ram.letra).join("tmp");
        let _ = std::fs::create_dir_all(&dir); // si falla, la ruta tmp bajo R: simplemente no existe todavia
        return crate::ruta::dentro(&dir, &limpio);
    }
    crate::ruta::dentro(&std::env::temp_dir(), &limpio)
}

/// Escapes de dos o mas niveles: el tar no los cubre (estructura inesperada) -> no desborda.
pub(super) fn hermanas_no_soportadas(raiz: &Path) -> bool {
    manifiestos(raiz).iter().any(|(dir_rel, txt)| {
        txt.lines().filter(|l| l.contains("path")).any(|l| {
            l.split('"').nth(1).is_some_and(|ruta| {
                let pila = normaliza(dir_rel, ruta);
                pila.len() >= 2 && pila[0] == ".." && pila[1] == ".."
            })
        })
    })
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn normaliza_hermanas_un_nivel_y_multiples() {
        assert_eq!(normaliza(&[], "../plugin-base"), vec!["..", "plugin-base"]);
        assert_eq!(normaliza(&["crates".into(), "x".into()], "../sentinela-core"), vec!["crates", "sentinela-core"]);
        assert_eq!(normaliza(&["crates".into(), "x".into()], "../../plugin-base"), vec!["plugin-base"]);
        assert_eq!(normaliza(&["crates".into(), "x".into()], "../../../plugin-base"), vec!["..", "plugin-base"]);
    }

    #[test]
    fn sg202_hermana_de_area_cuando_el_worktree_esta_fuera() {
        let base = std::env::temp_dir().join(format!("sentinela-hermanas-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let area = base.join("area");
        let tmp = base.join("tmp");
        let proj = tmp.join("proj");
        std::fs::create_dir_all(area.join("plugin-base")).ok();
        std::fs::create_dir_all(proj.join("plugin")).ok();
        std::fs::write(proj.join("Cargo.toml"), "[package]\nname = \"motor\"\n").ok();
        std::fs::write(proj.join("plugin").join("Cargo.toml"), "[package]\nname = \"plugin\"\n[dependencies]\nplugin-base = { path = \"../../plugin-base\" }\n").ok();
        // Sin área: el worktree fuera del área no ve a la hermana.
        assert!(hermanas_de(&proj, None).is_empty());
        // Con área: se resuelve desde el área y se empaqueta desde allí.
        let hs = hermanas_con_origen(&proj, Some(&area));
        assert_eq!(hs, vec![Hermana { nombre: "plugin-base".to_owned(), padre: area.clone() }]);
        assert_eq!(hermanas_de(&proj, Some(&area)), vec!["plugin-base".to_owned()]);
        // Junto al proyecto manda `raiz.parent()`.
        std::fs::create_dir_all(tmp.join("plugin-base")).ok();
        let junto = hermanas_con_origen(&proj, Some(&area));
        assert_eq!(junto, vec![Hermana { nombre: "plugin-base".to_owned(), padre: tmp.clone() }]);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn sg202_argumentos_tar_empaquetan_hermana_de_area() {
        let hermanas = vec![
            Hermana { nombre: "junto".to_owned(), padre: PathBuf::from("/tmp/padre") },
            Hermana { nombre: "plugin-base".to_owned(), padre: PathBuf::from("/area") },
        ];
        let args = argumentos_tar(Path::new("/tmp/x.tar.gz"), "proj", Path::new("/tmp/padre"), &hermanas, &["target".to_owned(), "config/settings.json".to_owned()]);
        assert_eq!(args[0], "-czf");
        assert_eq!(args[1], "/tmp/x.tar.gz");
        assert!(args.contains(&"--exclude=proj/config/settings.json".to_owned()), "{args:?}");
        assert!(args.contains(&"--exclude=junto/config/settings.json".to_owned()), "{args:?}");
        assert!(args.contains(&"--exclude=plugin-base/config/settings.json".to_owned()), "{args:?}");
        let i = args.iter().position(|a| a == "-C").unwrap_or_default();
        assert_eq!(args[i + 1..i + 4].to_vec(), vec!["/tmp/padre", "proj", "junto"]);
        let j = args.iter().rposition(|a| a == "-C").unwrap_or_default();
        assert_eq!(args[j + 1..j + 3].to_vec(), vec!["/area", "plugin-base"]);
    }

    #[test]
    fn v202_rutas_cannot_stat_de_bsdtar_y_gnutar() {
        let err = "tar.exe: WANDORI-OS/clients/desktop/public/auth: Cannot stat: No such file or directory\n\
                   tar.exe: otro/roto: Cannot stat: No such file or directory\n\
                   tar.exe: Error exit delayed from previous errors\n";
        assert_eq!(rutas_cannot_stat(err), vec!["WANDORI-OS/clients/desktop/public/auth".to_owned(), "otro/roto".to_owned()]);
        assert_eq!(rutas_cannot_stat("tar: proj/a: Cannot stat: No such file or directory\n"), vec!["proj/a".to_owned()]);
        // Un error de permisos no se tolera: sin rutas, el empaque falla como siempre.
        assert!(rutas_cannot_stat("tar: proj/privado: Cannot stat: Permission denied\n").is_empty());
        assert!(rutas_cannot_stat("tar: Error exit delayed from previous errors\n").is_empty());
    }

    #[test]
    fn v202_tar_con_reintentos_excluye_lo_que_tar_no_encuentra() {
        let base = std::env::temp_dir().join(format!("sentinela-tar-reintentos-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).ok();
        std::fs::write(proj.join("a.txt"), "hola").ok();
        let destino = base.join("x.tar.gz");
        let mut excl: Vec<String> = Vec::new();
        let mut vistos: Vec<usize> = Vec::new();
        let r = tar_con_reintentos(&destino, &mut excl, |ex| {
            vistos.push(ex.len());
            let mut args = vec!["-czf".to_owned(), destino.to_string_lossy().into_owned(), "-C".to_owned(), base.to_string_lossy().into_owned(), "proj".to_owned()];
            if !ex.iter().any(|e| e == "proj/falta.txt") { args.push("proj/falta.txt".to_owned()); }
            args
        });
        assert!(r.is_ok(), "{r:?}");
        assert_eq!(excl, vec!["proj/falta.txt".to_owned()]);
        assert_eq!(vistos, vec![0, 1]);
        assert!(destino.is_file());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn v202_tar_del_sistema_fuera_de_windows_y_enlace_colgante() {
        assert_eq!(tar_del_sistema(), ("tar".to_owned(), false));
        let base = std::env::temp_dir().join(format!("sentinela-tar-colgante-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let proj = base.join("proj");
        std::fs::create_dir_all(&proj).ok();
        std::fs::write(proj.join("a.txt"), "hola").ok();
        std::os::unix::fs::symlink("no-existe", proj.join("roto")).ok();
        let destino = base.join("x.tar.gz");
        let mut excl: Vec<String> = vec!["target".to_owned()];
        let r = tar_con_reintentos(&destino, &mut excl, |ex| argumentos_tar(&destino, "proj", &base, &[], ex));
        assert!(r.is_ok(), "{r:?}");
        assert!(destino.is_file());
        let _ = std::fs::remove_dir_all(&base);
    }
}
