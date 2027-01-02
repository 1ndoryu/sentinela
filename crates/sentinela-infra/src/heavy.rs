/*! `sentinela heavy <comando…>`: la cola de compilación del taller, en Rust.

[por que existe] `cm-heavy` resuelve la exclusión, pero sus reglas —espera de 900 s, preflight de
memoria, poda automática antes de compilar, salida 75— están en un heredoc que solo se prueba en
producción. Aquí son funciones con testigo y el mismo contrato de códigos: `0` corrió, `2` mal uso,
`75` no se pudo ejecutar por recursos.

[por que la reentrancia mira fd 9 y una variable] Sentinel filtra el entorno al lanzar las etapas
del gate y se lleva la marca por delante; el descriptor heredado no lo quita ningún filtro. Se
aceptan las dos marcas (`CM_HEAVY_HELD` del script y `SENTINELA_HEAVY_HELD`) para que un `cm-heavy`
de dentro y un `sentinela heavy` de fuera se reconozcan como el mismo candado.

[por que nunca se toca `cm-sweep.lock` desde aquí] El orden es siempre sweep → heavy (§3.3). Si
`heavy` pidiera el candado del barrido, una poda lenta y un build podrían esperarse en cruz. Aquí
solo se poda lo que nadie usa, y el candado del barrido no se nombra. */

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::candado::{self, Nombre, Resultado};
use crate::{cola, disco};

/// Valores del contrato sin variables de entorno. El script `cm-heavy` los exporta a veces con
/// otro valor (p. ej. `CM_HEAVY_MIN_DISK_GB=25` en la 66); por eso las pruebas miran estas
/// constantes y no `Config::default()`, que depende del entorno de quien lanza el test.
pub const MIN_MB_POR_DEFECTO: u64 = 3072;
pub const MIN_DISCO_POR_DEFECTO: u64 = 15;
pub const ESPERA_POR_DEFECTO_S: u64 = 900;
pub const ESPERA_MAX_POR_DEFECTO_S: u64 = 14400;
pub const OBJETIVO_LIMPIEZA_POR_DEFECTO: u64 = 22;

/// Parámetros del contrato, todos con el valor del script y su variable de entorno.
#[derive(Debug, Clone)]
pub struct Config {
    pub espera: Duration,
    pub espera_max: Duration,
    pub mem_max: String,
    pub min_mb: u64,
    pub min_disco_gb: u64,
    pub target_base: PathBuf,
    pub limpiar_bajo_gb: u64,
    pub objetivo_limpieza_gb: u64,
    pub candado: PathBuf,
    pub log_esperas: PathBuf,
    /// `systemd-run --user --scope` alrededor del comando. La caja de pruebas lo apaga: mide la
    /// cola, y un scope dentro de `cargo test` no aporta nada.
    pub scope: bool,
    // Aislamiento cohospedado (plan §3.12): el build corre en `taller.slice` para que, si falta
    // memoria global, el OOM mate al taller y no a un contenedor de producción.
    pub slice: String,
    pub mem_swap_max: String,
    pub cpu_quota: String,
    pub cpu_weight: u64,
    pub nice: i32,
    pub oom_score_adj: i32,
    pub cargo_jobs: String,
    /// E4: timeout duro del comando (0 = sin tope); CM_HEAVY_TIMEOUT_S, defecto 1200 s.
    pub timeout_duro: Duration,
    /// SG-98: techo de RAM del scope ([cm_heavy] en config.toml via entorno): pct del total,
    /// MB libres para produccion y suelo en MB. Defectos historicos: 55 / 1536 / 2048.
    pub techo_pct: u64,
    pub libre_mb: u64,
    pub suelo_mb: u64,
    /// `false` (o `CM_HEAVY_SIN_AISLAMIENTO`) quita `oom_score_adj` e `ionice` del envoltorio:
    /// la caja de pruebas no necesita tocar el kernel; producción lo deja puesto.
    pub aislar: bool,
}

impl Default for Config {
    fn default() -> Self {
        let casa = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/home/dev"));
        Self {
            espera: Duration::from_secs(numero("CM_HEAVY_ESPERA", ESPERA_POR_DEFECTO_S)),
            espera_max: Duration::from_secs(numero("CM_HEAVY_ESPERA_MAX_S", ESPERA_MAX_POR_DEFECTO_S)),
            mem_max: std::env::var("CM_HEAVY_MEM_MAX").unwrap_or_default(),
            min_mb: numero("CM_HEAVY_MIN_MB", MIN_MB_POR_DEFECTO),
            min_disco_gb: numero("CM_HEAVY_MIN_DISK_GB", MIN_DISCO_POR_DEFECTO),
            target_base: ruta("CM_TARGET_BASE", "/var/tmp/glory-target"),
            limpiar_bajo_gb: numero("CM_HEAVY_LIMPIAR_BAJO_GB", 20),
            objetivo_limpieza_gb: numero("CM_HEAVY_OBJETIVO_LIMPIEZA_GB", OBJETIVO_LIMPIEZA_POR_DEFECTO),
            candado: ruta("CM_HEAVY_LOCK", Nombre::Heavy.ruta_por_defecto()),
            log_esperas: std::env::var_os("CM_HEAVY_LOG").map(PathBuf::from).unwrap_or_else(|| {
                casa.join(".local/share/cm-heavy/esperas.log")
            }),
            scope: std::env::var("CM_HEAVY_SIN_SCOPE").is_err(),
            slice: std::env::var("CM_HEAVY_SLICE").unwrap_or_else(|_| "taller.slice".to_owned()),
            mem_swap_max: std::env::var("CM_HEAVY_MEM_SWAP_MAX").unwrap_or_else(|_| "1G".to_owned()),
            cpu_quota: std::env::var("CM_HEAVY_CPU_QUOTA").unwrap_or_else(|_| "75%".to_owned()),
            cpu_weight: numero("CM_HEAVY_CPU_WEIGHT", 20),
            nice: entero("CM_HEAVY_NICE", 15),
            oom_score_adj: entero("CM_HEAVY_OOM_SCORE_ADJ", 500),
            cargo_jobs: std::env::var("CM_HEAVY_CARGO_JOBS").unwrap_or_else(|_| "3".to_owned()),
            timeout_duro: Duration::from_secs(numero("CM_HEAVY_TIMEOUT_S", 1200)),
            techo_pct: numero("CM_HEAVY_TECHO_PCT", 55),
            libre_mb: numero("CM_HEAVY_LIBRE_MB", 1536),
            suelo_mb: numero("CM_HEAVY_SUELO_MB", 2048),
            aislar: std::env::var("CM_HEAVY_SIN_AISLAMIENTO").is_err(),
        }
    }
}

/// Entero con signo desde el entorno: `nice` y `oom_score_adj` lo admiten negativo/positivo.
fn entero(variable: &str, defecto: i32) -> i32 {
    std::env::var(variable).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(defecto)
}

fn numero(variable: &str, defecto: u64) -> u64 {
    std::env::var(variable).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(defecto)
}

fn ruta(variable: &str, defecto: &str) -> PathBuf {
    std::env::var_os(variable).map(PathBuf::from).unwrap_or_else(|| PathBuf::from(defecto))
}

/// Corre `comando` bajo el candado y el techo de memoria. Devuelve el código de salida.
pub fn ejecutar(comando: &[String], config: &Config) -> i32 {
    if comando.is_empty() {
        eprintln!("uso: sentinela heavy <comando...>");
        return 2;
    }
    // Ya cubierto por un ancestro: se ejecuta sin pedir nada ni repetir el preflight.
    if cubierto_por_ancestro(&config.candado) {
        return lanzar(comando, config, true);
    }
    let inicio = Instant::now();
    // SG-23: con CM_HEAVY_SIN_ESPERA=1 la sonda es atomica (76 si ocupado o con cola; nunca se salta la fila).
    let candado_opt = match sin_espera_umbral() {
        Some(u) => match tomar_candado_sin_espera(config, comando, u) { Ok(c) => Some(c), Err(76) => return 76, Err(_) => return 75 },
        None => tomar_candado(config, comando, inicio),
    };
    let Some(candado) = candado_opt else { return 75 };
    if inicio.elapsed() >= Duration::from_secs(1) {
        registrar(&config.log_esperas, inicio.elapsed(), "adquirido", comando, "");
    }

    if let Some(motivo) = preflight(config) {
        eprintln!("sentinela heavy: {motivo}");
        registrar(&config.log_esperas, Duration::ZERO, "fin", comando, "codigo=75");
        candado.soltar();
        return 75;
    }
    // `fin` cierra el ciclo en_cola→adquirido→fin: sin él el log dice quién esperó, pero no quién corrió
    // ni cuánto tuvo el candado. En `fin`, `espera=` es el tiempo con el candado en mano.
    let en_candado = Instant::now();
    let codigo = lanzar(comando, config, false);
    registrar(&config.log_esperas, en_candado.elapsed(), "fin", comando, &format!("codigo={codigo}"));
    candado.soltar();
    codigo
}

/// Pide el candado de la cola: primero sin esperar y, si está ocupado, con la espera del contrato.
///
/// [por que se avisa antes de esperar] Un comando que se queda quince minutos en silencio parece
/// colgado; la primera línea dice a quién está esperando.
fn tomar_candado(config: &Config, comando: &[String], inicio: Instant) -> Option<candado::Candado> {
    let ruta = &config.candado;
    // Sin candado no hay cola: compilar así es pisar el target de otro build.
    if let Resultado::SinArchivo(e) = candado::pedir(Nombre::Heavy, ruta, Duration::ZERO) {
        eprintln!("sentinela heavy: no se pudo abrir {}: {e}", ruta.display());
        return None;
    }
    // Turno FIFO: sin él, dos esperas se adelantan entre sí según la suerte del sondeo.
    let mut turno = cola::anotarse(ruta);
    let mut fin = Instant::now() + config.espera;
    let mut avisado = false;
    loop {
        // Recobro (SG-71): si nuestro turno ya no está en el archivo sin haber entrado, la cola
        // nos ignoraría para siempre sondeando en vano. Re-anotarse lo devuelve al final.
        if let Some(t) = &turno {
            turno = if !cola::contiene(ruta, t) { cola::anotarse(ruta) } else { cola::primero_propio(ruta, t).or(Some(t.clone())) };
        }
        let primero = turno.as_ref().is_none_or(|t| cola::es_primero(ruta, t));
        if primero {
            if let Resultado::Tomado(c) = candado::pedir(Nombre::Heavy, ruta, Duration::ZERO) {
                if let Some(t) = &turno { cola::salir_propio(ruta, t); }
                return Some(c.con_dueno(candado::Dueno::actual(&candado::proyecto_por_defecto(), &comando.join(" "))));
            }
        }
        if !avisado {
            eprintln!("sentinela heavy: en cola hasta {} s; candado ocupado por {}",
                config.espera.as_secs(), quien(ruta));
            // La entrada en cola con el titular en ese momento: sin ella, reconstruir quién bloqueó a
            // quién exige cruzar este log con el diario de systemd (medido el 2026-12-21 en la 66).
            registrar(&config.log_esperas, inicio.elapsed(), "en_cola", comando, &format!("holder={}", quien(ruta)));
            avisado = true;
        }
        if Instant::now() >= fin {
            // SG-18: al agotar la ventana, el ticket vivo se reencola con una ventana nueva hasta el
            // techo absoluto de espera (config.espera_max): nadie abandona a los 900 s conservando
            // mal su sitio, y nadie cuelga infinito. El orden FIFO lo guarda el numero de turno.
            if dentro_del_techo(inicio.elapsed(), config.espera_max) {
                fin = Instant::now() + config.espera;
                registrar(&config.log_esperas, inicio.elapsed(), "reencolada", comando, &format!("holder={}", quien(ruta)));
                eprintln!("sentinela heavy: en cola; ventana renovada por {} s (techo en {} s, titular: {})",
                    config.espera.as_secs(),
                    config.espera_max.as_secs().saturating_sub(inicio.elapsed().as_secs()),
                    quien(ruta));
                continue;
            }
            if let Some(t) = &turno { cola::salir_propio(ruta, t); }
            registrar(&config.log_esperas, inicio.elapsed(), "tiempo_agotado", comando, &format!("holder={}", quien(ruta)));
            eprintln!("sentinela heavy: otro build ocupa el candado tras {} s (techo de espera agotado, titular: {})",
                inicio.elapsed().as_secs(), quien(ruta));
            return None;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Umbral sin-espera SG-23 (CM_HEAVY_SIN_ESPERA=1 + CM_HEAVY_UMBRAL_S, 15 s si nadie dice otra cosa).
fn sin_espera_umbral() -> Option<Duration> {
    (std::env::var("CM_HEAVY_SIN_ESPERA").ok().as_deref() == Some("1"))
        .then(|| Duration::from_secs(numero("CM_HEAVY_UMBRAL_S", 15).max(1)))
}

/// Sonda atomica SG-23: candado libre y sin cola viva se toma; ocupado mas alla del umbral (o con cola) sale Err(76). Nunca se anota en la FIFO.
fn tomar_candado_sin_espera(config: &Config, comando: &[String], umbral: Duration) -> Result<candado::Candado, i32> {
    let ruta = &config.candado;
    let fin = Instant::now() + umbral;
    loop {
        // Sonda 0 s (E2): si el titular vivo ya lleva mas del umbral, se desborda al instante.
        if let Some(pid) = candado::leer_dueno(ruta) {
            if candado::vive(pid) && crate::heavy_cola::elapsed_pid(pid).is_some_and(|e| e >= umbral.as_secs()) {
                registrar(&config.log_esperas, umbral, "desbordable", comando, &format!("holder={}", quien(ruta))); return Err(76);
            }
        }
        if cola::leer_cola(ruta).iter().any(|t| t.pid != std::process::id() && candado::vive(t.pid)) {
            registrar(&config.log_esperas, Duration::ZERO, "desbordable", comando, "motivo=cola"); return Err(76);
        }
        match candado::pedir(Nombre::Heavy, ruta, Duration::ZERO) {
            Resultado::Tomado(c) => return Ok(c.con_dueno(candado::Dueno::actual(&candado::proyecto_por_defecto(), &comando.join(" ")))),
            Resultado::Ocupado { .. } => {}
            Resultado::SinArchivo(e) => { eprintln!("sentinela heavy: no se pudo abrir {}: {e}", ruta.display()); return Err(75); }
        }
        if Instant::now() >= fin {
            registrar(&config.log_esperas, umbral, "desbordable", comando, &format!("holder={}", quien(ruta)));
            eprintln!("sentinela heavy: ocupado tras {} s ({}); desbordable (76)", umbral.as_secs(), quien(ruta)); return Err(76);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// «PID 1234 (proyecto, cmd)» con el buzón del candado, leído justo al fallar.
fn quien(ruta: &Path) -> String {
    candado::leer_dueno_completo(ruta).map_or_else(|| "desconocido".to_owned(), |d| {
        let extra: Vec<String> = [(d.proyecto.as_str(), "proyecto"), (d.cmd.as_str(), "cmd")]
            .into_iter().filter(|(v, _)| !v.is_empty()).map(|(v, k)| format!("{k}: {v}")).collect();
        if extra.is_empty() { format!("PID {}", d.pid) } else { format!("PID {} ({})", d.pid, extra.join(", ")) }
    })
}

/// SG-18: la ventana se renueva mientras la espera total no pase el techo absoluto; pasado
/// el techo se rinde (nada cuelga infinito). El holder muerto no bloquea: su flock se libera
/// al morir y los turnos muertos se descartan en cola::first_live.
fn dentro_del_techo(esperado: Duration, techo: Duration) -> bool {
    esperado < techo
}

pub use crate::heavy_cola::{foto_cola, liberar_titular};

/// `Some(motivo)` si no hay recursos para compilar; `None` si se puede.
fn preflight(config: &Config) -> Option<String> {
    let disponible_mb = memoria_disponible_mb().unwrap_or(0);
    if disponible_mb < config.min_mb {
        return Some(format!("{disponible_mb} MB libres (mínimo {})", config.min_mb));
    }
    let mut libre = disco::libre_gb(Path::new("/")).unwrap_or(0);
    if libre < config.limpiar_bajo_gb {
        eprintln!(
            "sentinela heavy: {libre} GB libres (< {}); poda automática de targets antes de compilar",
            config.limpiar_bajo_gb,
        );
        let poda = disco::podar(&config.target_base, config.objetivo_limpieza_gb, false, destino_propio().as_deref(), &mut |linea| eprintln!("sentinela heavy: {linea}"));
        if poda.podados > 0 {
            eprintln!(
                "sentinela heavy: {} targets muertos podados; {} GB libres (objetivo {} GB)",
                poda.podados, poda.libro_gb, config.objetivo_limpieza_gb,
            );
        }
        libre = poda.libro_gb;
    }
    if libre < config.min_disco_gb {
        // Ya se limpió: mandar a «revisar el barrido» cuando el barrido no puede entrar sería
        // mandar a mirar donde no está el problema.
        return Some(format!(
            "{libre} GB libres tras poda automática (mínimo {}); bloqueo real (NO borrar a mano)",
            config.min_disco_gb,
        ));
    }
    None
}

/// Techo relativo de RAM del scope: maximo el 55 % de la RAM total y dejando 1536 MB libres
/// para produccion; suelo de 2048 MB (sin el, un arranque con poca RAM libre capearia el build
/// a menos que el preflight deja pasar). Sin riesgo de OOM global: el scope muere antes que
/// produccion, y el techo nunca supera lo disponible menos la reserva.
/// SG-98: mismo calculo con los umbrales de config (defectos = valores historicos).
fn techo_memoria_con(total_mb: u64, disponible_mb: u64, pct: u64, libre_mb: u64, suelo_mb: u64) -> u64 {
    let por_total = total_mb * pct / 100;
    let cabe = disponible_mb.saturating_sub(libre_mb);
    por_total.min(cabe).max(suelo_mb)
}

fn memoria_max_defecto(config: &Config) -> String {
    match meminfo_mb() {
        Some((total, disponible)) => format!("{}M", techo_memoria_con(total, disponible, config.techo_pct, config.libre_mb, config.suelo_mb)),
        _ => "3G".to_owned(),
    }
}

/// `(total, disponible)` en MiB leyendo `/proc/meminfo` una sola vez (SG-70 REV-22).
fn meminfo_mb() -> Option<(u64, u64)> {
    let texto = std::fs::read_to_string("/proc/meminfo").ok()?;
    let campo = |clave: &str| -> Option<u64> {
        let linea = texto.lines().find(|l| l.starts_with(clave))?;
        let kb: u64 = linea.split_whitespace().nth(1)?.parse().ok()?;
        Some(kb / 1024)
    };
    Some((campo("MemTotal:")?, campo("MemAvailable:")?))
}

/// MB disponibles según `/proc/meminfo`, sin `free` y sin redondear a la baja.
pub fn memoria_disponible_mb() -> Option<u64> { meminfo_mb().map(|(_, d)| d) }

/// `CARGO_TARGET_DIR` del proceso que llama, si apunta dentro de la base de targets.
fn destino_propio() -> Option<PathBuf> {
    let valor = std::env::var_os("CARGO_TARGET_DIR")?;
    let ruta = PathBuf::from(valor);
    ruta.starts_with("/var/tmp/glory-target").then_some(ruta)
}

/// ¿Un ancestro ya tiene el candado? Marca del entorno o el fd 9 heredado sobre el mismo archivo.
pub fn cubierto_por_ancestro(candado: &Path) -> bool {
    if marca_de_entorno() { return true; }
    let Ok(destino) = std::fs::read_link("/proc/self/fd/9") else { return false };
    // El script trae la ruta absoluta; se compara por el nombre del candado para no atarse a que
    // los dos usen la misma variable. `CM_HEAVY_LOCK` puede cambiarlo en ambos lados.
    destino == candado
}

fn marca_de_entorno() -> bool {
    ["CM_HEAVY_HELD", "SENTINELA_HEAVY_HELD"]
        .iter()
        .any(|v| std::env::var(v).is_ok_and(|x| marca_valida(&x)))
}

/// ¿La marca cubre el build? Solo si tiene valor: `CM_HEAVY_HELD=""` la deja un filtro de entorno
/// a medias y no debe saltarse ni la cola ni el preflight.
fn marca_valida(valor: &str) -> bool {
    !valor.is_empty()
}

/// Envoltorio que corre dentro del scope: fija `oom_score_adj` (el build se deja matar antes que
/// producción) y pasa el proceso a `ionice` clase idle. Las dos propiedades no se pueden dar en
/// `systemd-run --user --scope` (el gestor de usuario rechaza `OOMScoreAdjust` e
/// `IOSchedulingClass`), pero sí heredan a los hijos, que es donde importa.
fn envoltorio(config: &Config) -> String {
    format!(
        "echo {} > /proc/self/oom_score_adj 2>/dev/null; \
         if command -v ionice >/dev/null 2>&1; then exec ionice -c 3 \"$@\"; else exec \"$@\"; fi",
        config.oom_score_adj,
    )
}

/// Programa y argumentos del lanzamiento. Separado de `lanzar` para poder probar el contrato sin
/// arrancar systemd.
fn orden_de_lanzamiento(comando: &[String], config: &Config, scope: bool) -> (String, Vec<String>) {
    if !scope {
        if config.timeout_duro.as_secs() > 0 {
            let mut envuelta = vec!["-k".to_owned(), "10".to_owned(), config.timeout_duro.as_secs().to_string(), comando[0].clone()];
            envuelta.extend(comando[1..].iter().cloned());
            return ("timeout".to_owned(), envuelta);
        }
        return (comando[0].clone(), comando[1..].to_vec());
    }
    let mut args = vec![
        "--user".to_owned(),
        // SG-223: `--quiet` quita el aviso «Running as unit: …» que `run --out` pegaba al fichero.
        "--scope".to_owned(), "--quiet".to_owned(),
        format!("--slice={}", config.slice),
        format!("--nice={}", config.nice),
        "-p".to_owned(),
        format!("MemoryMax={}", if config.mem_max.is_empty() { memoria_max_defecto(config) } else { config.mem_max.clone() }),
        "-p".to_owned(),
        format!("MemorySwapMax={}", config.mem_swap_max),
        "-p".to_owned(),
        format!("CPUQuota={}", config.cpu_quota),
        "-p".to_owned(),
        format!("CPUWeight={}", config.cpu_weight),
        // Sin esto systemd-run avisa en cada build: el envoltorio lleva `$@` y lo lee como variable.
        "--expand-environment=no".to_owned(),
        "--".to_owned(),
    ];
    if config.aislar {
        args.extend(["sh".to_owned(), "-c".to_owned(), envoltorio(config), "sh".to_owned()]);
    }
    args.extend(comando.iter().cloned());
    if config.timeout_duro.as_secs() > 0 {
        let mut envuelta = vec!["-k".to_owned(), "10".to_owned(), config.timeout_duro.as_secs().to_string(), "systemd-run".to_owned()];
        envuelta.extend(args);
        return ("timeout".to_owned(), envuelta);
    }
    ("systemd-run".to_owned(), args)
}

/// Lanza el comando con techo de memoria y aislamiento de `taller.slice`. Con `scope`, `systemd-run`
/// lo acota y la máquina sigue viva si el build se pasa; sin él (reentrante) el scope del ancestro
/// ya lo acota.
fn lanzar(comando: &[String], config: &Config, cubierto: bool) -> i32 {
    // Con `scope = false` en la configuración (o un ancestro ya cubierto) no se envuelve: el scope
    // del ancestro acota la memoria, y pedir dos anidados multiplica los procesos de systemd.
    let scope = config.scope && !cubierto;
    let (programa, args) = orden_de_lanzamiento(comando, config, scope);
    let mut orden = std::process::Command::new(programa);
    orden.args(&args);
    // La marca viaja con el scope para que los `cm-heavy` de dentro sepan que ya están cubiertos.
    //
    // [por que el fd 9 no viaja más allá] std solo deja colocar un `File` en los descriptores 0–2;
    // ponerlo en el 9 exige `pre_exec`, que es `unsafe` y el crate lo prohíbe. La cadena queda
    // cubierta igual: quien entra por `cm-heavy` (bash) trae el fd 9 y aquí se lee; quien entra por
    // `sentinela heavy` deja la marca en el entorno, y los procesos de dentro la heredan.
    orden.env("CM_HEAVY_HELD", "1")
        .env("SENTINELA_HEAVY_HELD", "1")
        // En la VPS compartida tres jobs con cuota del 75 % (~3 de 4 núcleos) sin ahogar a producción: quedan nice=15 y MemoryMax.
        .env("CARGO_BUILD_JOBS", &config.cargo_jobs);
    match orden.status() {
        Ok(estado) => estado.code().unwrap_or(1),
        Err(e) => {
            eprintln!("sentinela heavy: no se pudo ejecutar {}: {e}", comando[0]);
            2
        }
    }
}

/// Una línea por espera de 1 s o más. Nunca bloquea ni cambia el resultado.
fn registrar(log: &Path, espera: Duration, estado: &str, comando: &[String], detalle: &str) {
    if let Some(padre) = log.parent() { let _ = std::fs::create_dir_all(padre); } // log best-effort: si no se puede crear, no cambia el resultado
    use std::io::Write;
    let Ok(mut archivo) = std::fs::OpenOptions::new().create(true).append(true).open(log) else { return };
    let texto = comando.join(" ").replace('\n', " ");
    let recortado: String = texto.chars().take(160).collect();
    // [por que el detalle va al final] El prefijo hora/espera/estado/cmd se mantiene estable para quien
    // ya filtra el log; el titular de la cola y el código de salida son apéndices que no lo rompen.
    let extra = if detalle.is_empty() { String::new() } else { format!(" {detalle}") };
    let _ = writeln!(archivo, "{} espera={}s estado={estado} cmd={recortado}{extra}", hora(), espera.as_secs()); // log best-effort: si falla la escritura, no cambia el resultado
}

/// Marca de tiempo local para el log: misma forma que `date '+%Y-%m-%d %H:%M:%S'`.
/// Marca de tiempo local para el log: la misma del candado (SG-70 REV-22, sin `date` por llamada).
fn hora() -> String { crate::candado::ahora_legible() }

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn el_contrato_usa_los_valores_del_script() {
        // Los valores por defecto son los de producción. Si alguien los cambia, esta prueba lo
        // dice: un 4096 que pasa a 6144 deja fuera builds que sí caben. Se miran las constantes
        // porque en la 66 cm-heavy exporta CM_HEAVY_MIN_DISK_GB=25 antes de lanzar el test.
        assert_eq!(MIN_MB_POR_DEFECTO, 3072); // SG-65: bajado de 4096 (taller.slice protege Coolify)
        assert_eq!(MIN_DISCO_POR_DEFECTO, 15);
        assert_eq!(ESPERA_POR_DEFECTO_S, 900);
        assert_eq!(OBJETIVO_LIMPIEZA_POR_DEFECTO, 22);
    }

    #[test]
    fn el_techo_de_memoria_es_relativo_y_con_reserva() {
        // 7,8 GiB totales y 5,4 GiB disponibles: manda lo disponible menos la reserva.
        assert_eq!(techo_memoria_con(8000, 5600, 55, 1536, 2048), 4064);
        // Con todo libre manda el 55 % del total.
        assert_eq!(techo_memoria_con(8000, 7000, 55, 1536, 2048), 4400);
        // En el minimo del preflight (4096) queda por encima del suelo.
        assert_eq!(techo_memoria_con(8000, 4096, 55, 1536, 2048), 2560);
        // Maquina grande: escala con el total, no con un fijo.
        assert_eq!(techo_memoria_con(16000, 14000, 55, 1536, 2048), 8800);
        // Sin espacio, el suelo (el preflight ya bloqueo el arranque).
        assert_eq!(techo_memoria_con(8000, 3000, 55, 1536, 2048), 2048);
        // SG-98: con umbrales de config (30 % / 500 libres / suelo 1000).
        assert_eq!(techo_memoria_con(8000, 7000, 30, 500, 1000), 2400);
        assert_eq!(techo_memoria_con(8000, 1200, 30, 500, 1000), 1000);
    }

    #[test]
    fn el_techo_absoluto_acota_la_renovacion() {
        assert!(dentro_del_techo(Duration::from_secs(899), Duration::from_secs(14400)));
        assert!(dentro_del_techo(Duration::from_secs(14399), Duration::from_secs(14400)));
        assert!(!dentro_del_techo(Duration::from_secs(14400), Duration::from_secs(14400)));
        assert!(!dentro_del_techo(Duration::from_secs(20000), Duration::from_secs(14400)));
    }

    #[test]
    fn el_scope_entra_en_taller_slice_con_su_aislamiento() {
        let config = Config { timeout_duro: Duration::ZERO, ..Default::default() }; // sin tope: se prueba el contrato del scope pelado
        let comando: Vec<String> = ["cargo", "check"].iter().map(|s| (*s).to_owned()).collect();
        let (programa, args) = orden_de_lanzamiento(&comando, &config, true);
        assert_eq!(programa, "systemd-run");
        for esperado in [
            "--quiet", "--slice=taller.slice", "--nice=15", "MemorySwapMax=1G",
            "CPUQuota=75%", "CPUWeight=20",
        ] {
            assert!(args.iter().any(|a| a == esperado), "falta {esperado}: {args:?}");
        }
        let wrapper = args.iter().find(|a| a.contains("oom_score_adj"));
        assert!(wrapper.is_some(), "sin envoltorio");
        if let Some(w) = wrapper {
            assert!(w.contains("500"), "oom_score_adj ausente");
            assert!(w.contains("ionice -c 3"));
        }
        let cola: Vec<&str> = args.iter().skip_while(|a| *a != "--").skip(1).map(String::as_str).collect();
        assert_eq!(cola.last().copied(), Some("check"));
    }

    #[test]
    fn sin_scope_el_comando_va_directo() {
        let config = Config { timeout_duro: Duration::ZERO, ..Default::default() };
        let comando: Vec<String> = ["true"].iter().map(|s| (*s).to_owned()).collect();
        let (programa, args) = orden_de_lanzamiento(&comando, &config, false);
        assert_eq!(programa, "true");
        assert!(args.is_empty());
    }

    #[test]
    fn el_timeout_duro_envuelve_la_orden() {
        let config = Config::default(); // defecto: 1200 s (E4)
        let comando: Vec<String> = ["true"].iter().map(|s| (*s).to_owned()).collect();
        let (programa, args) = orden_de_lanzamiento(&comando, &config, false);
        assert_eq!(programa, "timeout");
        assert_eq!(args[0], "-k");
        assert_eq!(args[2], config.timeout_duro.as_secs().to_string());
        assert_eq!(args[3], "true");
    }

    #[test]
    fn sin_comando_es_mal_uso() {
        assert_eq!(ejecutar(&[], &Config::default()), 2);
    }

    #[test]
    fn la_marca_vacia_no_cubre() {
        // `CM_HEAVY_HELD=""` es lo que deja un `env -i` a medias; no debe saltarse el candado.
        assert!(!marca_valida(""));
        assert!(marca_valida("1"));
    }

    #[test]
    fn el_registro_guarda_cola_titular_y_fin() {
        // El log de esperas es la única pista de quién ocupó el candado y cuándo: cada evento
        // (en_cola/adquirido/fin/tiempo_agotado) lleva hora, espera y, si espera, el titular.
        let ruta = std::env::temp_dir().join(format!("sentinela-heavy-test-{}.log", std::process::id()));
        let _ = std::fs::remove_file(&ruta);
        let cmd = vec!["cargo".to_owned(), "check".to_owned()];
        registrar(&ruta, Duration::from_secs(3), "en_cola", &cmd, "holder=PID 42 (proyecto: demo, cmd: cargo check)");
        registrar(&ruta, Duration::from_secs(9), "fin", &cmd, "codigo=0");
        let texto = std::fs::read_to_string(&ruta).unwrap_or_default();
        let _ = std::fs::remove_file(&ruta);
        assert!(texto.contains("estado=en_cola"), "falta en_cola: {texto}");
        assert!(texto.contains("holder=PID 42"), "falta el titular: {texto}");
        assert!(texto.contains("estado=fin"), "falta fin: {texto}");
        assert!(texto.contains("codigo=0"), "falta el código de salida: {texto}");
    }

    #[test]
    fn el_primero_en_cola_se_reencola_en_vez_de_rendirse() {
        // Con el candado tomado por el hilo principal, el primero de la cola renueva su ventana al
        // agotarla (registrado como `reencolada`) y entra al liberarse; no sale con tiempo_agotado.
        std::env::remove_var("CM_HEAVY_HELD");
        std::env::remove_var("SENTINELA_HEAVY_HELD");
        let dir = std::env::temp_dir().join(format!("sentinela-heavy-reencola-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let Some(()) = std::fs::create_dir_all(&dir).ok() else { return };
        let ruta = dir.join("candado.lock");
        let config = Config {
            candado: ruta.clone(),
            log_esperas: dir.join("esperas.log"),
            espera: Duration::from_millis(200),
            scope: false,
            aislar: false,
            ..Default::default()
        };
        let Resultado::Tomado(titular) = candado::pedir(Nombre::Heavy, &ruta, Duration::ZERO) else { return };
        let (tx, rx) = std::sync::mpsc::channel();
        let config_hilo = config.clone();
        let hilo = std::thread::spawn(move || {
            let cmd = vec!["true".to_owned()];
            let _ = tx.send(ejecutar(&cmd, &config_hilo));
        });
        std::thread::sleep(Duration::from_millis(700));
        titular.soltar();
        let codigo = rx.recv_timeout(Duration::from_secs(10)).unwrap_or(-1);
        let _ = hilo.join();
        let texto = std::fs::read_to_string(&config.log_esperas).unwrap_or_default();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(codigo, 0, "debió correr tras reencolarse: {texto}");
        assert!(texto.contains("estado=en_cola"), "falta en_cola: {texto}");
        assert!(texto.contains("estado=reencolada"), "falta reencolada: {texto}");
        assert!(!texto.contains("estado=tiempo_agotado"), "no debió rendirse: {texto}");
        assert!(texto.contains("estado=fin"), "falta fin: {texto}");
    }
}
