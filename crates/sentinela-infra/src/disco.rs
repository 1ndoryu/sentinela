/*! Disco del taller: cuánto queda, qué está en uso y la poda que ambos comandos comparten.

[por que un módulo y no dos copias] `heavy` poda para poder compilar y `sweep-dev` poda para llegar
al objetivo; si cada uno tuviera su versión de «está en uso», la más laxa sería la que borra. Aquí
hay una sola: el mapa sale de `/proc` y, si no se puede leer, **no se borra nada** (fail-closed).

[por que `df`/`du`/`find` y no `statvfs`/`nix`] El crate prohíbe `unsafe_code`, y `statvfs` exige
`libc`, que lo trae. Las tres herramientas son de coreutils/findutils y están en el taller desde el
primer arranque; se invocan una vez por corrida, no una por archivo, así que el coste no se nota.

[por que no se borra un target a mano] Lo vacía `cm-sweep`; un borrado manual compite con un build
que no pasa por `cm-heavy` y deja el target a medias. Aquí todo borrado pasa por `decidir`. */

use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Bytes libres en el sistema de archivos que contiene `ruta`.
pub fn libre_bytes(ruta: &Path) -> Option<u64> {
    let salida = std::process::Command::new("df").args(["-B1", "--output=avail"]).arg(ruta).output().ok()?;
    if !salida.status.success() { return None; }
    let texto = String::from_utf8_lossy(&salida.stdout);
    texto.lines().nth(1)?.trim().parse().ok()
}

pub fn libre_gb(ruta: &Path) -> Option<u64> {
    libre_bytes(ruta).map(|b| b / 1_073_741_824)
}

/// Rutas que usa algún proceso vivo, más todos sus ancestros.
#[derive(Debug, Default)]
pub struct EnUso {
    rutas: HashSet<PathBuf>,
    /// `false` si `/proc` no se pudo leer. Entonces todo está «en uso» y nada se borra.
    pub legible: bool,
}

impl EnUso {
    /// Construye el mapa leyendo `/proc`. `raices` acota el escaneo: sin filtro serían decenas de
    /// miles de descriptores por nada.
    pub fn construir(raices: &[&Path]) -> Self {
        let mut salida = Self::default();
        let Ok(procesos) = std::fs::read_dir("/proc") else { return salida };
        let mut vistos = 0usize;
        for proceso in procesos.flatten() {
            // Solo directorios `<pid>`: `self`, `net` y compañía no son procesos.
            if !proceso.file_name().to_string_lossy().bytes().all(|b| b.is_ascii_digit()) { continue; }
            vistos += 1;
            // La ruta sale del propio `DirEntry`: nada que pegar con un nombre leído de disco.
            let base = proceso.path();
            salida.visitar(&base.join("cwd"), raices);
            salida.visitar(&base.join("exe"), raices);
            salida.visitar_descriptores(&base, raices);
        }
        // Legible solo si hubo procesos y el propio `/proc` responde: `/proc` vacío o mudo es un
        // fallo de lectura disfrazado, y se trata como tal.
        salida.legible = vistos > 0 && Path::new("/proc/self").exists();
        salida
    }

    fn visitar_descriptores(&mut self, base: &Path, raices: &[&Path]) {
        let Ok(fds) = std::fs::read_dir(base.join("fd")) else { return };
        for fd in fds.flatten() {
            self.visitar(&fd.path(), raices);
        }
    }

    fn visitar(&mut self, enlace: &Path, raices: &[&Path]) {
        // `read_link` y no `canonicalize`: un ejecutable borrado ya no existe y aun así protege su
        // directorio. El sufijo « (deleted)» lo pone el kernel y hay que quitarlo para comparar.
        let Ok(destino) = std::fs::read_link(enlace) else { return };
        let texto = destino.to_string_lossy();
        let limpio: &str = texto.strip_suffix(" (deleted)").unwrap_or(texto.as_ref());
        let ruta = Path::new(limpio);
        if !raices.iter().any(|r| ruta.starts_with(r)) { return; }
        for ancestro in ruta.ancestors() { self.rutas.insert(ancestro.to_path_buf()); }
    }

    /// ¿Algo apunta a `ruta` o dentro de ella? Sin mapa legible, sí: se protege de más.
    pub fn ocupa(&self, ruta: &Path) -> bool {
        !self.legible || self.rutas.contains(ruta)
    }
}

/// Candidato de poda: un target con su última escritura.
#[derive(Debug, Clone)]
pub struct Candidato {
    pub ruta: PathBuf,
    /// Segundos desde la época de la escritura más reciente dentro del target.
    pub tocado: u64,
    pub bytes: u64,
}

/// Los hijos directos de `raiz` como candidatos, del más viejo al más nuevo.
///
/// [por que del más viejo al más nuevo] La poda para al llegar al objetivo: el orden decide qué se
/// conserva. Lo recién escrito es lo que el siguiente build va a reutilizar.
pub fn candidatos(raiz: &Path) -> Vec<Candidato> {
    let Ok(entradas) = std::fs::read_dir(raiz) else { return Vec::new() };
    let mut salida: Vec<Candidato> = entradas.flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .map(|e| {
            let ruta = e.path();
            Candidato { tocado: ultima_escritura(&ruta), bytes: tamano(&ruta), ruta }
        })
        .collect();
    salida.sort_by_key(|c| c.tocado);
    salida
}

/// Última escritura de algo dentro de `ruta`, en segundos desde la época (0 si no se puede leer).
pub fn ultima_escritura(ruta: &Path) -> u64 {
    let salida = match std::process::Command::new("find").arg(ruta).arg("-printf").arg("%T@\n").output() {
        Ok(s) if s.status.success() => s,
        _ => return 0,
    };
    String::from_utf8_lossy(&salida.stdout)
        .lines()
        .filter_map(|l| l.split('.').next()?.parse::<u64>().ok())
        .max()
        .unwrap_or(0)
}

/// Tamaño de un directorio en bytes, con `du -sb` (un proceso por candidato, no por archivo).
pub fn tamano(ruta: &Path) -> u64 {
    let salida = match std::process::Command::new("du").args(["-sb"]).arg(ruta).output() {
        Ok(s) if s.status.success() => s,
        _ => return 0,
    };
    String::from_utf8_lossy(&salida.stdout)
        .split(['\t', ' '])
        .next()
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}

/// Qué hacer con un candidato.
#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Podar,
    /// Tocado hace menos de una hora: puede haber un build cruzado escribiendo ahí.
    Reciente,
    /// Un proceso lo tiene abierto o es el `CARGO_TARGET_DIR` de quien llama.
    EnUso,
}

/// Decide sobre un candidato. La regla vive aquí para que `heavy` y `sweep-dev` no puedan diferir.
pub fn decidir(
    candidato: &Candidato,
    en_uso: &EnUso,
    ahora: u64,
    destino_propio: Option<&Path>,
) -> Decision {
    if destino_propio.is_some_and(|d| d == candidato.ruta) { return Decision::EnUso; }
    if en_uso.ocupa(&candidato.ruta) { return Decision::EnUso; }
    if ahora.saturating_sub(candidato.tocado) < 3600 { return Decision::Reciente; }
    Decision::Podar
}

/// Resultado de una poda, para el log y para el código de salida.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Poda {
    pub podados: usize,
    pub liberado: u64,
    pub protegidos: usize,
    pub libro_gb: u64,
}

/// Poda gradual de `raiz` hasta `objetivo_gb`. Con `simular`, solo dice qué haría.
pub fn podar(
    raiz: &Path,
    objetivo_gb: u64,
    simular: bool,
    destino_propio: Option<&Path>,
    log: &mut dyn FnMut(&str),
) -> Poda {
    let mut poda = Poda { libro_gb: libre_gb(raiz).unwrap_or(0), ..Poda::default() };
    let en_uso = EnUso::construir(&[raiz]);
    if !en_uso.legible {
        // Sin mapa no se borra: es la diferencia entre una limpieza y un accidente.
        log("mapa de /proc ilegible; no se poda nada");
        return poda;
    }
    let ahora = crate::ahora();
    for candidato in candidatos(raiz) {
        if poda.libro_gb >= objetivo_gb { break; }
        podar_uno(&candidato, &en_uso, ahora, destino_propio, simular, log, &mut poda);
        poda.libro_gb = libre_gb(raiz).unwrap_or(poda.libro_gb);
    }
    poda.libro_gb = libre_gb(raiz).unwrap_or(poda.libro_gb);
    poda
}

/// Decide y ejecuta la poda de un candidato, acumulando en `poda`.
fn podar_uno(
    candidato: &Candidato,
    en_uso: &EnUso,
    ahora: u64,
    destino_propio: Option<&Path>,
    simular: bool,
    log: &mut dyn FnMut(&str),
    poda: &mut Poda,
) {
    match decidir(candidato, en_uso, ahora, destino_propio) {
        Decision::Podar => {
            log(&format!(
                "{}podar {} ({:.2} GB)",
                if simular { "dry-run: " } else { "" },
                candidato.ruta.display(),
                candidato.bytes as f64 / 1_073_741_824.0,
            ));
            // Solo cuenta si el borrado funcionó: un fallo de permisos no libera nada.
            if !simular && std::fs::remove_dir_all(&candidato.ruta).is_ok() {
                poda.podados += 1;
                poda.liberado += candidato.bytes;
            }
        }
        Decision::Reciente => poda.protegidos += 1,
        Decision::EnUso => {
            poda.protegidos += 1;
            log(&format!("no se toca {}: en uso", candidato.ruta.display()));
        }
    }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn mapa_vacio() -> EnUso {
        EnUso { rutas: HashSet::new(), legible: true }
    }

    fn candidato(ruta: &str, tocado: u64) -> Candidato {
        Candidato { ruta: PathBuf::from(ruta), tocado, bytes: 10 }
    }

    #[test]
    fn lo_recien_tocado_no_se_poda() {
        let c = candidato("/t/a", 1_000);
        assert_eq!(decidir(&c, &mapa_vacio(), 1_060, None), Decision::Reciente);
    }

    #[test]
    fn lo_usado_por_un_proceso_no_se_poda_aunque_sea_viejo() {
        let c = candidato("/t/a", 0);
        let mut rutas = HashSet::new();
        rutas.insert(PathBuf::from("/t/a"));
        let mapa = EnUso { rutas, legible: true };
        assert_eq!(decidir(&c, &mapa, 10 * 3600, None), Decision::EnUso);
    }

    #[test]
    fn el_destino_propio_nunca_es_candidato() {
        let c = candidato("/t/a", 0);
        assert_eq!(decidir(&c, &mapa_vacio(), 10 * 3600, Some(Path::new("/t/a"))), Decision::EnUso);
    }

    #[test]
    fn sin_mapa_legible_todo_esta_en_uso() {
        let mapa = EnUso { rutas: HashSet::new(), legible: false };
        assert!(mapa.ocupa(Path::new("/t/a")));
    }

    #[test]
    fn el_viejo_y_libre_se_poda() {
        let c = candidato("/t/a", 0);
        assert_eq!(decidir(&c, &mapa_vacio(), 10 * 3600, None), Decision::Podar);
    }

    #[test]
    fn el_mapa_protege_por_ruta_exacta_y_sus_ancestros() {
        // `visitar` mete la ruta usada y sus ancestros. Un target en uso queda en el mapa por ser
        // ancestro del archivo abierto; un hermano con prefijo común no entra.
        let mut mapa = mapa_vacio();
        mapa.rutas.insert(PathBuf::from("/t/a/build"));
        mapa.rutas.insert(PathBuf::from("/t/a"));
        assert!(mapa.ocupa(Path::new("/t/a/build")));
        assert!(mapa.ocupa(Path::new("/t/a")));
        assert!(!mapa.ocupa(Path::new("/t/a/build-otro")));
    }
}
