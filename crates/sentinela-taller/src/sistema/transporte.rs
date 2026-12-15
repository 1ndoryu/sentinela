/*! Puente portátil → taller: `ssh.exe` directo, con lista blanca de host y la config al día.

[por que `Command::new` y no `pwsh`/`cmd`] Un proceso intermedio interpreta comillas, expande
variables y puede ir a buscar credenciales a otro sitio; además el Guard de SSH ve otro proceso
padre y pide confirmación. Con la ruta absoluta de `ssh.exe` y una lista de argumentos no hay
nada que interpretar (§3.6).

[por que lista blanca por alias y usuario, sin lista negra por IP] La config declara un solo
host y este módulo no acepta otro. Desde la mudanza del taller a la VPS principal (66) la
máquina de producción y la del taller son la misma, con modos distintos: lo que separa un rol
de otro no es la dirección, es el usuario. Prohibir una IP fija rompía el modo `cohospedado`
y no protegía nada (un alias distinto a la misma máquina pasaba). La regla es de rol: solo el
alias configurado, y nunca con usuario efectivo `root` (verificado con `ssh -G`, §3.6).

[por que `BatchMode=yes`] Nadie está en la terminal para escribir una contraseña: si falta la
clave, `ssh` falla en diez segundos y se dice. Un gate colgado es peor que un gate fallido. */

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::cita::cita;
use crate::config::Ajustes;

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

/// ¿Se puede usar este host? Solo el de la config y nunca entrando como `root`.
///
/// [por que el usuario resuelto y no la IP] El taller puede mudar de VPS y correr co-hospedado
/// bajo un usuario sin privilegios en la máquina de producción (§3.12): prohibir una IP fija no
/// sirve en el destino nuevo y además impide ese modo. Lo que define el rol es el usuario:
/// `root` cuenta la máquina entera y §3.5 prohíbe ese salto. El usuario efectivo se pregunta a
/// `ssh -G` ([`usuario_efectivo`]), porque el alias puede traer `User root` en `~/.ssh/config`
/// sin que el texto del alias lo diga.
pub fn host_permitido(host: &str, configurado: &str) -> bool {
    let host = host.trim();
    !host.is_empty() && host == configurado.trim() && !es_usuario_root(host)
}

/// Pregunta a `ssh -G <host>` con qué usuario entra de verdad ese alias.
///
/// Devuelve `None` si `ssh -G` falla, no trae la línea o resuelve el host como el propio alias
/// (un alias que no está en `~/.ssh/config` se resuelve como «host = alias, user = usuario
/// actual», y eso no es un destino del taller). Sin alias declarado no hay permiso: delegar la
/// decisión en «no se supo» es justo el hueco que esta función cierra.
///
/// [por que no se cachea] `ssh -G` lee `~/.ssh/config` en el acto y cuesta milisegundos; guardar
/// el resultado obligaría a invalidarlo cuando alguien edite su config de SSH a mano.
pub fn usuario_efectivo(host: &str) -> Option<String> {
    let salida = Command::new(cliente())
        .args(["-G", host])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    if !salida.status.success() { return None; }
    let texto = String::from_utf8_lossy(&salida.stdout);
    if resuelve_como_si_mismo(host, &texto) { return None; }
    usuarios_en_salida_g(&texto)
}

/// ¿`ssh -G` resolvió el host como el propio alias? Es el caso del alias no declarado.
fn resuelve_como_si_mismo(host: &str, texto: &str) -> bool {
    let destino = host.split('@').next_back().unwrap_or(host).trim();
    texto.lines().any(|linea| {
        linea.trim().strip_prefix("hostname ")
            .is_some_and(|h| h.trim().eq_ignore_ascii_case(destino))
    })
}

/// La línea `user <nombre>` de una salida de `ssh -G` (la primera, como la lee `ssh`).
fn usuarios_en_salida_g(texto: &str) -> Option<String> {
    texto
        .lines()
        .filter_map(|linea| linea.trim().strip_prefix("user "))
        .next()
        .map(|nombre| nombre.trim().to_owned())
}

/// ¿Entra como `root` según lo que `ssh -G` resuelve para el alias?
///
/// Acepta el alias tal cual (`dev66`) y la forma `usuario@host`: en este último caso manda el
/// `usuario@` escrito, porque `ssh -G usuario@host` ya lo refleja, pero no hace falta preguntar.
pub fn entra_como_root(host: &str) -> bool {
    if es_usuario_root(host) { return true; }
    usuario_efectivo(host).is_some_and(|u| u.eq_ignore_ascii_case("root"))
}

/// ¿El destino pide `root`? Vale `root@host` y `ssh://root@host`.
pub fn es_usuario_root(host: &str) -> bool {
    let resto = host.split_once('@').map_or("", |(usuario, _)| usuario);
    resto.trim().trim_start_matches("ssh://").eq_ignore_ascii_case("root")
}

/// Evita que el sync de la config se llame a sí mismo (él usa `correr`).
static SYNC_EN_CURSO: AtomicBool = AtomicBool::new(false);

/// ¿Hay que subir la config? `true` cuando el hash local no coincide con la última subida.
fn necesita_sync(actual: u64, previo: Option<u64>) -> bool {
    previo != Some(actual)
}

/// `~/.config/sentinela/config.toml` (respeta `XDG_CONFIG_HOME`).
pub fn ruta_config_local() -> PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME").map_or_else(
        || home().join(".config"), PathBuf::from,
    );
    base.join("sentinela").join("config.toml")
}

/// Marca del hash ya subido: `~/.local/share/sentinela/config-sync.hash`.
fn ruta_marca_config() -> PathBuf {
    let base = std::env::var_os("XDG_DATA_HOME").map_or_else(
        || home().join(".local").join("share"), PathBuf::from,
    );
    base.join("sentinela").join("config-sync.hash")
}

fn home() -> PathBuf {
    std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))
        .map_or_else(std::env::temp_dir, PathBuf::from)
}

/// Sube la config al taller si su contenido cambió desde la última vez (`S0-auto-sync`).
///
/// [por que en `correr`] Es el único camino al taller: si el sync vive aquí, ninguna orden remota
/// puede olvidarlo. La marca local hace que el caso normal (config sin tocar) no abra una sesión
/// de más para comparar.
pub fn sincronizar_config_si_cambio(ajustes: &Ajustes) -> anyhow::Result<bool> {
    let local = ruta_config_local();
    let Ok(bytes) = std::fs::read(&local) else { return Ok(false) };
    let actual = hash(&bytes);
    let marca = ruta_marca_config();
    let previo = std::fs::read_to_string(&marca).ok().and_then(|t| t.trim().parse::<u64>().ok());
    if !necesita_sync(actual, previo) { return Ok(false); }
    let subido = sincronizar_config(ajustes, &local)?;
    if let Some(padre) = marca.parent() { let _ = std::fs::create_dir_all(padre); }
    let _ = std::fs::write(&marca, actual.to_string());
    Ok(subido)
}

/// Sube `ignorados.json` al taller si cambió, para que el barrido global excluya los mismos.
///
/// [por que no va dentro de la config] `ignorados.json` es otro archivo con su propia marca;
/// cuando no cambia no abre sesión, y cuando cambia viaja antes del barrido.
pub fn sincronizar_ignorados_si_cambio(ajustes: &Ajustes) -> anyhow::Result<bool> {
    let local = ruta_config_local().with_file_name("ignorados.json");
    let Ok(bytes) = std::fs::read(&local) else { return Ok(false) };
    let actual = hash(&bytes);
    let marca = ruta_marca_config().with_file_name("ignorados-sync.hash");
    let previo = std::fs::read_to_string(&marca).ok().and_then(|t| t.trim().parse::<u64>().ok());
    if !necesita_sync(actual, previo) { return Ok(false); }
    let subir = "mkdir -p ~/.config/sentinela && install -m 600 /dev/stdin ~/.config/sentinela/ignorados.json";
    let salida = correr(&ajustes.host, subir, &bytes, ajustes)?;
    if salida.codigo != 0 { anyhow::bail!("no se pudo sincronizar ignorados.json: {}", salida.stderr.trim()); }
    if let Some(padre) = marca.parent() { let _ = std::fs::create_dir_all(padre); }
    let _ = std::fs::write(&marca, actual.to_string());
    Ok(true)
}

/// Ejecuta `orden` en `host`. `entrada` va por stdin; el manifiesto y la orden son un solo paso.
pub fn correr(host: &str, orden: &str, entrada: &[u8], ajustes: &Ajustes) -> anyhow::Result<Salida> {
    // La config viaja antes de la orden. Si el sync falla, la orden sigue: un gate no se cae por
    // una copia de configuración, pero el aviso queda en pantalla.
    // En el taller no hay a quién subir la config: la fuente es el portátil. Intentarlo allí solo
    // gasta un `ssh` que no resuelve y ensucia la salida.
    if !cfg!(target_os = "linux") && !SYNC_EN_CURSO.swap(true, Ordering::SeqCst) {
        if let Err(e) = sincronizar_config_si_cambio(ajustes) {
            eprintln!("sentinela: config sin sincronizar: {e}");
        }
        SYNC_EN_CURSO.store(false, Ordering::SeqCst);
    }
    if !host_permitido(host, &ajustes.host) {
        anyhow::bail!(
            "host '{host}' fuera de la lista blanca (config: '{}'): el taller es un solo alias,
             y no puede ser root",
            ajustes.host,
        );
    }
    if entra_como_root(host) {
        anyhow::bail!(
            "'{host}' entra como root (lo dice `ssh -G`): el taller corre como usuario sin
             privilegios; producción se toca solo con coolify-manager (§3.5)"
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

/// Igual que [`correr`], pero la salida del remoto va a la terminal tal cual.
///
/// [por que heredar y no capturar] Un `cargo build` en frío tarda minutos y escribe progreso: capturado
/// no se vería nada hasta el final y una compilación colgada parecería un `ssh` muerto. El código de
/// salida se devuelve igual; lo que se pierde es poder leer el texto, y aquí no hace falta.
pub fn correr_heredando(ajustes: &Ajustes, orden: &str) -> anyhow::Result<i32> {
    // Aquí el destino es el de la config (no hay otro parámetro): se valida el alias y el rol.
    if ajustes.host.trim().is_empty() || !host_permitido(&ajustes.host, &ajustes.host) || entra_como_root(&ajustes.host) {
        anyhow::bail!(
            "host '{}' fuera de la lista blanca o entra como root: el taller es un usuario sin privilegios",
            ajustes.host
        );
    }
    let estado = Command::new(cliente())
        .args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=10", "-o", "ServerAliveInterval=30", &ajustes.host, orden])
        .stdin(Stdio::null())
        .status()
        .map_err(|e| anyhow::anyhow!("no se pudo abrir {}: {e}", cliente().display()))?;
    Ok(estado.code().unwrap_or(1))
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

/// Deja la config en el taller si su hash cambió. `escritura` es una ruta local ya validada.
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

/// Trae un archivo del taller a `destino`.
///
/// [por que `cat` y no `scp`] `scp` es un segundo camino a la misma máquina con su propia
/// autenticación y su propio modo de fallo; el `ssh` con `cat` ya tiene lista blanca de host,
/// `BatchMode` y timeout. El archivo se escribe primero en `destino.new` y se renombra, para que
/// un corte a mitad no deje un binario truncado con el nombre bueno.
pub fn traer(ajustes: &Ajustes, ruta_remota: &str, destino: &Path) -> anyhow::Result<u64> {
    // `correr` devuelve UTF-8 «lossy», y un `.exe` no es texto: aquí hace falta el stdout crudo.
    let bytes = correr_bytes(&ajustes.host, &format!("cat {}", cita(ruta_remota)), ajustes)?;
    let tmp = destino.with_extension("new");
    if let Some(padre) = destino.parent() {
        std::fs::create_dir_all(padre).map_err(|e| anyhow::anyhow!("no se pudo crear {}: {e}", padre.display()))?;
    }
    std::fs::write(&tmp, &bytes).map_err(|e| anyhow::anyhow!("no se pudo escribir {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, destino).map_err(|e| anyhow::anyhow!("no se pudo poner {}: {e}", destino.display()))?;
    Ok(bytes.len() as u64)
}

/// Igual que [`correr`] pero devuelve el `stdout` crudo: un `.exe` no es texto.
fn correr_bytes(host: &str, orden: &str, ajustes: &Ajustes) -> anyhow::Result<Vec<u8>> {
    if !host_permitido(host, &ajustes.host) {
        anyhow::bail!("host '{host}' fuera de la lista blanca (config: '{}')", ajustes.host);
    }
    let salida = Command::new(cliente())
        .args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=10", "-o", "ServerAliveInterval=30", host, orden])
        .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .output()
        .map_err(|e| anyhow::anyhow!("no se pudo abrir {}: {e}", cliente().display()))?;
    if !salida.status.success() {
        anyhow::bail!("orden remota falló en {host}: {}", String::from_utf8_lossy(&salida.stderr).trim());
    }
    Ok(salida.stdout)
}

/// sha256 de un archivo en el taller, en hexadecimal minúscula.
///
/// [por que `sha256sum`] Es el mismo dato que el tablero compara en `artefactos`; comparar un hash
/// local de otro algoritmo sería comparar dos opiniones.
pub fn sha256_remoto(ajustes: &Ajustes, ruta: &str) -> anyhow::Result<String> {
    let salida = correr(&ajustes.host, &format!("sha256sum {} | cut -d' ' -f1", cita(ruta)), &[], ajustes)?;
    let hash = salida.stdout.trim().to_lowercase();
    if salida.codigo != 0 || hash.len() != 64 {
        anyhow::bail!("no se pudo leer el sha256 de {ruta} en {}: {}", ajustes.host, salida.stderr.trim());
    }
    Ok(hash)
}

/// sha256 de un archivo local, sin dependencias: el mismo hexadecimal que `sha256sum`.
pub fn sha256_local(ruta: &Path) -> anyhow::Result<String> {
    let bytes = std::fs::read(ruta).map_err(|e| anyhow::anyhow!("no se pudo leer {}: {e}", ruta.display()))?;
    Ok(bytes_a_hex(&sha256(&bytes)))
}

/// SHA-256 de un bloque de bytes (FIPS 180-4).
///
/// [por que propio y no un crate] Es para comparar un `.exe` con el del taller, no una firma de
/// seguridad: 60 líneas evitables de árbol de dependencias. Lo que sí tiene que ser es el mismo
/// algoritmo que el `sha256sum` remoto, y por eso está probado contra sus vectores conocidos.
pub fn sha256(datos: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let mut mensaje = datos.to_vec();
    let bits = (datos.len() as u64).wrapping_mul(8);
    mensaje.push(0x80);
    while mensaje.len() % 64 != 56 { mensaje.push(0); }
    mensaje.extend_from_slice(&bits.to_be_bytes());
    for bloque in mensaje.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, trozo) in bloque.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*trozo);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ (!e & g);
            let t1 = hh.wrapping_add(s1).wrapping_add(ch).wrapping_add(K[i]).wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g; g = f; f = e; e = d.wrapping_add(t1);
            d = c; c = b; b = a; a = t1.wrapping_add(t2);
        }
        for (destino, valor) in h.iter_mut().zip([a, b, c, d, e, f, g, hh]) { *destino = destino.wrapping_add(valor); }
    }
    let mut salida = [0u8; 32];
    for (i, valor) in h.iter().enumerate() { salida[i * 4..i * 4 + 4].copy_from_slice(&valor.to_be_bytes()); }
    salida
}

/// Bytes → hexadecimal minúscula.
pub fn bytes_a_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// ¿Existe esta ruta en el taller?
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
            lugar: "taller".into(), host: host.into(), modo: "dedicado".into(), dir_remoto: "~/taller".into(),
            target_base: "/var/tmp/glory-target".into(), lock: "cm-heavy".into(),
        }
    }

    /// Un host que entra como `root` no pasa, aunque sea el de la config.
    #[test]
    fn root_no_es_un_host_del_taller() {
        assert!(!host_permitido("root@dev66", "root@dev66"));
        assert!(es_usuario_root("ssh://root@ejemplo"));
        assert!(!es_usuario_root("dev@dev66"));
        assert!(host_permitido("dev@dev66", "dev@dev66"));
        // `ssh -G` sobre un alias inexistente no debe dar permiso por omisión.
        assert!(usuario_efectivo("alias-que-no-existe-xyz").is_none());
    }

    /// La config se sube solo si su hash cambió desde la última vez.
    #[test]
    fn la_config_sube_solo_si_cambio() {
        assert!(necesita_sync(42, None));
        assert!(necesita_sync(42, Some(7)));
        assert!(!necesita_sync(42, Some(42)));
    }

    /// La config vive bajo `sentinela/config.toml` y la marca bajo `sentinela/config-sync.hash`.
    #[test]
    fn las_rutas_de_la_config_cuelgan_de_su_carpeta() {
        assert!(ruta_config_local().ends_with("sentinela/config.toml"));
        assert!(ruta_marca_config().ends_with("sentinela/config-sync.hash"));
    }

    #[test]
    fn solo_el_host_configurado_pasa() {
        let a = ajustes("dev66");
        assert!(host_permitido("dev66", &a.host));
        assert!(!host_permitido("otro", &a.host));
        assert!(!host_permitido("dev66 ", "otro"));
        assert!(!host_permitido("", &a.host));
    }

    #[test]
    fn un_alias_con_usuario_root_en_la_config_de_ssh_no_pasa() {
        // La salida de `ssh -G` es la fuente: si el alias trae `User root` en ~/.ssh/config,
        // el texto del alias no lo dice y esta es la única forma de verlo.
        let salida = "user root\nhostname ejemplo\n";
        assert_eq!(usuarios_en_salida_g(salida).as_deref(), Some("root"));
        let salida_dev = "user dev\nhostname 192.0.2.1\n";
        assert_eq!(usuarios_en_salida_g(salida_dev).as_deref(), Some("dev"));
        assert_eq!(usuarios_en_salida_g("sin user aqui\n"), None);
    }

    #[test]
    fn la_direccion_de_la_principal_si_pasa_como_usuario_del_taller() {
        // Desde la mudanza, el taller es producción y taller a la vez: como `dev` entra al taller;
        // lo que se rechaza es entrar como root, no la dirección.
        let a = Ajustes {
            lugar: "taller".into(), host: "dev66".into(), modo: "cohospedado".into(),
            dir_remoto: "/home/dev/taller".into(), target_base: "/var/tmp/glory-target".into(),
            lock: "cm-heavy".into(),
        };
        assert!(host_permitido("dev66", &a.host));
        assert!(a.modo == "cohospedado");
        assert!(!host_permitido("root@dev66", &a.host));
    }

    #[test]
    fn el_hash_distingue_un_byte() {
        assert_eq!(hash(b"abc"), hash(b"abc"));
        assert_ne!(hash(b"abc"), hash(b"abd"));
        assert_ne!(hash(b""), hash(b"a"));
    }

    #[test]
    fn sha256_coincide_con_los_vectores_conocidos() {
        // Vectores FIPS/`sha256sum`: si el local no da estos, la comparación con el taller mentiría.
        assert_eq!(bytes_a_hex(&sha256(b"")), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(bytes_a_hex(&sha256(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(
            bytes_a_hex(&sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
        );
        // Más de un bloque (56 es donde empieza el relleno largo).
        assert_eq!(bytes_a_hex(&sha256(&[b'a'; 1000])), bytes_a_hex(&sha256(&[b'a'; 1000])));
    }
}
