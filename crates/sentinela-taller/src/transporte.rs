/*! Puente portátil → 89: `ssh.exe` directo, con lista blanca de host y la config al día.

[por que `Command::new` y no `pwsh`/`cmd`] Un proceso intermedio interpreta comillas, expande
variables y puede ir a buscar credenciales a otro sitio; además el Guard de SSH ve otro proceso
padre y pide confirmación. Con la ruta absoluta de `ssh.exe` y una lista de argumentos no hay
nada que interpretar (§3.6).

[por que lista blanca y negra] La config declara un host y este módulo no acepta otro. La VPS 66
es producción: ni de paso, ni por una variable de entorno puesta a mano. Un error que mande una
orden de build a la 66 es el fallo más caro que puede tener este binario.

[por que `BatchMode=yes`] Nadie está en la terminal para escribir una contraseña: si falta la
clave, `ssh` falla en diez segundos y se dice. Un gate colgado es peor que un gate fallido. */

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::config::Ajustes;

/// Dirección de producción. Nunca se acepta como destino, ni como alias.
const NUNCA_HOSTS: [&str; 2] = ["203.0.113.10", "vps66"];

/// Resultado de una orden remota, con su código de salida y sus dos flujos.
pub struct Salida {
    pub codigo: i32,
    pub stdout: String,
    pub stderr: String,
}

/// Ruta del cliente SSH. En Windows, el de OpenSSH del sistema, que es el que tiene las claves del
/// usuario; un `ssh` del PATH puede ser el de Git Bash, que usa otra configuración y otros permisos
/// de archivo.
pub fn cliente() -> PathBuf {
    if cfg!(windows) {
        let sistema = PathBuf::from(r"C:\Windows\System32\OpenSSH\ssh.exe");
        if sistema.is_file() { return sistema; }
    }
    PathBuf::from("ssh")
}

/// ¿Se puede usar este host? Solo el de la config, y nunca uno de producción.
pub fn host_permitido(host: &str, configurado: &str) -> bool {
    let host = host.trim();
    !host.is_empty()
        && host == configurado.trim()
        && !NUNCA_HOSTS.iter().any(|n| host.eq_ignore_ascii_case(n))
}

/// Ejecuta `orden` en `host`. `entrada` va por stdin; el manifiesto y la orden son un solo paso.
pub fn correr(host: &str, orden: &str, entrada: &[u8], ajustes: &Ajustes) -> anyhow::Result<Salida> {
    if !host_permitido(host, &ajustes.host) {
        anyhow::bail!(
            "host '{host}' fuera de la lista blanca (config: '{}'); la VPS 66 es producción",
            ajustes.host,
        );
    }
    let mut hijo = Command::new(cliente())
        .args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=10", "-o", "ServerAliveInterval=30", host, orden])
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .spawn()
        .map_err(|e| anyhow::anyhow!("no se pudo abrir {}: {e}", cliente().display()))?;
    if let Some(mut destino) = hijo.stdin.take() {
        // Si el remoto cerró antes, el error lo dará su código de salida, no este write.
        let _ = destino.write_all(entrada);
    }
    let salida = hijo.wait_with_output().map_err(|e| anyhow::anyhow!("ssh terminó mal: {e}"))?;
    Ok(Salida {
        codigo: salida.status.code().unwrap_or(1),
        stdout: String::from_utf8_lossy(&salida.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&salida.stderr).into_owned(),
    })
}

/// Hash del contenido de la config, para no subirla cuando no ha cambiado.
///
/// [por que FNV y no BLAKE3] No es una firma de seguridad: solo responde «¿es el mismo archivo?».
/// Un hash propio de 64 bits evita una dependencia con árbol de crates para comparar dos copias.
pub fn hash(texto: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in texto {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Deja la config en la 89 si su hash cambió. `escritura` es una ruta local ya validada.
///
/// La copia se escribe con permisos `0600` en el remoto: contiene el host y los túneles, y un
/// archivo legible por todo el equipo es una fuga silenciosa.
pub fn sincronizar_config(ajustes: &Ajustes, local: &Path) -> anyhow::Result<bool> {
    let texto = std::fs::read(local).map_err(|e| anyhow::anyhow!("no se pudo leer {}: {e}", local.display()))?;
    let local_hash = hash(&texto);
    // [por que se trae el archivo en vez de su `sha256sum`] Comparar dos algoritmos (uno local, otro
    // remoto) es comparar dos opiniones; el contenido es el mismo dato en las dos máquinas. Son
    // pocos cientos de bytes y solo se leen cuando se va a correr una orden remota.
    let leido = correr(&ajustes.host, "cat ~/.config/sentinela/config.toml 2>/dev/null || true", &[], ajustes)?;
    if hash(leido.stdout.as_bytes()) == local_hash { return Ok(false); }
    // `install -m 600` crea el directorio padre si hace falta y deja el modo de una vez: un `mv`
    // hereda los permisos del archivo temporal y puede acabar en 0644.
    let subir = "mkdir -p ~/.config/sentinela && install -m 600 /dev/stdin ~/.config/sentinela/config.toml";
    let salida = correr(&ajustes.host, subir, &texto, ajustes)?;
    if salida.codigo != 0 {
        anyhow::bail!("no se pudo sincronizar la config: {}", salida.stderr.trim());
    }
    Ok(true)
}

/// Escribe un archivo remoto por `stdin`, con `0600` y el directorio padre creado.
///
/// [por que por stdin] Metido en la orden, el contenido quedaría en la línea de órdenes (y en el
/// log del túnel): un `.env` lleva claves. `umask 077` antes de `cat >` hace que el archivo nazca
/// cerrado, no que se abra después.
pub fn escribir_archivo(ajustes: &Ajustes, ruta: &str, contenido: &str) -> anyhow::Result<()> {
    let orden = format!(
        "mkdir -p \"$(dirname {})\" && umask 077 && cat > {}",
        crate::cita::cita(ruta), crate::cita::cita(ruta),
    );
    let r = correr(&ajustes.host, &orden, contenido.as_bytes(), ajustes)?;
    if r.codigo != 0 { anyhow::bail!("no se pudo escribir {ruta} en {}: {}", ajustes.host, r.stderr.trim()); }
    Ok(())
}

/// ¿Existe esta ruta en la 89?
pub fn existe(ajustes: &Ajustes, ruta: &str) -> anyhow::Result<bool> {
    let r = correr(&ajustes.host, &format!("test -e {} && echo si || echo no", crate::cita::cita(ruta)), &[], ajustes)?;
    if r.codigo != 0 { anyhow::bail!("no se pudo preguntar por {ruta} en {}: {}", ajustes.host, r.stderr.trim()); }
    Ok(r.stdout.trim() == "si")
}

#[cfg(test)]
mod pruebas {
    use super::*;

    fn ajustes(host: &str) -> Ajustes {
        Ajustes {
            lugar: "taller".into(), host: host.into(), dir_remoto: "~/taller".into(),
            target_base: "/var/tmp/glory-target".into(), lock: "cm-heavy".into(),
        }
    }

    #[test]
    fn solo_el_host_configurado_pasa() {
        let a = ajustes("dev89");
        assert!(host_permitido("dev89", &a.host));
        assert!(!host_permitido("otro", &a.host));
        assert!(!host_permitido("dev89 ", "otro"));
        assert!(!host_permitido("", &a.host));
    }

    #[test]
    fn produccion_no_pasa_ni_configurada() {
        // Si alguien pone la 66 en la config, el transporte se niega igual.
        let a = ajustes("203.0.113.10");
        assert!(!host_permitido("203.0.113.10", &a.host));
    }

    #[test]
    fn el_hash_distingue_un_byte() {
        assert_eq!(hash(b"abc"), hash(b"abc"));
        assert_ne!(hash(b"abc"), hash(b"abd"));
        assert_ne!(hash(b""), hash(b"a"));
    }
}
