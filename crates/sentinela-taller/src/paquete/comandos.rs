/*! Órdenes remotas del ciclo de arranque: tmux, precompilado, front, npm ci y sondas.

[por que se arman como texto y no como argv] `ssh` acepta un solo argumento de orden: todo lo que
se quiere ejecutar en el taller llega como una cadena que bash interpretará. Separar «argv remoto» en
el portátil no serviría de nada; lo que sí protege es citar cada dato con [`crate::cita`].

[por que `bash -lc` en las órdenes largas] El PATH de un ssh no interactivo no trae el node de fnm
(`.bashrc` corta antes de activarlo) ni `~/.local/bin`, y `npm`/`cargo` darían 127. Se antepone
el alias de fnm explícitamente en vez de confiar en el perfil.

[por que hay un `$HOME` sin citar] Es el único que debe expandir el taller: `~/taller` no es una ruta
relativa, y citado llegaría literal. [`crate::cita::cita_remota`] es el único que lo permite. */

use crate::cita::{cita, cita_remota};
use crate::ficha::Argv;

/// Prefijo que pone el node de fnm por delante del PATH no interactivo.
pub const PATH_NODE: &str = "export PATH=\"$HOME/.local/share/fnm/aliases/default/bin:$PATH\"; ";

/// `sqlx` compila contra la caché `.sqlx/`, no contra la base del taller (que puede estar vacía).
pub const SQLX_OFFLINE: &str = "SQLX_OFFLINE=true ";

/// Sin wrapper: solo las órdenes xwin lo conservan tal cual (el target Windows no usa sccache ni lld de la 66).
pub const SIN_RUSTC_WRAPPER: &str = "RUSTC_WRAPPER= ";

/// Prefijo de compilación en la 66 (Fase 2): activa `sccache` solo si el taller lo tiene
/// instalado (`~/.local/bin/sccache`, caché en `~/.local/share/sccache` con tope de 80 GB (SG-65: presupuesto de cache de la flota))
/// y, si se pide, `lld` para el target GNU vía `CARGO_TARGET_*_RUSTFLAGS` (no toca otros
/// targets). Es un grupo `{ ...; }` para poder encadenarlo con `&&` o `;` según la orden.
pub fn prefijo_rustc(con_lld: bool) -> String {
    let mut s = String::from("{ if command -v sccache >/dev/null 2>&1; then export RUSTC_WRAPPER=sccache SCCACHE_DIR=\"$HOME/.local/share/sccache\" SCCACHE_CACHE_SIZE=80G; else export RUSTC_WRAPPER=; fi;");
    if con_lld {
        s.push_str(" if command -v ld.lld >/dev/null 2>&1; then export CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS=\"-C link-arg=-fuse-ld=lld\"; fi;");
    }
    s.push_str(" export CARGO_PROFILE_DEV_DEBUG=line-tables-only; }");
    s
}

/// `lld` solo tiene sentido en builds Linux: con `xwin` o un target `*windows*` no se aplica.
pub fn rustflags_lld_aplica(args: &[String]) -> bool {
    !args.iter().any(|a| a == "xwin" || a.contains("windows"))
}

/// ¿Está `nombre` en el taller (primero `~/.local/bin`, luego el PATH)? Para decidir el
/// wrapper sin lanzar un proceso: `sentinela test` corre dentro del taller y comparte
/// target con `sentinela cargo`, así que ambos deben anunciar el mismo `RUSTC_WRAPPER`
/// y los mismos rustflags o Cargo recompila todo al alternar (SG-55).
pub fn herramienta_en_taller(nombre: &str) -> bool {
    fn en_dir(base: std::path::PathBuf, nombre: &str) -> bool {
        let base = base.canonicalize().unwrap_or(base);
        base.join(nombre).is_file()
    }
    if let Some(casa) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        let local_bin = std::path::PathBuf::from(casa).join(".local").join("bin");
        if en_dir(local_bin, nombre) { return true; }
    }
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| en_dir(d, nombre)))
}

/// Aplica a un `Command` del taller el mismo prefijo que `prefijo_rustc` anuncia por ssh:
/// `sccache` solo si está instalado y `lld` solo si `con_lld` y existe `ld.lld`.
pub fn aplicar_prefijo_rustc(cmd: &mut std::process::Command, con_lld: bool) {
    // SG-65: mismo perfil rapido que anuncia `prefijo_rustc` por ssh (una sola fuente).
    cmd.env("CARGO_PROFILE_DEV_DEBUG", "line-tables-only");
    if herramienta_en_taller("sccache") {
        cmd.env("RUSTC_WRAPPER", "sccache");
        if let Some(casa) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
            let dir = std::path::PathBuf::from(casa).join(".local").join("share").join("sccache");
            cmd.env("SCCACHE_DIR", dir);
        }
        cmd.env("SCCACHE_CACHE_SIZE", "80G");
    } else {
        cmd.env("RUSTC_WRAPPER", "");
    }
    if con_lld && herramienta_en_taller("ld.lld") {
        cmd.env("CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS", "-C link-arg=-fuse-ld=lld");
    } else {
        cmd.env_remove("CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS");
    }
}

/// Carpeta de binarios publicados, fuera del target podable.
pub const DIR_BIN: &str = "$HOME/taller/_bin";

/// Registro de supervisión, fuera de `/var/tmp` y `~/.cache`: `cm-sweep` los barre sin umbral.
pub const DIR_SUPERVISAR: &str = "$HOME/.local/share/taller/supervisar";

/// `dir_remoto` en forma para órdenes remotas: `~/x` se escribe `$HOME/x` (al citado va con `cita_remota`).
fn base_remota(dir_remoto: &str) -> String {
    let limpio = dir_remoto.trim().trim_end_matches('/');
    if let Some(resto) = limpio.strip_prefix("~/") { format!("$HOME/{resto}") }
    else if limpio == "~" { "$HOME".to_owned() }
    else { limpio.to_owned() }
}

/// Carpeta de binarios publicados derivada de `dir_remoto` (SG-71 REV-12): con el `~/taller`
/// por defecto es exactamente `DIR_BIN`; cambiar `dir_remoto` mueve `_bin` con él.
pub fn dir_bin_remoto(dir_remoto: &str) -> String { format!("{}/_bin", base_remota(dir_remoto)) }

/// Registro de supervisión derivado de `dir_remoto` (SG-71 REV-12): `~/.local/share/<nombre>/supervisar`
/// con el nombre de la carpeta del taller; con `~/taller` es exactamente `DIR_SUPERVISAR`.
pub fn dir_supervisar_remoto(dir_remoto: &str) -> String {
    let nombre = dir_remoto.trim().trim_end_matches('/').rsplit('/').next().filter(|n| !n.is_empty()).unwrap_or("taller");
    format!("$HOME/.local/share/{nombre}/supervisar")
}

/// Triple del build cruzado a Windows (única fuente: SG-71 REV-26; antes duplicada en `escritorio` y `paquete::cargo`).
pub const TARGET_WINDOWS: &str = "x86_64-pc-windows-msvc";

/// Caché del SDK de `cargo-xwin` en el taller (fuera de `~/.cache`, que `cm-sweep` barre).
/// Forma `~` para órdenes remotas; el build local de `cli_exe` usa su propia forma `$HOME` porque no pasa por bash.
pub const XWIN_CACHE: &str = "XWIN_CACHE_DIR=~/.local/share/cargo-xwin";

/// Nombre de la sesión `tmux` de un puerto.
pub fn sesion_tmux(proyecto: &str, puerto: u16) -> String {
    format!("dev-{}-{puerto}", crate::mutagen::slug(proyecto))
}

/// Ruta del registro de supervisión de esa sesión.
pub fn ruta_registro(sesion: &str) -> String { ruta_registro_con("~/taller", sesion) }

/// Ruta del registro de supervisión derivada de `dir_remoto` (SG-71 REV-12).
pub fn ruta_registro_con(dir_remoto: &str, sesion: &str) -> String {
    format!("{}/{sesion}.sh", dir_supervisar_remoto(dir_remoto))
}

/// Ruta publicada del binario de un proyecto.
pub fn ruta_bin_remota(proyecto: &str, bin: &str) -> anyhow::Result<String> { ruta_bin_remota_con("~/taller", proyecto, bin) }

/// Ruta publicada del binario derivada de `dir_remoto` (SG-71 REV-12).
pub fn ruta_bin_remota_con(dir_remoto: &str, proyecto: &str, bin: &str) -> anyhow::Result<String> {
    if !es_nombre_de_binario(bin) {
        anyhow::bail!("nombre de binario no válido: {bin}");
    }
    Ok(format!("{}/{}/{bin}", dir_bin_remoto(dir_remoto), crate::mutagen::slug(proyecto)))
}

fn es_nombre_de_binario(bin: &str) -> bool {
    !bin.is_empty() && bin.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
}

/// Copia `target/debug/<bin>` a `~/taller/_bin` con `cp` + `chmod` + `mv -f`.
///
/// [por que atómica] El servidor no debe arrancar nunca con una mitad escrita del binario: `mv`
/// dentro del mismo sistema de archivos es un `rename` y el inodo visible es entero o no existe.
/// [por que fuera del target] Un ejecutable dentro de `glory-target` se protege a sí mismo del
/// barrido para siempre; publicado en `_bin`, el target queda podable al terminar el build.
pub fn publicar_binarios(target: &str, proyecto: &str, bins: &[String]) -> anyhow::Result<String> { publicar_binarios_con("~/taller", target, proyecto, bins) }

/// Como `publicar_binarios`, con la carpeta `_bin` derivada de `dir_remoto` (SG-71 REV-12).
pub fn publicar_binarios_con(dir_remoto: &str, target: &str, proyecto: &str, bins: &[String]) -> anyhow::Result<String> {
    let destino = format!("{}/{}", dir_bin_remoto(dir_remoto), crate::mutagen::slug(proyecto));
    let mut pasos = vec![format!("mkdir -p {}", cita_remota(&destino)?)];
    for bin in bins.iter().filter(|b| es_nombre_de_binario(b)) {
        let origen = format!("{}/{bin}", target.trim_end_matches('/'));
        let tmp = format!("{destino}/.{bin}.tmp");
        let fin = format!("{destino}/{bin}");
        pasos.push(format!(
            "cp {} {} && chmod +x {} && mv -f {} {}",
            cita(&origen), cita_remota(&tmp)?, cita_remota(&tmp)?, cita_remota(&tmp)?, cita_remota(&fin)?,
        ));
    }
    Ok(pasos.join(" && "))
}

/// Bucle de reinicio de la sesión supervisada: espera creciente 10…60 s tras fallos seguidos.
///
/// [por que no gira en caliente] Un build roto reintentado sin pausa consume el taller y llena el log;
/// si el proceso llegó a durar un minuto, el fallo es nuevo y vuelve a la espera corta.
pub fn bucle_supervisado(base: &str, log: &str) -> String {
    [
        "n=0; while :; do".to_owned(),
        format!("inicio=$(date +%s); {base} >> {} 2>&1; dur=$(( $(date +%s) - inicio ));", cita(log)),
        "[ \"$dur\" -ge 60 ] && n=0; n=$((n+1)); [ \"$n\" -gt 6 ] && n=6; espera=$((n*10));".to_owned(),
        format!("echo \"[supervisar] el proceso termino tras ${{dur}}s; reintento en ${{espera}}s\" >> {};", cita(log)),
        "sleep \"$espera\"; done".to_owned(),
    ].join(" ")
}

/// Contenido del registro de supervisión: valores en base64, uno por línea.
///
/// [por que base64] Lo lee `taller-vigilante.sh`, que es bash sin `jq`: con `sed` de lista blanca
/// no hay comillas ni escapes que interpretar. Se guarda el argumento de tmux **ya escapado**, así
/// el vigilante lo repite tal cual y no existe una segunda rutina de escapado que pueda divergir.
pub fn contenido_registro(proyecto: &str, puerto: u16, sesion: &str, dir: &str, argumento: &str) -> String {
    let b64 = |t: &str| base64(t.as_bytes());
    [
        "# Registro de supervision del taller. Lo escribe sentinela up; lo lee taller-vigilante.sh.".to_owned(),
        "# Valores en base64, uno por linea: se leen con un sed de lista blanca, sin evaluar nada.".to_owned(),
        format!("PROYECTO='{}'", b64(proyecto)),
        format!("PUERTO='{}'", b64(&puerto.to_string())),
        format!("SESION='{}'", b64(sesion)),
        format!("DIR='{}'", b64(dir)),
        format!("ARGUMENTO='{}'", b64(argumento)),
        String::new(),
    ].join("\n")
}

/// Base64 estándar con relleno; pequeño a propósito para no arrastrar un crate más.
fn base64(datos: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut salida = String::with_capacity(datos.len().div_ceil(3) * 4);
    for trozo in datos.chunks(3) {
        let b = [trozo[0], *trozo.get(1).unwrap_or(&0), *trozo.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            let idx = if i <= trozo.len() { (n >> (18 - 6 * i)) & 0x3f } else { 64 };
            salida.push(if idx == 64 { '=' } else { char::from(T[idx as usize]) });
        }
    }
    salida
}

/// Prefijo de variables de entorno para el proceso remoto.
fn prefijo_env(env: &std::collections::BTreeMap<String, String>) -> String {
    env.iter().map(|(k, v)| format!("{k}={} ", cita(v))).collect()
}

/// Orden que arranca un botón en una sesión `tmux` (creándola si no existe).
///
/// [por que se crea con `has-session`] Un `up` repetido no debe relanzar el proceso ni pisar su log:
/// si la sesión existe, no se toca.
/// [por que el registro va después de crear la sesión] Si el arranque falla, no debe quedar un
/// registro que el vigilante resucite por su cuenta.
#[allow(clippy::too_many_arguments)]
pub fn orden_up(
    dir_remoto: &str, dir_base: &str, dir_logs: &str, target: &str, proyecto: &str, puerto: u16,
    boton: &Argv, env: &std::collections::BTreeMap<String, String>, supervisar: bool,
) -> anyhow::Result<String> {
    if boton.is_empty() {
        anyhow::bail!("la ficha no declara botón para el puerto {puerto}");
    }
    let log = format!("{dir_logs}/dev-up-{proyecto}-{puerto}.log");
    let argv = boton.iter().map(|a| cita_remota(a).unwrap_or_else(|_| cita(a))).collect::<Vec<_>>().join(" ");
    let base = format!(
        "{}; {PATH_NODE}{SQLX_OFFLINE}{}CARGO_TARGET_DIR={} {argv}",
        prefijo_rustc(rustflags_lld_aplica(boton)), prefijo_env(env), cita(target),
    );
    let interno = if supervisar { bucle_supervisado(&base, &log) } else { format!("{base} >> {} 2>&1", cita(&log)) };
    let sesion = sesion_tmux(proyecto, puerto);
    // sentinela-ok(shell-interpolado): cita() entrecomilla el comando entero; los datos del botón ya van citados uno a uno
    let argumento = format!("bash -lc {}", cita(&interno));
    let mut partes = vec![
        format!("mkdir -p {}", cita(dir_logs)),
        format!(
            "(tmux has-session -t {} 2>/dev/null || tmux new-session -d -s {} -c {} {})",
            cita(&sesion), cita(&sesion), cita(dir_remoto), cita(&argumento),
        ),
    ];
    if supervisar {
        let ruta = ruta_registro_con(dir_base, &sesion);
        partes.push(format!(
            "mkdir -p {} && printf '%s' {} > {} && chmod 600 {}", cita_remota(&dir_supervisar_remoto(dir_base))?,
            cita(&contenido_registro(proyecto, puerto, &sesion, dir_remoto, &argumento)),
            cita_remota(&ruta)?, cita_remota(&ruta)?,
        ));
    }
    Ok(partes.join(" && "))
}

/// Precompilación: el build en frío corre antes del tmux y deja el target listo.
///
/// La salida va a un log: una compilación en frío no cabe en la salida de ssh.
#[allow(clippy::too_many_arguments)]
pub fn orden_precompilar(
    dir_remoto: &str, dir_logs: &str, target: &str, proyecto: &str, argv: &Argv,
    env: &std::collections::BTreeMap<String, String>, candado: &str, sin_incremental: bool,
) -> String {
    let log = format!("{dir_logs}/precompilar-{proyecto}.log");
    // `cargo` va bajo el candado de carga pesada; un `npm` no lo necesita y lo esperaría de balde.
    let mut completo: Vec<String> = Vec::with_capacity(argv.len() + 1);
    if argv.first().is_some_and(|a| a == "cargo") { completo.push(candado.to_owned()); }
    completo.extend(argv.iter().cloned());
    // SG-63: con sccache activo, sin incremental se comparte la caché entre proyectos
    // 'glory-template' en vez de guardar artefactos debug propios de cada target.
    let incremental = if sin_incremental { "CARGO_INCREMENTAL=0 " } else { "" };
    let interno = format!(
        "{}; {SQLX_OFFLINE}{}{incremental}CARGO_TARGET_DIR={} {}",
        prefijo_rustc(rustflags_lld_aplica(&completo)), prefijo_env(env), cita(target), crate::cita::unir(&completo),
    );
    format!(
        "mkdir -p {} && cd {} && bash -lc {} >> {} 2>&1",
        cita(dir_logs), cita(dir_remoto), cita(&interno), cita(&log),
    )
}

/// Ruta de la huella Rust guardada junto al binario publicado.
pub fn ruta_huella_rust_remota(proyecto: &str, bin: &str) -> anyhow::Result<String> { ruta_huella_rust_remota_con("~/taller", proyecto, bin) }

/// Como `ruta_huella_rust_remota`, derivada de `dir_remoto` (SG-71 REV-12).
pub fn ruta_huella_rust_remota_con(dir_remoto: &str, proyecto: &str, bin: &str) -> anyhow::Result<String> {
    if !es_nombre_de_binario(bin) {
        anyhow::bail!("nombre de binario no válido: {bin}");
    }
    Ok(format!("{}/{}/.taller-rust-{bin}.sha256", dir_bin_remoto(dir_remoto), crate::mutagen::slug(proyecto)))
}

/// Ruta de la huella del front guardada dentro del propio dist.
pub fn ruta_huella_front_remota(dir_remoto: &str, dist: &str) -> String {
    format!("{}/{dist}/.taller-front-sha256", dir_remoto.trim_end_matches('/'))
}

/// Sonda agrupada de preparación (SG-63): en un solo ssh responde rustc, sccache, glibc,
/// si el target está frío (más de 24 h sin tocarse), qué binarios publicados existen y qué
/// huella guardó cada uno, más el índice y la huella del front. Nunca falla: cada dato
/// que falte vuelve vacío y el llamante decide no saltarse nada.
pub fn orden_sonda_huellas(
    dir_remoto: &str, target: &str, proyecto: &str, bins: &[String], dist: Option<&str>,
) -> String {
    let mut pasos: Vec<String> = vec![
        "echo \"rustc=$(rustc --version 2>/dev/null)\"".to_owned(),
        "echo \"sccache=$(command -v sccache >/dev/null 2>&1 && echo 1 || echo 0)\"".to_owned(),
        "echo \"glibc=$(ldd --version 2>/dev/null | head -1)\"".to_owned(),
    ];
    pasos.push(format!(
        "if [ -d {t} ]; then mod=$(stat -c %Y {t} 2>/dev/null || echo 0); ahora=$(date +%s); if [ $((ahora-mod)) -gt 86400 ]; then echo target_frio=1; else echo target_frio=0; fi; else echo target_frio=1; fi",
        t = cita(target),
    ));
    for (i, bin) in bins.iter().filter(|b| es_nombre_de_binario(b)).enumerate() {
        let (Ok(ruta), Ok(huella)) = (ruta_bin_remota(proyecto, bin), ruta_huella_rust_remota(proyecto, bin)) else { continue };
        pasos.push(format!("echo \"bin{i}_existe=$([ -x {} ] && echo 1 || echo 0)\"", cita_remota(&ruta).unwrap_or_else(|_| cita(&ruta))));
        pasos.push(format!("echo \"bin{i}_huella=$(cat {} 2>/dev/null)\"", cita_remota(&huella).unwrap_or_else(|_| cita(&huella))));
    }
    if let Some(dist) = dist {
        let indice = format!("{}/{dist}/index.html", dir_remoto.trim_end_matches('/'));
        let huella = ruta_huella_front_remota(dir_remoto, dist);
        pasos.push(format!("echo \"front_index=$([ -f {} ] && echo 1 || echo 0)\"", cita_remota(&indice).unwrap_or_else(|_| cita(&indice))));
        pasos.push(format!("echo \"front_huella=$(cat {} 2>/dev/null)\"", cita_remota(&huella).unwrap_or_else(|_| cita(&huella))));
    }
    pasos.join("; ")
}

/// Parsea la salida de 'orden_sonda_huellas' como pares 'clave=valor'.
pub fn parsear_sonda_huellas(salida: &str) -> std::collections::BTreeMap<String, String> {
    salida.lines().filter_map(|l| l.trim().split_once('=')).map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned())).collect()
}

/// Primer 'mayor.menor' con forma de versión en un texto libre (la línea de 'ldd --version').
/// SG-68 REV-06: ¿puede la 66 ejecutar un binario de una VM con esta glibc?
/// Solo si la VM es conocida y la 66 no va por detrás; ante la duda se compila en la 66.
pub fn glibc_vm_permite(vm: Option<(u32, u32)>, dev66: Option<(u32, u32)>) -> bool {
    matches!((vm, dev66), (Some(v), Some(d)) if d >= v)
}

/// COLABGLIBC: por qué la puerta de glibc no deja bajar el precompilar frío a Colab (`None` = pasa).
/// El `up` avisa el motivo: una denegación callada parecía un fallo del pool.
pub fn motivo_denegacion_colab(vm: Option<(u32, u32)>, dev66: Option<(u32, u32)>) -> Option<String> {
    if glibc_vm_permite(vm, dev66) { return None; }
    Some(match (vm, dev66) {
        (None, _) => "sin medida de la glibc de la VM de Colab".to_owned(),
        (Some((a, b)), None) => format!("la 66 no reportó su glibc (la VM tiene {a}.{b})"),
        (Some((a, b)), Some((c, d))) => format!("la VM tiene glibc {a}.{b} y la 66 {c}.{d}"),
    })
}

pub fn version_glibc(texto: &str) -> Option<(u32, u32)> {
    let mut hallada = None;
    let caracteres: Vec<char> = texto.chars().collect();
    let mut i = 0;
    while i < caracteres.len() {
        if !caracteres[i].is_ascii_digit() { i += 1; continue; }
        let mut j = i;
        while j < caracteres.len() && caracteres[j].is_ascii_digit() { j += 1; }
        if j + 1 < caracteres.len() && caracteres[j] == '.' && caracteres[j + 1].is_ascii_digit() {
            let mayor: String = caracteres[i..j].iter().collect();
            let mut k = j + 1;
            while k < caracteres.len() && caracteres[k].is_ascii_digit() { k += 1; }
            let menor: String = caracteres[j + 1..k].iter().collect();
            if let (Ok(a), Ok(b)) = (mayor.parse(), menor.parse()) { hallada = Some((a, b)); }
            i = k;
        } else {
            i = j.max(i + 1);
        }
    }
    hallada
}

/// Build del front en modo `build`, **sin** `cm-heavy`.
///
/// [por que sin candado] Son ~200 MB y segundos: si el front exigiera 6 GB libres, no se podría ni
/// reconstruir aunque el binario Rust ya estuviera compilado.
/// [por que sin el env del registro] `vite build` hornea lo que ve, y el `env` de la ficha lleva la
/// URL del proxy de dev, que desde el navegador del portátil no existe. Solo cuenta el `env K=V`
/// escrito en su propio argv.
pub fn orden_construir_front(dir_remoto: &str, dir_logs: &str, proyecto: &str, paso: &Argv, etiqueta: &str) -> String {
    let log = format!("{dir_logs}/construir-{etiqueta}-{proyecto}.log");
    let interno = format!("{PATH_NODE}cd {} && {}", cita(dir_remoto), crate::cita::unir(paso));
    format!(
        "mkdir -p {} && bash -lc {} >> {} 2>&1",
        cita(dir_logs), cita(&interno), cita(&log),
    )
}

/// Etiqueta del log de `npm ci`: el subdirectorio se vuelve un nombre plano.
fn etiqueta_npm(sub: &str) -> String {
    if sub == "." { "raiz".to_owned() } else {
        sub.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect()
    }
}

/// `npm ci` solo si cambió `package-lock.json`; la marca es su sha256 dentro de `node_modules`.
///
/// [por que la marca] `node_modules` no viaja por Mutagen: sin ella, cada `up` reinstalaría todo.
pub fn orden_npm_ci(dir_remoto: &str, dir_logs: &str, sub: &str, proyecto: &str) -> String {
    let dir = if sub == "." { dir_remoto.to_owned() } else { format!("{}/{}", dir_remoto.trim_end_matches('/'), sub) };
    let interno = format!(
        "{PATH_NODE}export npm_config_cache=\"$HOME/.local/share/npm-cache\"; set -eo pipefail; cd {}; h=$(sha256sum package-lock.json | cut -d' ' -f1); \
         if [ \"$(cat node_modules/.taller-lock-sha256 2>/dev/null)\" = \"$h\" ]; then echo 'npm ci: al dia'; \
         else npm ci && mkdir -p node_modules && echo \"$h\" > node_modules/.taller-lock-sha256; fi",
        cita(&dir),
    );
    let log = format!("{dir_logs}/npm-ci-{proyecto}-{}.log", etiqueta_npm(sub));
    format!(
        "mkdir -p {} && bash -lc {} >> {} 2>&1",
        cita(dir_logs), cita(&interno), cita(&log),
    )
}

/// Sonda HTTP a un puerto del taller: código 200 (y el marcador, si lo hay).
///
/// [por que se baja el cuerpo cuando hay marcador] Un 200 puede ser la API o una SPA vacía; sin el
/// marcador, el `up` daría verde con la página equivocada.
pub fn orden_sonda(puerto: u16, ruta: &str, marcador: Option<&str>) -> String {
    let url = cita(&format!("http://127.0.0.1:{puerto}{ruta}"));
    match marcador {
        None => format!("curl -s -o /dev/null -w '%{{http_code}}' --max-time 2 {url}"),
        Some(m) => format!(
            "t=$(mktemp); s=$(curl -s -o \"$t\" -w '%{{http_code}}' --max-time 2 {url}); \
             if [ \"$s\" = 200 ] && grep -qF -- {} \"$t\"; then echo 200; else echo 000; fi; rm -f \"$t\"",
            cita(m),
        ),
    }
}

/// ¿Está viva alguna de estas sesiones? Una línea con el nombre por cada una.
pub fn orden_sesiones_vivas(sesiones: &[String]) -> String {
    sesiones.iter()
        .map(|s| format!("if tmux has-session -t {} 2>/dev/null; then echo {}; fi", cita(s), cita(s)))
        .collect::<Vec<_>>().join("; ")
}

/// Dueño de cada puerto: `<puerto> <nuestro|ajeno|libre> <pid|-> <cmd>`.
///
/// [por que subir por el árbol de procesos] `ss` solo nombra al oyente: un puerto ocupado por otro
/// proceso daría «ya-arriba» y el probe respondería con la página ajena.
/// [por que sin pid visible → ajeno] Un oyente de otro usuario no se puede demostrar nuestro.
pub fn orden_duenos(proyecto: &str, puertos: &[u16], dir_remoto: &str) -> String {
    let mut lineas = vec![
        "dueno() {".to_owned(),
        "  p=$1; s=$2; dir=$3".to_owned(),
        "  linea=$(ss -ltnpH | grep -m1 \":$p \")".to_owned(),
        "  [ -z \"$linea\" ] && { echo \"$p libre - -\"; return; }".to_owned(),
        "  pid=$(echo \"$linea\" | grep -o \"pid=[0-9]*\" | cut -d= -f2)".to_owned(),
        "  [ -z \"$pid\" ] && { echo \"$p ajeno - (pid no visible)\"; return; }".to_owned(),
        "  cmd=$(tr \"\\0\" \" \" < /proc/$pid/cmdline 2>/dev/null | cut -c1-160)".to_owned(),
        "  pane=$(tmux display-message -p -t \"$s\" \"#{pane_pid}\" 2>/dev/null)".to_owned(),
        "  est=ajeno; x=$pid".to_owned(),
        "  while [ -n \"$x\" ] && [ \"$x\" -gt 1 ]; do".to_owned(),
        "    [ \"$x\" = \"$pane\" ] && { est=nuestro; break; }".to_owned(),
        "    x=$(sed \"s/.*) //\" /proc/$x/stat 2>/dev/null | cut -d\" \" -f2)".to_owned(),
        "  done".to_owned(),
        "  case \"$(readlink /proc/$pid/cwd 2>/dev/null)/ $cmd\" in *\"$dir\"/*) est=nuestro;; esac".to_owned(),
        "  echo \"$p $est $pid ${cmd:-(sin cmdline)}\"".to_owned(),
        "}".to_owned(),
    ];
    for p in puertos {
        lineas.push(format!("dueno {p} {} {}", cita(&sesion_tmux(proyecto, *p)), cita(dir_remoto)));
    }
    // sentinela-ok(shell-interpolado): cada dato va por `cita`; el texto es el programa, no un dato suelto.
    format!("bash -c {}", cita(&lineas.join("\n")))
}

/// Para una sesión: borra su registro y la mata, en ese orden.
///
/// [por que el registro primero] Si se matara antes, el vigilante podría recrearla entre las dos
/// órdenes y el `stop` no pararía nada.
pub fn orden_parar_sesion(dir_remoto: &str, proyecto: &str, puerto: u16) -> anyhow::Result<String> {
    let sesion = sesion_tmux(proyecto, puerto);
    Ok(format!(
        "rm -f {}; tmux send-keys -t {} C-c 2>/dev/null; sleep 2; tmux kill-session -t {} 2>/dev/null; true",
        cita_remota(&ruta_registro_con(dir_remoto, &sesion))?, cita(&sesion), cita(&sesion),
    ))
}

/// Puertos cuya sesión está viva y **no** corre bajo el bucle de supervisión.
///
/// [por que se pregunta a tmux y no al registro] El registro se borra en `stop`, pero no puede
/// mudar un proceso que sigue corriendo: una sesión arrancada antes de encender la bandera tiene
/// argv sin bucle y registro sobrante. Lo que se va a rearmar es lo que dice el argv real.
pub fn orden_sin_bucle(proyecto: &str, puertos: &[u16]) -> String {
    puertos.iter().map(|p| {
        let s = cita(&sesion_tmux(proyecto, *p));
        format!("if tmux has-session -t {s} 2>/dev/null; then tmux list-panes -t {s} -F '#{{pane_start_command}}' | grep -q supervisar || echo {p}; fi")
    }).collect::<Vec<_>>().join("; ")
}

/// Ejecutable de un paquete en el target: `<target>/debug/<bin>` (o `release`).
pub fn ruta_en_target(target: &str, bin: &str) -> String {
    format!("{}/debug/{bin}", target.trim_end_matches('/'))
}

#[cfg(test)]
mod pruebas {

    #[test]
    fn sg68_glibc_vm_permite_solo_si_la_66_no_va_por_detras() {
        assert!(super::glibc_vm_permite(Some((2, 39)), Some((2, 39))));
        assert!(super::glibc_vm_permite(Some((2, 39)), Some((2, 40))));
        assert!(!super::glibc_vm_permite(Some((2, 40)), Some((2, 39))));
        assert!(!super::glibc_vm_permite(None, Some((2, 39))));
        assert!(!super::glibc_vm_permite(Some((2, 39)), None));
    }

    #[test]
    fn v161_motivo_denegacion_colab_dice_por_que() {
        assert_eq!(super::motivo_denegacion_colab(Some((2, 39)), Some((2, 39))), None);
        assert_eq!(super::motivo_denegacion_colab(Some((2, 40)), Some((2, 39))).as_deref(), Some("la VM tiene glibc 2.40 y la 66 2.39"));
        assert_eq!(super::motivo_denegacion_colab(None, Some((2, 39))).as_deref(), Some("sin medida de la glibc de la VM de Colab"));
        assert_eq!(super::motivo_denegacion_colab(Some((2, 39)), None).as_deref(), Some("la 66 no reportó su glibc (la VM tiene 2.39)"));
    }
    use super::*;

    #[test]
    fn el_base64_es_el_estandar() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"PROYECTO TASKS"), "UFJPWUVDVE8gVEFTS1M=");
    }

    #[test]
    fn la_publicacion_es_atomica_y_citada() -> anyhow::Result<()> {
        let o = publicar_binarios("/var/tmp/glory-target/x_main/debug", "PROYECTO TASKS", &["api".into()])?;
        assert!(o.contains("cp '/var/tmp/glory-target/x_main/debug/api' \"$HOME/taller/_bin/PROYECTO-TASKS/.api.tmp\""));
        assert!(o.contains("mv -f \"$HOME/taller/_bin/PROYECTO-TASKS/.api.tmp\" \"$HOME/taller/_bin/PROYECTO-TASKS/api\""));
        Ok(())
    }

    #[test]
    fn sg71_dir_bin_y_supervisar_derivan_de_dir_remoto() -> anyhow::Result<()> {
        assert_eq!(dir_bin_remoto("~/taller"), DIR_BIN);
        assert_eq!(dir_supervisar_remoto("~/taller"), DIR_SUPERVISAR);
        assert_eq!(dir_bin_remoto("/home/dev/xyz/"), "/home/dev/xyz/_bin");
        assert!(dir_supervisar_remoto("/home/dev/xyz").contains(".local/share/xyz/supervisar"));
        let ruta = ruta_bin_remota_con("/home/dev/xyz", "P", "api")?;
        assert!(ruta.contains("xyz/_bin"), "{ruta}");
        assert!(!ruta.contains("taller/_bin"), "{ruta}");
        Ok(())
    }

    #[test]
    fn un_nombre_de_binario_con_barra_no_pasa() {
        assert!(ruta_bin_remota("x", "../evil").is_err());
        assert!(ruta_bin_remota("x", "api").is_ok());
    }

    #[test]
    fn el_boton_cargo_va_bajo_el_candado() {
        let mut env = std::collections::BTreeMap::new();
        env.insert("PORT".to_owned(), "3100".to_owned());
        let o = orden_precompilar("~/taller/x", "~/taller/x/logs", "/var/tmp/t", "x", &vec!["cargo".into(), "build".into()], &env, "/usr/local/bin/cm-heavy", false);
        assert!(o.contains("/usr/local/bin/cm-heavy cargo build"), "{o}");
        let npm = orden_precompilar("~/taller/x", "~/taller/x/logs", "/var/tmp/t", "x", &vec!["npm".into(), "run".into(), "build".into()], &env, "cm-heavy", false);
        assert!(!npm.contains("cm-heavy npm"));
    }

    #[test]
    fn el_registro_va_a_la_carpeta_del_taller_y_no_a_la_del_proyecto() -> anyhow::Result<()> {
        let env = std::collections::BTreeMap::new();
        let boton = vec!["npm".to_owned(), "run".to_owned(), "dev".to_owned()];
        let o = orden_up("/home/dev/taller/WANDORI-OS", "/home/dev/taller", "/home/dev/taller/_logs/WANDORI-OS", "/var/tmp/t", "WANDORI-OS", 3177, &boton, &env, true)?;
        assert!(o.contains("$HOME/.local/share/taller/supervisar/dev-WANDORI-OS-3177.sh"), "{o}");
        assert!(!o.contains(".local/share/WANDORI-OS/supervisar"), "{o}");
        Ok(())
    }

    #[test]
    fn el_registro_del_vigilante_no_necesita_escapes() {
        let c = contenido_registro("PROYECTO TASKS", 3100, "dev-PROYECTO-TASKS-3100", "~/taller/x", "bash -lc 'a b'");
        for linea in c.lines().filter(|l| !l.starts_with('#')) {
            assert!(linea.contains('\'') && linea.matches('\'').count() == 2, "{linea}");
        }
        assert!(c.contains("UFJPWUVDVE8gVEFTS1M="));
    }

    #[test]
    fn la_sonda_agrupada_pide_huellas_y_se_parsea() {
        let o = orden_sonda_huellas("~/taller/x", "/var/tmp/t", "PROYECTO TASKS", &["api".into()], Some("frontend/dist"));
        assert!(o.contains("bin0_existe="), "{o}");
        assert!(o.contains("bin0_huella="), "{o}");
        assert!(o.contains("front_huella="), "{o}");
        assert!(o.contains("target_frio="), "{o}");
        let m = parsear_sonda_huellas("rustc=rustc 1.85\nbin0_existe=1\nbasura\n");
        assert_eq!(m.get("bin0_existe").map(String::as_str), Some("1"));
        assert_eq!(m.get("rustc").map(String::as_str), Some("rustc 1.85"));
        assert_eq!(version_glibc("ldd (Debian GLIBC 2.36-9+deb12u13) 2.36"), Some((2, 36)));
        assert_eq!(version_glibc("sin versión"), None);
    }

    #[test]
    fn sin_incremental_solo_cuando_se_pide() {
        let env = std::collections::BTreeMap::new();
        let argv = vec!["cargo".into(), "build".into()];
        let si = orden_precompilar("~/taller/x", "~/taller/x/logs", "/var/tmp/t", "x", &argv, &env, "cm-heavy", true);
        assert!(si.contains("CARGO_INCREMENTAL=0"), "{si}");
        let no = orden_precompilar("~/taller/x", "~/taller/x/logs", "/var/tmp/t", "x", &argv, &env, "cm-heavy", false);
        assert!(!no.contains("CARGO_INCREMENTAL"), "{no}");
    }

    #[test]
    fn la_sonda_sin_marcador_solo_pide_codigo() {
        let o = orden_sonda(3100, "/", None);
        assert!(o.contains("curl -s -o /dev/null"), "{o}");
        let con = orden_sonda(3100, "/health", Some("<title>x"));
        assert!(con.contains("grep -qF -- '<title>x'"), "{con}");
    }
}
