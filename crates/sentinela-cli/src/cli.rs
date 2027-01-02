//! Contrato de la CLI: comandos, banderas y subcomandos.
//!
//! [por que aparte de `main`] El archivo de `main` pasaba de 450 líneas por las definiciones: el
//! leve del binario y la tabla de comandos no cambian al mismo ritmo.

use clap::{Parser, Subcommand};

mod hook;
pub use hook::HookComando;
mod kaggle;
pub use kaggle::KaggleAccion;

#[derive(Parser)]
#[command(name = "sentinela", version)]
#[cfg_attr(feature = "taller", command(
    about = "Gate y mando del taller en un solo binario",
    after_help = "GUÍA RÁPIDA POR INTENCIÓN (no elijas máquinas a mano):\n  sentinela cargo check | test <filtro>  -> enruta solo (R: 0,7s -> 66 -> Colab 8vCPU -> Freestyle)\n  sentinela cargo test <f> -- --ignored  -> inyecta --profile release-rapido y corre en Colab (8 vCPU)\n  sentinela check | sentinela test       -> análisis/pruebas oficiales en la 66 (emite sello)\n  sentinela colab up | status | stop     -> gestiona sesión Colab Pro (auto-apagado 45 min)\n  sentinela run --colab-gpu -- <cmd>      -> ejecuta en Colab Pro GPU T4 (taller-gpu)\n  sentinela kaggle doctor|push|status|output -> Kaggle GPU manual (entrenamientos/lotes largos; nunca en cascada)\n  sentinela ruta | doctor | uso --motores -> foto del pool, salud/CU y top comandos lentos"
))]
#[cfg_attr(not(feature = "taller"), command(
    about = "Gate y analisis de codigo en un solo binario (perfil publico)",
    after_help = "GUÍA RÁPIDA DEL PERFIL PÚBLICO:\n  sentinela check | sentinela problemas  -> analiza el árbol o la salud del proyecto\n  sentinela reglas | sentinela explicar <regla>  -> catálogo de reglas\n  sentinela guardia estado | sentinela privacidad --staged  -> guardia y datos personales\n  sentinela hook install | sentinela leer <archivo>  -> hook pre-push y lector seguro"
))]
pub struct Cli {
    #[command(subcommand)]
    pub comando: Comando,
}

#[derive(Subcommand)]
pub enum Comando {
    /// Analiza el árbol y falla si hay hallazgos.
    Check {
        /// Exige cero hallazgos en todo el árbol (autovigilancia).
        #[arg(long)] all: bool,
        /// Barrido global de todos los proyectos activos en 1 sola sesión SSH.
        #[cfg_attr(not(feature = "taller"), arg(hide = true))]
        #[arg(long)] todos: bool,
        /// Lee las rutas tocadas de la entrada estándar, una por línea.
        #[arg(long = "touched-stdin")] tocados_stdin: bool,
        /// Raíz del análisis; por defecto, el directorio actual.
        #[arg(long)]
        raiz: Option<String>,
        /// Salida JSON completa para el tablero.
        #[arg(long)] json: bool,
        /// Salida SARIF 2.1.0 para CI y GitHub code scanning (no se combina con --json).
        #[arg(long, conflicts_with = "json")]
        sarif: bool,
        /// Solo bloquean hallazgos en lineas anadidas/modificadas del diff (SG-129).
        #[arg(long = "solo-nuevo")]
        solo_nuevo: bool,
        /// Rutas concretas (relativas a la raíz).
        rutas: Vec<String>,
        /// Manifiesto de alcance escrito en el portátil: aporta huella, proyecto y rutas.
        #[arg(long)]
        alcance: Option<String>,
        /// Ya estamos en el taller: analizar aquí en vez de delegar.
        #[arg(long = "en-taller")] en_taller: bool,
        /// Aplica arreglos seguros (reglas de receta única) y vuelve a analizar. Solo en el portátil.
        #[arg(long)] fix: bool,
        /// Con --fix: aplica también recetas que pueden cambiar comportamiento (H159 (2)); avisa y pide revisar el diff.
        #[arg(long = "fix-inseguro")] fix_inseguro: bool,
    },
    /// Calcula el alcance del cambio y deja el manifiesto de alcance (solo portátil).
    Alcance {
        /// Raíz del proyecto; por defecto, el directorio actual.
        #[arg(long)]
        raiz: Option<String>,
        /// Nombre del proyecto (carpeta de la caché); por defecto, el de la raíz.
        #[arg(long)]
        proyecto: Option<String>,
        /// Fuerza el nivel completo.
        #[arg(long)]
        completo: bool,
        /// Confirma la suite completa sobre un alcance que no la pide (SG-12).
        #[arg(long)]
        completa: bool,
        /// Motivo registrado de esa confirmación.
        #[arg(long)]
        motivo: Option<String>,
        /// Nivel explícito: docs, front-rapido, rust-rapido o completo.
        #[arg(long)]
        nivel: Option<String>,
        /// Dónde dejar el manifiesto JSON para el wrapper.
        #[arg(long)]
        salida: Option<String>,
    },
    /// Compila y prueba en el taller solo lo que el alcance exige, sin repetir lo ya verde.
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    Test {
        /// Filtro de `cargo test`.
        filtro: Option<String>,
        /// Manifiesto de alcance escrito en el portátil.
        #[arg(long)]
        alcance: Option<String>,
        /// Raíz del proyecto; por defecto, el directorio actual.
        #[arg(long)]
        raiz: Option<String>,
        /// Nombre del proyecto (carpeta de caché y de la réplica).
        #[arg(long)]
        proyecto: Option<String>,
        /// Ya estamos en el taller: no delegar, correr aquí.
        #[arg(long = "en-taller")]
        en_taller: bool,
        /// Confirma la suite completa sobre un alcance que no la pide (SG-12).
        #[arg(long)]
        completa: bool,
        /// Motivo registrado de esa confirmación.
        #[arg(long)]
        motivo: Option<String>,
        /// Ejecuta `cargo test` en un worktree limpio de HEAD sin tocar el árbol sucio.
        #[arg(long = "en-head")]
        en_head: bool,
    },
    /// Cierra una tarea: árbol limpio, tarea fuera del roadmap y sello vigente.
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    Close {
        /// Id del proyecto; sin él, el de la carpeta actual.
        id: Option<String>,
        /// Id de la tarea del plan, tal cual aparece en `roadmap.md`.
        #[arg(long)]
        tarea: String,
        /// Carpeta del proyecto; por defecto, el directorio actual.
        #[arg(long)]
        raiz: Option<String>,
    },
    /// Lista las reglas con su familia y qué detectan.
    Reglas {
        #[arg(long)]
        json: bool,
        /// Hoja compacta para agentes (≤3k tokens): nombre, que detecta y como se arregla (SG-128).
        #[arg(long = "para-agentes")]
        para_agentes: bool,
    },
    /// Explica una regla: qué detecta y cómo se arregla.
    Explicar {
        /// Nombre de la regla (acepta el sufijo `-rs` opcional).
        regla: String,
        #[arg(long)]
        json: bool,
    },
    /// Instala el binario en el taller desde la réplica (deja `.prev` para volver atrás).
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    SelfInstall {
        /// Host del taller; por defecto, el de la config.
        #[arg(long)]
        host: Option<String>,
        /// Carpeta del proyecto `sentinela` en el taller; por defecto, `<dir_remoto>/sentinela`.
        #[arg(long)]
        dir: Option<String>,
        /// Vuelve al `.prev` que dejó la última instalación.
        #[arg(long)]
        rollback: bool,
    },
    /// Copia `AGENTS*.md` del área y la skill `sentinela` a la 66, verificando sha256 (SG-55).
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    DocsSync {
        /// Host del taller; por defecto, el de la config.
        #[arg(long)]
        host: Option<String>,
        /// Solo verifica los topes de `AGENTS*.md` y skills instaladas (SG-210e), sin copiar.
        #[arg(long)]
        verificar: bool,
    },
    /// Respalda protocolo, skills y docs de proyectos a repos privados (SG-210f).
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    RespaldoDocs {
        /// Solo protocolo y skills instaladas.
        #[arg(long)]
        solo_protocolo: bool,
        /// Solo los docs vivos de este proyecto.
        #[arg(long)]
        proyecto: Option<String>,
        /// Comita en el espejo local sin empujar.
        #[arg(long)]
        sin_push: bool,
        /// Enseña qué cambiaría sin escribir ni commitear.
        #[arg(long)]
        dry_run: bool,
    },
    /// Ignora un proyecto: no lo analiza ni lo gestiona hasta `unignore`.
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    Ignore {
        id: String,
        /// Por qué se ignora (10 caracteres o más).
        #[arg(long)]
        motivo: String,
    },
    /// Saca un proyecto de la lista de ignorados.
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    Unignore { id: String },
    /// Salud del taller: config, ssh, cola, réplicas y disco.
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    Doctor {
        #[arg(long)]
        json: bool,
        /// Ignora la caché (remota y de checks locales de 10 min) y consulta el taller ahora.
        #[arg(long)]
        vivo: bool,
    },
    /// Problemas de protocolo de un proyecto: roadmap, git, excepciones y target.
    Problemas {
        #[arg(long)]
        proyecto: Option<String>,
        #[arg(long)]
        json: bool,
        #[arg(long)]
        area: Option<String>,
        /// Barrido local de todos los proyectos del área: WIP >= 2 h y ramas/worktrees >= 12 h.
        #[arg(long)]
        todos: bool,
    },
    /// Suites completas pedidas y telemetría unificada por motor (`--motores`).
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    Uso {
        /// Solo los registros de las últimas N horas.
        #[arg(long)]
        horas: Option<u64>,
        /// Tabla de runs, tiempos med/p95, MB, CU y top 5 lentos de `motores.log`.
        #[arg(long)]
        motores: bool,
    },
    /// Foto viva del pool, creditos/consumo y motor para cada accion (`--vivo` consulta APIs).
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    Ruta {
        /// Proyecto del taller; por defecto, la carpeta actual.
        proyecto: Option<String>,
        /// Refresca en tiempo real el saldo de Colab e Instabox antes de mostrar.
        #[arg(long)]
        vivo: bool,
    },
    /// Foto rapida de la cola pesada: titular, esperas y expiraciones (SG-15); `--liberar` la suelta.
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    Cola {
        /// Libera el candado matando al titular y su arbol: exige el PID que muestra `sentinela cola` (V199).
        #[arg(long, value_name = "PID")] liberar: Option<u32>,
    },
    /// Lector seguro de archivos grandes: ultimas N lineas truncadas (SG-114; nunca Get-Content -Tail).
    Leer {
        /// Archivo a leer (local; en la 66, viaja en la reprica o con sentinela run).
        archivo: String,
        /// Ultimas N lineas a mostrar (defecto 40; en --resumen, primeras/ultimas N).
        #[arg(long)]
        tail: Option<usize>,
        /// Alias de --tail.
        #[arg(long = "lineas")]
        lineas: Option<usize>,
        /// Tamano, lineas, linea maxima, sha256 y extremos truncados.
        #[arg(long)]
        resumen: bool,
        /// Sin truncar (vuelca lineas gigantes enteras).
        #[arg(long)]
        completo: bool,
        /// Bytes maximos por linea antes de truncar (defecto 4096).
        #[arg(long = "max-linea")]
        max_linea: Option<usize>,
    },
    /// Deja proyectos listos sin arrancar sus servicios (SG-65: _bin, target y dist al dia).
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    Precalentar {
        /// Proyecto concreto; sin el y sin --todos no hace nada.
        proyecto: Option<String>,
        /// Todos los activos; se salta si cm-heavy esta ocupado o la 66 va cargada.
        #[arg(long)]
        todos: bool,
        /// Instala el cron nocturno en dev66 (03:17, cortes de la propia orden).
        #[arg(long = "instalar-cron")]
        instalar_cron: bool,
        /// Area explicita (lo usa el cron: corre con cwd=$HOME y sin esto no encuentra el area).
        #[arg(long)]
        area: Option<String>,
    },
    /// Sesion RAM local del portatil: `ram up|down|status|limpiar` (SG-22/L1, SG-30).
    #[command(subcommand)]
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    Ram(RamComando),
    /// Kaggle GPU manual para entrenamientos y lotes largos (nunca en cascada automática; SG-176).
    #[command(subcommand)]
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    Kaggle(KaggleAccion),
    /// Sesion Colab Pro CPU High-RAM en dev66: `colab up|status|stop|limpiar` (SG-23/K3, SG-41).
    #[command(
        subcommand,
        after_help = "Pool de sesiones `taller-cpu`..`taller-cpu-6` (--high-mem, 8 vCPU / 50 GiB, 0,26 CU/h) y `taller-gpu` (--gpu T4, auto-apagado 20 min). `limpiar` libera asignaciones huérfanas `[?]`."
    )]
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    Colab(ColabComando),
    /// Da de alta un proyecto en `[[registro.proyectos]]` de `config.toml` (plan; escribe con `--aplicar`).
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    Alta {
        /// Carpeta o id del proyecto; por defecto, el directorio actual.
        objetivo: Option<String>,
        #[arg(long)]
        area: Option<String>,
        #[arg(long)]
        aplicar: bool,
    },
    /// Toma el lock local de un proyecto: sirve para ver quién lo tiene y para esperar turno.
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    Bloqueo {
        id: String,
        /// Segundos que espera si otro agente lo tiene (0 = no espera).
        #[arg(long, default_value_t = 0)]
        espera: u64,
        /// Segundos que lo mantiene tomado tras entrar (para probar la exclusión).
        #[arg(long, default_value_t = 0)]
        mantener: u64,
    },
    /// Ejecuta un plugin personal declarado en `[plugins.<nombre>]` de config.toml.
    Plugin {
        /// Nombre del plugin; sin él, lista los plugins configurados.
        nombre: Option<String>,
        /// Argumentos extra que se añaden al comando del plugin.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
    },
    /// Hook `pre-push` que bloquea el push sin sello verde.
    #[command(subcommand)]
    Hook(HookComando),
    /// Corre un comando bajo la cola del taller (candado, techo de memoria y preflight).
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    Heavy {
        /// Comando y argumentos; todo lo que va detrás.
        #[arg(trailing_var_arg = true, required = true)]
        comando: Vec<String>,
    },
    /// Barrido de limpieza del taller (siempre como `dev`, nunca como `root`).
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    SweepDev {
        /// Solo dice qué borraría; no borra nada.
        #[arg(long = "dry-run")]
        dry_run: bool,
    },
    /// Foto del estado en el JSON del panel (contrato v1).
    Sonda {
        /// Añade la foto a `~/taller/_datos/estado.jsonl`.
        #[arg(long)]
        registrar: bool,
    },
    /// Recrea las sesiones `tmux` caídas de los proyectos supervisados.
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    Vigilar,
    /// Arranca (o repara) un proyecto en el taller y lo deja visible desde el portátil.
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    Up {
        /// Id del proyecto en el registro.
        id: String,
        /// Restaura la base del taller desde el portátil aunque ya esté arriba.
        #[arg(long)]
        bd: bool,
        /// No toca la base (arranque rápido tras cambiar código).
        #[arg(long = "sin-bd")]
        sin_bd: bool,
        /// Fuerza el modo dev.
        #[arg(long)]
        dev: bool,
        /// Fuerza el modo build (el front compilado lo sirve el backend).
        #[arg(long)]
        build: bool,
        /// Deja el proyecto bajo el vigilante en el modo activo (dev o build).
        #[arg(long)]
        permanente: bool,
        /// Lo saca del vigilante.
        #[arg(long = "no-permanente", conflicts_with = "permanente")]
        no_permanente: bool,
        /// Solo reabre el túnel del portátil, sin sesiones ni preparación.
        #[arg(long = "solo-tunel")]
        solo_tunel: bool,
        /// No compila el Rust: usa el binario ya publicado en el taller (SG-63).
        #[arg(long = "sin-compilar")]
        sin_compilar: bool,
        /// Recompila Rust y front aunque la huella de SG-63 parezca al día.
        #[arg(long = "forzar-build")]
        forzar_build: bool,
        /// Carpeta del área de trabajo; por defecto se busca hacia arriba.
        #[arg(long)]
        area: Option<String>,
    },
    /// Para las sesiones del proyecto y cierra sus túneles.
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    Stop {
        /// Proyecto a parar; omitible solo con --ociosos.
        id: Option<String>,
        /// Baja las sesiones --dev no permanentes ociosas (>6 h) sin pedir id (SG-65).
        #[arg(long)]
        ociosos: bool,
        #[arg(long)]
        area: Option<String>,
    },
    /// Estado real (sesiones, dueños, sondas y túnel) de uno o todos los proyectos.
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    Status {
        id: Option<String>,
        /// Incluye los proyectos sin servicio.
        #[arg(long = "con-ignorados")]
        con_ignorados: bool,
        /// Rearma los túneles caídos con servicio arriba (backoff 60 s, causa al log del túnel).
        #[arg(long)]
        reparar: bool,
        #[arg(long)]
        area: Option<String>,
    },
    /// Últimas líneas de los logs de cada puerto del proyecto.
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    Logs {
        id: String,
        /// Líneas por puerto.
        #[arg(long, default_value_t = 40)]
        lineas: usize,
        #[arg(long)]
        area: Option<String>,
    },
    /// URLs que el navegador del portátil alcanza.
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    Open {
        id: String,
        #[arg(long)]
        area: Option<String>,
    },
    /// Lee o fija la bandera `permanente` del proyecto en el registro.
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    Permanente {
        id: String,
        /// Sin bandera, solo dice cómo está.
        #[arg(long = "si", conflicts_with = "no")]
        si: bool,
        #[arg(long = "no", conflicts_with = "si")]
        no: bool,
        #[arg(long)]
        area: Option<String>,
    },
    /// Compila el `.exe` de Windows de una app de escritorio y lo instala en el portátil.
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    App {
        /// Id del proyecto en el registro.
        id: String,
        #[arg(long)]
        area: Option<String>,
    },
    /// Artefactos que un proyecto consume de otro y si están al día.
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    Artefactos {
        /// Salida JSON completa.
        #[arg(long)]
        json: bool,
        #[arg(long)]
        area: Option<String>,
    },
    /// Mapa de puertos del área: colisiones, deriva de `.env` y quién ocupa cada uno.
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    Puertos {
        /// Salida JSON completa.
        #[arg(long)]
        json: bool,
        #[arg(long)]
        area: Option<String>,
    },
    /// Corre cargo con enrutado automático (R: -> 66 -> Colab Pro 8vCPU -> Freestyle -> Instabox).
    #[command(after_help = "EJEMPLOS:\n  sentinela cargo check -p mi-crate\n  sentinela cargo test mi_modulo\n  sentinela cargo test rd_e3 -- --ignored    (usa release-rapido en Colab 8vCPU)\n  sentinela cargo xwin build --release       (compila .exe fuera de la 66)")]
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    Cargo {
        /// Subcomando y argumentos de cargo; todo lo que va detrás.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<String>,
        /// Variable de entorno extra para cargo, en forma `NOMBRE=valor` (repetible).
        #[arg(long, value_name = "NOMBRE=valor")]
        env: Vec<String>,
        /// Directorio que se antepone al `PATH` del taller (repetible).
        #[arg(long, value_name = "DIR")]
        prepath: Vec<String>,
        /// Id del proyecto; por defecto, el del repositorio actual.
        #[arg(long)]
        proyecto: Option<String>,
        #[arg(long)]
        area: Option<String>,
        /// Ejecuta cargo en un worktree limpio de HEAD sin tocar el árbol sucio.
        #[arg(long = "en-head")]
        en_head: bool,
    },
    /// Vulnerabilidades conocidas en las dependencias, medidas en el taller.
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    Audit {
        /// Sobre un proyecto del registro; sin él, todos los activos.
        #[arg(long)]
        proyecto: Option<String>,
        /// Salida JSON completa.
        #[arg(long)]
        json: bool,
        /// Ignora la caché y vuelve a preguntar (la base de RUSTSEC cambia sin tocar el lockfile).
        #[arg(long)]
        fresco: bool,
        /// Telemetria de reglas: disparos por regla y supresiones contadas (SG-128).
        #[arg(long)]
        reglas: bool,
        #[arg(long)]
        area: Option<String>,
    },
    /// Busca datos personales en lo que se va a comitear, en el árbol o en el historial.
    Privacidad {
        /// Lo que entraría en el próximo commit (por defecto).
        #[arg(long)]
        staged: bool,
        /// Todo lo rastreado por git.
        #[arg(long)]
        todo: bool,
        /// Las líneas añadidas de todos los commits.
        #[arg(long)]
        historial: bool,
        /// Repo a escanear; por defecto, el directorio actual.
        #[arg(long)]
        raiz: Option<String>,
        /// Términos privados; por defecto, `~/.config/sentinela/privacidad.local.toml`.
        #[arg(long)]
        config: Option<String>,
    },
    /// Publica un dev del taller en `<nombre>-dev.<zona>` por el túnel de Cloudflare.
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    PublicarHost {
        /// Host completo, por ejemplo `mn-dev.wandori.us`.
        host: String,
        /// Puerto del taller que se publica.
        #[arg(long)]
        puerto: Option<u16>,
        /// Proyecto del registro cuyo `hostsPublicos` se actualiza.
        #[arg(long)]
        proyecto: Option<String>,
        /// Host del que copiar la política de Access al crear la app.
        #[arg(long = "copiar-acceso")]
        copiar_acceso: Option<String>,
        /// Cambia el destino de un host ya publicado.
        #[arg(long)]
        repuntar: bool,
        /// Escribe en Cloudflare y en `config.toml` (por defecto solo enseña el plan).
        #[arg(long)]
        aplicar: bool,
        #[arg(long)]
        area: Option<String>,
    },
    /// Corre un comando pesado puntual en el taller, bajo `cm-heavy`, con la réplica al día (`--colab` va a Colab Pro 8 vCPU).
    #[command(after_help = "Un servidor o comando que no termina retiene la cola mientras vive: acótalo con `timeout` (p. ej. `sentinela run -- timeout 1800 npm run dev`). Si el cliente o el ssh se cortan, `sentinela cola` muestra el titular y `sentinela cola --liberar <PID>` lo libera.")]
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    Run {
        /// Comando y argumentos; todo lo que va detrás de `--`.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        comando: Vec<String>,
        /// Ejecuta en Colab Pro CPU High-RAM (`8 vCPU / 50 GiB`) fuera de la `66` y de `cm-heavy`.
        #[arg(long)]
        colab: bool,
        /// Ejecuta en Colab Pro GPU T4 (`taller-gpu`, auto-apagado 20 min) fuera de la `66`.
        #[arg(long = "colab-gpu")]
        colab_gpu: bool,
        /// Segundos sin salida antes de cortar por stall en Colab (`--stall-s`, SG-76).
        #[arg(long = "stall-s")]
        stall_s: Option<u64>,
        /// Segundos de espera máxima por un slot libre del pool Colab (`--espera-s`, SG-202 P3).
        #[arg(long = "espera-s")]
        espera_s: Option<u64>,
        /// Escribe la salida completa a este archivo y deja en stdout solo un resumen (SG-115).
        #[arg(long)]
        out: Option<String>,
        /// Sube el proyecto (y sus hermanas) a la sesión Colab sin ejecutar ningún comando (SG-202 P2).
        #[arg(long = "solo-subir")]
        solo_subir: bool,
        /// Baja archivos de la VM Colab al terminar el comando (`remoto:local`, repetible; solo con `--colab`, SG-221).
        #[arg(long = "traer", value_name = "REMOTO:LOCAL")] traer: Vec<String>,
        /// Proyecto del taller; por defecto, el del directorio actual.
        #[arg(long)] proyecto: Option<String>,
        /// Área de trabajo; por defecto se busca hacia arriba.
        #[arg(long)] area: Option<String>,
    },
        /// Enciende, apaga o consulta el guard global de comandos pesados (§3.13); la cuota de pesados locales se ajusta en `[guardia]` y el guard de disco (`R:` con sesión/espacio/RAM) es duro y no lo salta `SENTINELA_PASAR=1`.
    Guardia {
        /// `on`, `off`, `estado`, `modo`, `comprobar`, `explicar`, `logs`, `verificar`, `hook-claude`, `hook-antigravity`, `hook-codex`, `instalar-opencode`, `instalar-claude`, `instalar-antigravity` o `instalar-codex`.
        #[arg(default_value = "estado")]
        accion: String,
        /// Comando a comprobar (solo con `comprobar`); todo lo que va tras `--`.
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        comando: Vec<String>,
    },
    /// Gestiona la configuración global de sentinela.
    #[command(subcommand)]
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    Config(ConfigComando),
    /// Gestiona el taller (host remoto y modo) sin editar la config a mano.
    #[command(subcommand)]
    #[cfg_attr(not(feature = "taller"), command(hide = true))]
    Taller(TallerComando),
}

#[derive(Subcommand)]
pub enum ColabComando {
    /// Enciende o mantiene vivas las sesiones Colab configuradas (CPU `--high-mem` y GPU `--gpu`).
    Up,
    /// Muestra keyring, sesiones activas y balance de compute units.
    Status,
    /// Apaga las sesiones del pool `taller-cpu`..`taller-cpu-6` al instante y confirma el uso.
    Stop,
    /// Libera asignaciones Colab activas sin sesión local (las que `colab sessions` muestra como `[?]`).
    Limpiar,
}

#[derive(Subcommand)]
pub enum RamComando {
    /// Monta la sesion `R:` (guarda de RAM y UAC una sola vez).
    Up,
    /// Cierra la sesion: desmonta la letra y borra la unidad ImDisk.
    Down,
    /// Estado de la sesion, RAM libre y disco de `R:`.
    Status,
    /// Poda targets viejos de otros proyectos en `R:` sin tocar el proyecto actual.
    Limpiar,
}

#[derive(Subcommand)]
pub enum ConfigComando {
    /// Comprueba que la config existe, tiene los permisos correctos y las claves conocidas.
    Doctor,
    /// Genera config.toml a partir de la config privada del taller.
    Migrar {
        /// Carpeta del área de trabajo.
        #[arg(long)]
        area: Option<String>,
        /// Escribe `~/.config/sentinela/config.toml` (por defecto solo lo imprime).
        #[arg(long)]
        aplicar: bool,
    },
}

#[derive(Subcommand)]
pub enum TallerComando {
    /// Cambia el host del taller y su modo, recrea las sesiones Mutagen y lo verifica.
    CambiarHost {
        /// Alias SSH del usuario sin privilegios en el host nuevo (nunca `root@`).
        alias: String,
        /// `dedicado` (VPS propia del taller) o `cohospedado` (comparte máquina con producción).
        #[arg(long, default_value = "dedicado")]
        modo: String,
        /// No toca Mutagen: solo cambia y verifica la config.
        #[arg(long = "sin-mutagen")]
        sin_mutagen: bool,
        #[arg(long)]
        area: Option<String>,
    },
}

