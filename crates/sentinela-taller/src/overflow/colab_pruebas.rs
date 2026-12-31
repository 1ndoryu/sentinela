
    #[test]
    fn la_plantilla_colab_se_embebe_sin_cr() {
        let plantilla = include_str!("../../../../scripts/colab-dev66.sh");
        assert!(!plantilla.contains('\r'), "colab-dev66.sh se embebió con CRLF; revisa .gitattributes y core.autocrlf");
    }

    #[test]
    fn sg72_plantilla_dev66_pasa_bash_n() {
        let ruta = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../scripts/colab-dev66.sh");
        assert!(ruta.is_file(), "falta la plantilla en {} (include_str! la necesita al compilar)", ruta.display());
        if let Ok(salida) = std::process::Command::new("bash").args(["-n"]).arg(&ruta).output() {
            assert!(salida.status.success(), "bash -n {}: {}", ruta.display(), String::from_utf8_lossy(&salida.stderr));
        }
    }



    #[test]
    fn sg71_sesiones_desde_config() {
        let mut w = TrabajadorOverflow { tipo: "colab".into(), maquina: "taller-cpu-x".into(), ..Default::default() };
        assert_eq!(super::sesiones_desde(&[w.clone()]), vec!["taller-cpu-x".to_owned()]);
        w.maquina = String::new();
        assert!(super::sesiones_desde(&[w]).is_empty(), "sin maquina no hay sesion");
        let otro = TrabajadorOverflow { tipo: "freestyle".into(), maquina: "fs-1".into(), ..Default::default() };
        assert!(super::sesiones_desde(&[otro]).is_empty(), "solo colab");
        let gpu = TrabajadorOverflow { tipo: "colab-gpu".into(), maquina: "taller-gpu".into(), gpu: Some("T4".into()), ..Default::default() };
        assert_eq!(super::sesiones_desde(&[gpu]), vec!["taller-gpu".to_owned()]);
    }

    #[test]
    fn sg160_slot_gpu_se_etiqueta_colab_gpu() {
        assert_eq!(super::etiqueta_slot(true), "colab-gpu");
        assert_eq!(super::etiqueta_slot(false), "colab");
    }

    #[test]
    fn sg163_plantilla_acota_tail_a_tam() {
        let plantilla = include_str!("../../../../scripts/colab-dev66.sh");
        assert!(plantilla.contains("tail -c +$((EMIT+1)) \"$LOG\" 2>/dev/null | head -c $((TAM_N - EMIT)) || true"), "el streaming debe acotar a TAM_N y tolerar SIGPIPE: {plantilla}");
        assert!(plantilla.contains("tail -c +$((EMIT+1)) \"$LOG\" 2>/dev/null | head -c $((FINT - EMIT)) || true"), "el cierre debe acotar a FINT y tolerar SIGPIPE: {plantilla}");
        assert!(plantilla.contains("colab download -s %%ses%% /tmp/sentinela-out"), "si se corta el websocket, la salida completa se recupera del fichero remoto: {plantilla}");
        let celda = super::script_colab_shell("sentinela", "sentinela", 4, "", "", "echo ok");
        assert!(celda.contains("tee /tmp/sentinela-out"), "la celda debe dejar copia remota de la salida: {celda}");
        assert!(celda.contains("echo \"$RC\" > /tmp/sentinela-rc"), "la celda debe dejar el RC remoto: {celda}");
    }

    #[test]
    fn v13_recupera_rc_antes_de_la_salida_grande() {
        let plantilla = include_str!("../../../../scripts/colab-dev66.sh");
        let rc = plantilla.find("colab download -s %%ses%% /tmp/sentinela-rc");
        let out = plantilla.find("colab download -s %%ses%% /tmp/sentinela-out");
        assert!(rc.is_some() && out.is_some() && rc < out, "el RC pequeño se recupera antes de la salida grande: {plantilla}");
        let inicio = plantilla.find("elif ! grep -q '__SENTINELA_COLAB_RC__=' \"$LOG_ERR\"; then").unwrap_or(0);
        let tramo = &plantilla[inicio..];
        let rc_pos = tramo.find("colab download -s %%ses%% /tmp/sentinela-rc");
        let out_pos = tramo.find("colab download -s %%ses%% /tmp/sentinela-out");
        assert!(rc_pos.is_some() && out_pos.is_some() && rc_pos < out_pos, "el RC se intenta aunque falle la descarga de salida");
    }

    #[test]
    fn sg165_run_colab_sirve_ref_sin_mencionarla() {
        assert!(super::servir_ref_en_run(&["ref".to_owned()]));
        assert!(super::servir_ref_en_run(&["/ref/".to_owned()]));
        assert!(!super::servir_ref_en_run(&["versiones".to_owned()]));
        assert!(!super::servir_ref_en_run(&[]));
    }

    #[test]
    fn sg202_solo_subir_confirma_la_ruta_extraida() {
        let linea = super::linea_solo_subir();
        assert!(linea.contains("__SENTINELA_COLAB_SUBIDO__="), "{linea}");
        assert!(linea.contains("$(pwd)"), "{linea}");
        let celda = super::script_colab_shell("plugin-base", "plugin-base", 8, "", "", &linea);
        assert!(celda.contains("cd /content/ws/plugin-base &&"), "la celda entra al proyecto extraído: {celda}");
        assert!(celda.contains("__SENTINELA_COLAB_SUBIDO__="), "{celda}");
    }

    #[test]
    fn sg202_espera_pool_configurable_y_titulares() {
        assert_eq!(super::espera_desde(None, 0), 300);
        assert_eq!(super::espera_desde(None, 600), 600);
        assert_eq!(super::espera_desde(Some("900"), 600), 900);
        assert_eq!(super::espera_desde(Some("0"), 0), 300);
        assert_eq!(super::espera_desde(Some("x"), 0), 300);
        let w = TrabajadorOverflow { id: "colab-1".into(), tipo: "colab".into(), maquina: "taller-cpu".into(), ..Default::default() };
        let txt = super::titulares_espera(&[w], &[], false, &None);
        assert!(txt.contains("colab-1: "), "la espera nombra la sesión y su titular: {txt}");
        assert_eq!(super::titulares_espera(&[], &[], false, &None), "sin sesiones vivas libres");
    }

    #[test]
    fn sg203_target_compartido_entre_cargo_y_run_colab() {
        let p = plan_demo(&["build", "--profile", "release-rapido"]);
        let cargo = script_colab_remoto("replica-sonido", "replica-sonido", 8, &p);
        let run = super::script_colab_shell("replica-sonido", "replica-sonido", 8, "", "", "cargo build --profile release-rapido");
        for s in [&cargo, &run] {
            assert!(s.contains("CARGO_TARGET_DIR=/content/target/replica-sonido"), "{s}");
            assert!(s.contains("PATH=/content/target/replica-sonido/release-rapido:/content/target/replica-sonido/release:"), "{s}");
        }
        let raro = super::script_colab_shell("mi proy", "mi proy", 8, "", "", "cargo build");
        let raro_cargo = script_colab_remoto("mi proy", "mi proy", 8, &plan_demo(&["build"]));
        assert!(raro.contains("CARGO_TARGET_DIR=/content/target/mi-proy"), "{raro}");
        assert!(raro_cargo.contains("CARGO_TARGET_DIR=/content/target/mi-proy"), "{raro_cargo}");
    }

    #[test]
    fn colab_gpu_crea_sesion_con_gpu_y_no_high_mem() {
        let w = TrabajadorOverflow { id: "colab-gpu".into(), tipo: "colab-gpu".into(), maquina: "taller-gpu".into(), gpu: Some("T4".into()), jobs: 4, ..Default::default() };
        let dest = DestinoColab { dir_remoto: "~/taller", id: "replica-sonido", dir_local: "replica-sonido", hermanas: &[], exclusiones: &[], servir_ref: false, dist: None };
        let s = script_dev66_con(&dest, &w, "echo ok", 60, 240);
        assert!(s.contains("colab new -s 'taller-gpu' --gpu 'T4'"), "la sesion GPU debe crearse con --gpu T4: {s}");
        assert!(!s.contains("colab new -s 'taller-gpu' --high-mem"), "la sesion GPU no debe pedir --high-mem");
        let cpu = TrabajadorOverflow { id: "colab-1".into(), tipo: "colab".into(), maquina: "taller-cpu".into(), jobs: 8, ..Default::default() };
        let sc = script_dev66_con(&dest, &cpu, "echo ok", 60, 240);
        assert!(sc.contains("colab new -s 'taller-cpu' --high-mem"));
    }

    #[test]
    fn sg76_celda_con_preambulo_latido_y_stall_configurable() {
        let celda = super::script_colab_shell("x", "x", 8, "", "", "sleep 5");
        let plantilla = std::fs::read_to_string(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../scripts/colab-dev66.sh")).unwrap_or_default();
        assert!(plantilla.contains("PYTHONUNBUFFERED=1 stdbuf -oL -eL"), "sin buffering en colab exec");
        assert!(plantilla.contains("tail -c +$((EMIT+1))"), "streaming real en vivo desde $LOG");
        assert!(celda.contains("[colab-prep] cmd"), "preambulo por etapas: {celda}");
        assert!(celda.contains("[colab] vivo: el comando sigue"), "latido de 0 % CPU: {celda}");
        assert!(celda.contains("kill -0 $CMD_PID"), "el latido muere con el comando: {celda}");
        assert!(celda.contains("trap ") && celda.contains("kill $S 2>/dev/null; exit 0"), "el latido debe matar su sleep al recibir TERM: {celda}");
        assert!(celda.contains("sleep 30 & S=$!; wait $S"), "el sleep del latido no debe quedar huérfano: {celda}");
        assert_eq!(super::stall_desde_env(Some("300")), Some(300));
        assert_eq!(super::stall_desde_env(Some("0")), None);
        assert_eq!(super::stall_desde_env(None), None);
    }

    #[test]
    fn sg68_timeout_configurado_y_glibc_en_vivo() {
        let w = crate::taller::TrabajadorOverflow { maquina: "taller-cpu".to_owned(), ..Default::default() };
        let dest = super::DestinoColab { dir_remoto: "/home/dev/taller", id: "x", dir_local: "x", hermanas: &[], exclusiones: &[], servir_ref: false, dist: None };
        let script = super::script_dev66_con(&dest, &w, "true", 1200, 240);
        assert!(script.contains("SENTINELA_COLAB_STALL_S=240"), "stall_s de config llega a la plantilla: {script}");
        assert!(script.contains("timeout -k 10 1200 colab exec"), "sin suelo de 3600: respeta timeout_s=1200");
        let celda = super::script_colab_shell("x", "x", 8, "", "", "true");
        assert!(celda.contains("__SENTINELA_COLAB_GLIBC__="), "la celda reporta su glibc en vivo");
        assert_eq!(super::glibc_vm_de("__SENTINELA_COLAB_GLIBC__=ldd (Ubuntu GLIBC 2.39-0ubuntu8.13) 2.39"), Some((2, 39)));
        assert!(celda.contains("9d942932535988091034dc94cc5f42b6dc8784d6366df3a36c4c9ccb3996f0c2"), "Node con sha256 verificado");
        assert!(celda.contains("--default-toolchain 1.96.0"), "rustup fijado a la toolchain de la 66");
        let xwin = super::script_colab_remoto("replica-sonido", "replica-sonido", 8, &plan_demo(&["xwin", "build"]));
        assert!(xwin.contains("cargo install --locked cargo-xwin --version 0.25.0"), "cargo-xwin fijado: {xwin}");
    }
    use super::*;
    use super::super::preparacion::extraer_marcador_i32;
    use crate::rutas::Rutas;
    use std::path::PathBuf;

    fn plan_demo(args: &[&str]) -> Plan {
        Plan {
            id: "replica-sonido".into(),
            raiz: PathBuf::from("/tmp/replica-sonido"),
            rutas: Rutas { dir_remoto: String::new(), dir_logs: String::new(), target: String::new() },
            args: args.iter().map(|s| (*s).to_owned()).collect(),
            env: Vec::new(),
            prepath: Vec::new(),
            nombre_bd: None,
            base_bd: None,
            semilla: None, stall_s: None,
        }
    }

    #[test]
    fn script_remoto_no_usa_gpu_y_fija_nvme() {
        let p = plan_demo(&["test", "--profile", "release-rapido", "rd_e3", "--", "--ignored"]);
        let s = script_colab_remoto("replica-sonido", "replica-sonido", 8, &p);
        assert!(s.contains("CARGO_TARGET_DIR=/content/target/replica-sonido"));
        assert!(s.contains("CARGO_BUILD_JOBS=8"));
        assert!(!s.contains("--gpu"));
        let sx = script_colab_remoto("sentinela", "sentinela", 8, &plan_demo(&["xwin", "build"]));
        assert!(sx.contains("cargo-xwin"));
        assert!(sx.contains("NO_COLOR=1"));
        assert_eq!(
            crate::overflow::preparacion::reescribir_rutas_target("/var/tmp/glory-target/replica-sonido_main/release-rapido/replica-sonido copiar", "replica-sonido"),
            "/content/target/replica-sonido/release-rapido/replica-sonido copiar"
        );
    }

    #[test]
    fn clippy_en_colab_instala_el_componente_solo_si_se_pide() {
        let con = script_colab_remoto("sentinela", "sentinela", 8, &plan_demo(&["clippy", "--all-targets", "--", "-D", "warnings"]));
        assert!(con.contains("rustup component add clippy"));
        let sin = script_colab_remoto("sentinela", "sentinela", 8, &plan_demo(&["check"]));
        assert!(!sin.contains("rustup component add clippy"));
    }

    #[test]
    fn script_colab_serializa_creacion_con_candado() {
        let w = TrabajadorOverflow { id: "colab-1".into(), tipo: "colab".into(), jobs: 8, ..Default::default() };
        let dest = DestinoColab { dir_remoto: "~/taller", id: "replica-sonido", dir_local: "replica-sonido", hermanas: &[], exclusiones: &[], servir_ref: false, dist: None };
        let s = script_dev66_con(&dest, &w, "echo ok", 60, 240);
        assert!(s.contains("colab-crear-taller-cpu.lock"));
        assert!(s.contains("flock 9"));
        assert!(s.contains("crear() {"));
        let w2 = TrabajadorOverflow { id: "colab-2".into(), tipo: "colab".into(), maquina: "taller-cpu-2".into(), jobs: 8, ..Default::default() };
        let s2 = script_dev66_con(&dest, &w2, "echo ok", 60, 240);
        assert!(s2.contains("colab-crear-taller-cpu-2.lock"));
        assert!(s2.contains("'taller-cpu-2'"));
    }

    #[test]
    fn sg51_tar_determinista_y_subida_saltable_por_hash() {
        let w = TrabajadorOverflow { id: "colab-1".into(), tipo: "colab".into(), jobs: 8, ..Default::default() };
        let dest = DestinoColab { dir_remoto: "~/taller", id: "replica-sonido", dir_local: "replica-sonido", hermanas: &[], exclusiones: &[], servir_ref: false, dist: None };
        let s = script_dev66_con(&dest, &w, "echo ok", 60, 240);
        assert!(s.contains("-c --sort=name"));
        assert!(s.contains("sha256sum"));
        assert!(s.contains(".sentinela-src-"));
        assert!(s.contains("__SENTINELA_COLAB_UPLOAD_S__="));
        let remoto = script_colab_remoto("replica-sonido", "replica-sonido", 8, &plan_demo(&["check"]));
        assert!(remoto.contains("__SENTINELA_COLAB_SRC_CACHE__=1"));
    }

    #[test]
    fn sg52_sin_cache_cargo_tras_medicion_fase0() {
        // Fase 0 (2026-12-23): t_fetch ~2 s (sentinela) frente a ~120 s de subir
        // la cache de 346 MB por sesion fría; ninguna capa supera 2x su subida.
        let w = TrabajadorOverflow { id: "colab-1".into(), tipo: "colab".into(), jobs: 8, ..Default::default() };
        let dest = DestinoColab { dir_remoto: "~/taller", id: "replica-sonido", dir_local: "replica-sonido", hermanas: &[], exclusiones: &[], servir_ref: false, dist: None };
        let s = script_dev66_con(&dest, &w, "echo ok", 60, 240);
        assert!(!s.contains("CACHE_TAR"));
        assert!(!s.contains("colab-cache"));
        assert!(!s.contains(".sentinela-cargo-"));
        let remoto = script_colab_remoto("replica-sonido", "replica-sonido", 8, &plan_demo(&["check"]));
        assert!(!remoto.contains("/content/cargo-cache.tar.gz"));
        assert!(!remoto.contains("CSHA_R"));
        assert!(remoto.contains("/content/node22/bin/node"));
        let excl_ref = vec!["ref".to_owned()];
        let dest_ref = DestinoColab { dir_remoto: "~/taller", id: "replica-sonido", dir_local: "replica-sonido", hermanas: &[], exclusiones: &excl_ref, servir_ref: true, dist: None };
        let sref = script_dev66_con(&dest_ref, &w, "echo ok", 60, 240);
        assert!(sref.contains("/content/ref.tar.gz") && sref.contains(".sentinela-ref-") && sref.contains("colab-ref-"), "falta la capa ref");
        assert!(!s.contains("ref.tar.gz"), "sin servir_ref no debe subir ref");
        assert!(remoto.contains("__SENTINELA_COLAB_REF_EXTRACT__=1"));
        assert!(remoto.contains("[ ! -d \"/content/ws/replica-sonido/ref\" ]"), "SG-143: ref debe re-extraerse si falta el directorio aunque el .ok siga");
    }

    #[test]
    fn detener_apaga_todas_las_sesiones_del_pool() {
        let pool: Vec<String> = ["taller-cpu", "taller-cpu-2", "taller-cpu-3", "taller-cpu-4", "taller-cpu-5", "taller-cpu-6"].iter().map(|s| s.to_string()).collect();
        let s = super::super::colab_cli::script_detener_taller(&pool);
        for n in ["taller-cpu", "taller-cpu-2", "taller-cpu-3", "taller-cpu-4", "taller-cpu-5", "taller-cpu-6"] {
            assert!(s.contains(n), "falta {n}");
        }
        assert!(s.contains("colab stop -s"));
        assert!(s.contains("colab usage"));
    }

    #[test]
    fn limpiar_huerfanas_usa_la_api_de_colab_solo_con_endpoints_sin_sesion_local() {
        let s = super::super::colab_cli::script_limpiar_huerfanas();
        assert!(s.contains("sync_sessions"));
        assert!(s.contains("state.client.unassign"));
        assert!(s.contains("not in k"));
        assert!(s.contains("colab usage"));
    }

    #[test]
    fn fallo_de_cargo_con_saldo_normal_no_es_cuota_agotada() {
        let fixture = include_str!("../../tests/fixtures/colab_falso_cuota.txt");
        assert_eq!(clasificar_salida_colab(0, fixture), Clase::Codigo(101));
        let sin_marca = fixture.replace("__SENTINELA_COLAB_RC__=101\n", "");
        assert_eq!(clasificar_salida_colab(1, &sin_marca), Clase::Infra);
        assert_eq!(clasificar_salida_colab(0, &sin_marca), Clase::Infra);
        assert_eq!(clasificar_salida_colab(0, "[colab] Allocation refused (precondition failed)"), Clase::Infra);
        // SG-105: ni con RC=0 (la plantilla cierra sin correr el comando si Google rechaza la asignacion).
        assert_eq!(clasificar_salida_colab(0, "[colab] Allocation refused\n__SENTINELA_COLAB_RC__=0"), Clase::Infra);
        let real = "error: build\n__SENTINELA_COLAB_RC__=1\nQuota exceeded: compute units exhausted";
        assert_eq!(clasificar_salida_colab(1, real), Clase::CuotaAgotada);
    }

    #[test]
    fn extrae_marcadores_de_salida_colab() {
        let log = "compilando...\n__SENTINELA_COLAB_BYTES__=12345\n__SENTINELA_COLAB_RC__=0\n";
        assert_eq!(extraer_marcador_u64(log, "__SENTINELA_COLAB_BYTES__="), Some(12345));
        assert_eq!(extraer_marcador_i32(log, "__SENTINELA_COLAB_RC__="), Some(0));
        assert_eq!(extraer_marcador_i32("Connection was lost", "__SENTINELA_COLAB_RC__="), None);
    }

    #[test]
    fn sg146_src_y_ref_pequenos_no_confian_de_cache_sin_archivo() {
        let plantilla = std::fs::read_to_string(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../scripts/colab-dev66.sh")).unwrap_or_default();
        assert!(plantilla.contains("BYTES\" -lt 5242880"), "src pequeno debe subirse aunque el sha local coincida");
        assert!(plantilla.contains("test -f /content/src.tar.gz && test -f /content/.sentinela-src-%s.ok"), "la cache remota de src debe exigir el tar");
        let w = TrabajadorOverflow { id: "colab-1".into(), tipo: "colab".into(), jobs: 8, ..Default::default() };
        let excl = vec!["ref".to_owned()];
        let dest = DestinoColab { dir_remoto: "~/taller", id: "replica-sonido", dir_local: "replica-sonido", hermanas: &[], exclusiones: &excl, servir_ref: true, dist: None };
        let s = script_dev66_con(&dest, &w, "echo ok", 60, 240);
        assert!(s.contains("\"$RB\" -lt 5242880"), "ref pequeno debe subirse aunque el sha local coincida");
        assert!(s.contains("test -f /content/ref.tar.gz && test -f /content/.sentinela-ref-%s.ok"), "la cache remota de ref debe exigir el tar");
    }

    #[test]
    fn sg155_cache_grande_verifica_remoto_aunque_sha_coincida() {
        let plantilla = std::fs::read_to_string(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../scripts/colab-dev66.sh")).unwrap_or_default();
        assert!(plantilla.contains("] && [ \"$BYTES\" -ge 5242880 ]; then printf"), "src grande con sha coincidente debe verificar el remoto");
        assert!(!plantilla.contains("if [ \"$SUBE\" = 1 ] && [ \"$BYTES\" -ge 5242880 ]"), "no debe saltarse la verificacion remota cuando SUBE=0");
        let w = TrabajadorOverflow { id: "colab-1".into(), tipo: "colab".into(), jobs: 8, ..Default::default() };
        let excl = vec!["ref".to_owned()];
        let dest = DestinoColab { dir_remoto: "~/taller", id: "replica-sonido", dir_local: "replica-sonido", hermanas: &[], exclusiones: &excl, servir_ref: true, dist: None };
        let s = script_dev66_con(&dest, &w, "echo ok", 60, 240);
        assert!(s.contains("] && [ \"$RB\" -ge 5242880 ]; then printf"), "ref grande con sha coincidente debe verificar el remoto");
        assert!(!s.contains("if [ \"$SUBER\" = 1 ] && [ \"$RB\" -ge 5242880 ]"), "no debe saltarse la verificacion remota de ref cuando SUBER=0");
    }

    #[test]
    fn sg148_timeout_no_reintenta_y_tar_reintenta() {
        let plantilla = std::fs::read_to_string(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../scripts/colab-dev66.sh")).unwrap_or_default();
        assert!(plantilla.contains("crear_tar()"), "tar debe reintentarse una vez");
        assert!(plantilla.contains("if ! crear_tar"), "el primer fallo de tar no debe abortar");
        assert!(plantilla.contains("RC_CELDA=0; wait $PID_CELDA"), "hay que capturar el RC de la celda");
        assert!(plantilla.contains("[ \"$RC_CELDA\" = 124 ]"), "timeout no debe reintentar");
        assert!(plantilla.contains("__SENTINELA_COLAB_RC__=124"), "timeout deja RC explicito");
        assert!(plantilla.contains("timeout -k 10 %%timeout_s%% colab exec"), "timeout con KILL de respaldo");
        assert!(plantilla.contains("sin RC tras reconexión de websocket"), "si el reintento tampoco cierra, la causa es visible");
        let timeout = "colab: tiempo agotado tras 1200s (sin reintento)
__SENTINELA_COLAB_TIMEOUT__=1
__SENTINELA_COLAB_RC__=124
";
        assert_eq!(clasificar_salida_colab(0, timeout), Clase::Codigo(124));
    }

    #[test]
    fn v14_espera_reactiva_y_sin_crear_duplicado() {
        let plantilla = include_str!("../../../../scripts/colab-dev66.sh");
        assert!(plantilla.contains("do sleep 2;"), "la espera de la celda debe ser reactiva (<= 2 s): {plantilla}");
        assert!(!plantilla.contains("sleep 15"), "sin sleep 15 en el bucle de la celda: {plantilla}");
        assert_eq!(plantilla.matches("crear;").count(), 1, "crear no debe duplicarse: {plantilla}");
        assert!(plantilla.contains("base64 -d > \"$SCR\"; crear;"), "la sesión se asegura antes de correr la celda");
    }

    #[test]
    fn sg153_sesion_se_crea_antes_de_correr_celda() {
        let plantilla = std::fs::read_to_string(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../scripts/colab-dev66.sh")).unwrap_or_default();
        assert!(plantilla.contains("base64 -d > \"$SCR\"; crear;"), "la sesión debe asegurarse antes de correr la celda");
    }

    #[test]
    fn sg169_plantilla_conserva_rc_de_log_y_err() {
        let plantilla = std::fs::read_to_string(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../scripts/colab-dev66.sh")).unwrap_or_default();
        assert!(plantilla.contains("grep -hE '__SENTINELA_COLAB_(GLIBC|SRC_CACHE|REF_EXTRACT|RC|STALL)__=' \"$LOG_ERR\" \"$LOG\""), "el RC debe recuperarse aunque caiga en stdout: {plantilla}");
        assert_eq!(clasificar_salida_colab(1, "vitest run\n__SENTINELA_COLAB_RC__=1\n"), Clase::Codigo(1));
        assert_eq!(clasificar_salida_colab(1, "SyntaxError: Unexpected token\n__SENTINELA_COLAB_RC__=1\n"), Clase::Codigo(1));
    }

    #[test]
    fn sg168_plantilla_sin_usage_y_bytes_subidos() {
        let plantilla = std::fs::read_to_string(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../scripts/colab-dev66.sh")).unwrap_or_default();
        assert!(!plantilla.contains("colab usage"), "la plantilla no debe gastar una llamada extra a colab usage");
        assert!(plantilla.contains("__SENTINELA_COLAB_BYTES_SUBIDOS__=$BYTES_SUBIDOS"));
        assert!(plantilla.contains("BYTES_SUBIDOS=0; if [ \"$SUBE\" = 1 ]; then BYTES_SUBIDOS=$BYTES; fi"));
        assert_eq!(super::bytes_subidos("__SENTINELA_COLAB_BYTES__=100\n__SENTINELA_COLAB_BYTES_SUBIDOS__=0\n"), 0);
        assert_eq!(super::bytes_subidos("__SENTINELA_COLAB_BYTES__=100\n"), 100);
    }

    #[test]
    fn sg145_out_clasifica_ejecutado() {
        let dir = std::env::temp_dir().join(format!("sentinela-sg145-colab-{}", std::process::id()));
        assert!(std::fs::create_dir_all(&dir).is_ok());
        let destino = dir.join("out.txt");
        let mut cmd = std::process::Command::new("sh");
        cmd.args(["-c", "printf 'ok\\n'; printf '__SENTINELA_COLAB_RC__=0\\n'"]);
        let (_, _, cola) = crate::overflow::transmitir_a_fichero(cmd, &destino, true).expect("transmitir");
        assert_eq!(clasificar_salida_colab(0, &cola), Clase::Codigo(0));
        let contenido = std::fs::read_to_string(&destino).unwrap_or_default();
        assert_eq!(contenido.trim(), "ok");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sg204_cajas_por_prioridad_sin_cooldown() {
        let fs = TrabajadorOverflow { id: "freestyle-1".into(), tipo: "freestyle".into(), prioridad: 6, ..Default::default() };
        let ib = TrabajadorOverflow { id: "instabox-1".into(), tipo: "instabox".into(), prioridad: 7, ..Default::default() };
        let colab = TrabajadorOverflow { id: "colab-1".into(), tipo: "colab".into(), prioridad: 0, ..Default::default() };
        let gpu = TrabajadorOverflow { id: "colab-gpu".into(), tipo: "colab-gpu".into(), prioridad: 1, ..Default::default() };
        let cajas = super::cajas_candidatas(&[ib.clone(), colab, fs.clone(), gpu]);
        assert_eq!(cajas.iter().map(|w| w.id.as_str()).collect::<Vec<_>>(), vec!["freestyle-1", "instabox-1"]);
        let mut fs_tarde = fs;
        fs_tarde.prioridad = 9;
        let cajas = super::cajas_candidatas(&[fs_tarde, ib]);
        assert_eq!(cajas.iter().map(|w| w.id.as_str()).collect::<Vec<_>>(), vec!["instabox-1", "freestyle-1"]);
        assert!(super::cajas_candidatas(&[]).is_empty());
    }

    #[test]
    fn sg204_run_colab_cae_a_caja() {
        assert!(super::cae_a_cajas(false, false), "run --colab sin hueco cae a cajas");
        assert!(!super::cae_a_cajas(true, false), "--colab-gpu no cae a cajas");
        assert!(!super::cae_a_cajas(false, true), "--solo-subir no cae a cajas");
        let ws = vec![
            TrabajadorOverflow { id: "colab-1".into(), tipo: "colab".into(), prioridad: 0, ..Default::default() },
            TrabajadorOverflow { id: "instabox-1".into(), tipo: "instabox".into(), prioridad: 7, ..Default::default() },
            TrabajadorOverflow { id: "freestyle-1".into(), tipo: "freestyle".into(), prioridad: 6, ..Default::default() },
        ];
        let cajas = super::cajas_candidatas(&ws);
        assert_eq!(cajas.first().map(|w| w.id.as_str()), Some("freestyle-1"), "la primera caja es la de menor prioridad");
        assert!(cajas.iter().all(|w| w.tipo == "freestyle" || w.tipo == "instabox"), "las Colab no entran como cajas");
    }
    #[test]
    fn sg208_plan_env_llega_a_colab() {
        let mut p = plan_demo(&["check"]);
        p.env = vec![
            "RUSTFLAGS=-C target-feature=+crt-static --remap-path-prefix=/content=/build".into(),
            "SQLX_OFFLINE=true".into(),
            "1MALA=x".into(),
        ];
        let s = script_colab_remoto("replica-sonido", "replica-sonido", 8, &p);
        assert!(s.contains("export RUSTFLAGS='\\''-C target-feature=+crt-static --remap-path-prefix=/content=/build'\\''; "), "el valor va citado dentro de la celda: {s}");
        assert!(s.contains("export SQLX_OFFLINE='\\''true'\\''; "), "el valor de --env va citado como en la 66: {s}");
        assert!(!s.contains("1MALA"), "un nombre invalido no llega a la celda: {s}");
        let sin = script_colab_remoto("replica-sonido", "replica-sonido", 8, &plan_demo(&["check"]));
        assert!(!sin.contains("export RUSTFLAGS"), "sin --env no se inventa entorno: {sin}");
    }

    #[test]
    fn sg208_dist_front_viaja_como_capa_aparte() {
        let w = TrabajadorOverflow { id: "colab-1".into(), tipo: "colab".into(), maquina: "taller-cpu".into(), jobs: 8, ..Default::default() };
        let dest = DestinoColab { dir_remoto: "~/taller", id: "granulador-vst", dir_local: "granulador-vst", hermanas: &[], exclusiones: &["interfaz/dist".to_owned()], servir_ref: false, dist: Some("interfaz/dist") };
        let s = script_dev66_con(&dest, &w, "echo ok", 60, 240);
        assert!(s.contains("/content/dist-granulador-vst.tar.gz"), "{s}");
        assert!(s.contains("colab-dist-taller-cpu-granulador-vst.sha"), "{s}");
        assert!(s.contains("tar -cf - --sort=name --directory='~/taller' 'granulador-vst/interfaz/dist'"), "{s}");
        assert!(s.contains(".sentinela-dist-granulador-vst-%s.ok"), "{s}");
        let sin = DestinoColab { dist: None, ..dest };
        let s2 = script_dev66_con(&sin, &w, "echo ok", 60, 240);
        assert!(!s2.contains("dist-granulador-vst.tar.gz"), "sin distFront no hay capa dist: {s2}");
        let celda = script_colab_remoto_con("granulador-vst", "granulador-vst", 8, &plan_demo(&["xwin", "build"]), Some("interfaz/dist"));
        assert!(celda.contains("if [ -f /content/dist-granulador-vst.tar.gz ]"), "{celda}");
        assert!(celda.contains("tar -xzf /content/dist-granulador-vst.tar.gz -C /content/ws"), "{celda}");
        assert!(celda.contains("\"/content/ws/granulador-vst/interfaz/dist\""), "{celda}");
        let dist_pos = celda.find("dist-granulador-vst.tar.gz").unwrap_or(usize::MAX);
        let cargo_pos = celda.find("cargo '\\''xwin").unwrap_or(0);
        assert!(dist_pos < cargo_pos, "la capa se extrae antes de cargo: {celda}");
        let sin_dist = script_colab_remoto("granulador-vst", "granulador-vst", 8, &plan_demo(&["xwin", "build"]));
        assert!(!sin_dist.contains("dist-granulador-vst.tar.gz"), "{sin_dist}");
    }

    #[test]
    fn sg208_plantilla_renderizada_pasa_bash_n() {
        let w = TrabajadorOverflow { id: "colab-1".into(), tipo: "colab".into(), maquina: "taller-cpu".into(), jobs: 8, ..Default::default() };
        let dest = DestinoColab { dir_remoto: "~/taller", id: "granulador-vst", dir_local: "granulador-vst", hermanas: &[], exclusiones: &["interfaz/dist".to_owned()], servir_ref: false, dist: Some("interfaz/dist") };
        let s = script_dev66_con(&dest, &w, "echo ok", 60, 240);
        let ruta = std::env::temp_dir().join(format!("sentinela-sg208-dev66-{}.sh", std::process::id()));
        if std::fs::write(&ruta, &s).is_err() { return; }
        if let Ok(salida) = std::process::Command::new("bash").args(["-n"]).arg(&ruta).output() {
            assert!(salida.status.success(), "bash -n: {}", String::from_utf8_lossy(&salida.stderr));
        }
        let _ = std::fs::remove_file(&ruta);
    }

    #[test]
    fn sg209_xwin_preflight_cubre_vm_nueva_con_cargo_xwin_cacheado() {
        let s = script_colab_remoto("replica-sonido", "replica-sonido", 8, &plan_demo(&["xwin", "build"]));
        assert!(s.contains("export XWIN_CACHE_DIR=/content/xwin-cache"), "{s}");
        assert!(s.contains("if ! command -v ld.lld"), "el apt ya no depende de que falte cargo-xwin: {s}");
        assert!(s.contains("apt-get install -y -qq --no-install-recommends lld llvm clang"), "{s}");
        assert!(s.contains("ln -sf \"$(command -v clang-cl-18 2>/dev/null || command -v clang)\" /content/cargo/bin/clang-cl"), "symlink clang-cl: {s}");
        assert!(s.contains("ln -sf \"$(command -v llvm-ar-18 2>/dev/null || command -v llvm-ar)\" /content/cargo/bin/llvm-ar"), "symlink llvm-ar: {s}");
        assert!(s.contains("rustup target list --installed 2>/dev/null | grep -qx x86_64-pc-windows-msvc || rustup target add x86_64-pc-windows-msvc"), "target windows siempre comprobado: {s}");
        assert!(s.contains("cargo install --locked cargo-xwin --version 0.25.0"), "cargo-xwin fijado: {s}");
        assert!(s.contains("[colab-prep] xwin: falta cargo-xwin, clang-cl o llvm-ar"), "aviso visible si falta algo: {s}");
        let sin = script_colab_remoto("replica-sonido", "replica-sonido", 8, &plan_demo(&["build"]));
        assert!(!sin.contains("cargo-xwin") && !sin.contains("XWIN_CACHE_DIR"), "sin xwin no se toca nada: {sin}");
    }

    /// SG-221: el bloque `--traer` baja los archivos tras el comando solo si terminó en 0, en trozos de 1 MiB.
    #[test]
    fn sg221_bloque_traer_emite_marcadores_y_trocea() {
        let descargas = vec![crate::overflow::Descarga {
            remoto: "/content/target/separador-vst/x86_64-pc-windows-msvc/release/separador_vst.dll".into(),
            local: PathBuf::from("C:/tmp/separador-vst/win/separador_vst.dll"),
        }];
        let bloque = super::bloque_traer(&descargas);
        assert!(bloque.starts_with("if [ \"$RC\" = 0 ]; then "), "{bloque}");
        assert!(bloque.contains("__SENTINELA_COLAB_TRAER__=INI 0 $S $H"), "{bloque}");
        assert!(bloque.contains("base64 -w 1048576"), "{bloque}");
        assert!(bloque.contains("__SENTINELA_COLAB_TRAER__=FIN 0"), "{bloque}");
        assert!(bloque.contains("__SENTINELA_COLAB_TRAER__=ERR 0 no existe en la VM"), "{bloque}");
        assert!(super::bloque_traer(&[]).is_empty());
        let celda = super::script_colab_shell_con("x", "x", 8, "", "", "true", &bloque);
        assert!(celda.contains("__SENTINELA_COLAB_TRAER__=INI 0"), "la celda lleva el bloque traer: {celda}");
        let sin = super::script_colab_shell("x", "x", 8, "", "", "true");
        assert!(!sin.contains("__SENTINELA_COLAB_TRAER__"), "sin --traer no hay bloque");
        let script = format!("{}{}", super::celda_preambulo("x", 8, "", ""), super::celda_cierre("x", "true", &bloque));
        let ruta = std::env::temp_dir().join(format!("sentinela-sg221-celda-{}.sh", std::process::id()));
        if std::fs::write(&ruta, &script).is_ok() {
            if let Ok(salida) = std::process::Command::new("bash").args(["-n"]).arg(&ruta).output() {
                assert!(salida.status.success(), "bash -n: {}", String::from_utf8_lossy(&salida.stderr));
            }
            let _ = std::fs::remove_file(&ruta);
        }
    }

    /// V161: la sonda de glibc viaja con marca por sesión y se lee de vuelta; sin sesiones vivas
    /// (consulta fiable y ningún worker vivo) el pool no espera y cae a la 66.
    #[test]
    fn v161_sonda_glibc_y_sin_sesiones_vivas() {
        let sonda = super::super::colab_cli::sonda_glibc("taller-cpu");
        assert!(sonda.contains("__SENTINELA_GLIBC_VM__=taller-cpu "), "{sonda}");
        assert!(sonda.contains("colab exec -s 'taller-cpu' --timeout 0"), "{sonda}");
        assert!(sonda.contains("ldd --version"), "{sonda}");
        let salida = "__SENTINELA_GLIBC_VM__=taller-cpu ldd (Ubuntu GLIBC 2.39-0ubuntu8.14) 2.39\nruido\n__SENTINELA_GLIBC_VM__=taller-cpu-2 \n";
        assert_eq!(super::super::colab_cli::glibcs_de_salida(salida), vec![("taller-cpu".to_owned(), (2, 39))]);
        let w = |id: &str, maquina: &str| TrabajadorOverflow { id: id.into(), tipo: "colab".into(), maquina: maquina.into(), ..Default::default() };
        let ws = vec![w("colab-1", "taller-cpu"), w("colab-2", "taller-cpu-2")];
        assert!(super::super::preparacion::sin_sesiones_vivas(&Some(vec![]), &ws, false));
        assert!(!super::super::preparacion::sin_sesiones_vivas(&Some(vec!["taller-cpu".to_owned()]), &ws, false));
        assert!(!super::super::preparacion::sin_sesiones_vivas(&None, &ws, false), "sin consulta fiable no se descarta nada");
        assert!(!super::super::preparacion::sin_sesiones_vivas(&Some(vec![]), &ws, true), "la GPU va por su slot");
    }

    /// V163 (SG-230): reponer la sesión Colab que falta solo dentro del tope `max_activas` y con
    /// saldo suficiente; una viva fuera del tope ocupa cupo de la cuenta.
    #[test]
    fn v163_sesiones_a_reponer_respeta_tope_y_saldo() {
        let mk = |id: &str, prioridad: u64, maq: &str| TrabajadorOverflow { id: id.into(), tipo: "colab".into(), prioridad, maquina: maq.into(), ..Default::default() };
        let ws = vec![mk("colab-1", 0, "taller-cpu"), mk("colab-2", 1, "taller-cpu-2"), mk("colab-3", 2, "taller-cpu-3")];
        let en_tope = super::super::colab_cli::colab_en_tope(&ws, 2);
        assert_eq!(en_tope, vec!["colab-1".to_owned(), "colab-2".to_owned()]);
        let reponer = |vivas: &[&str]| {
            let vivas: Vec<String> = vivas.iter().map(|s| (*s).to_owned()).collect();
            super::super::colab_cli::sesiones_a_reponer(&ws, &en_tope, &vivas, 2)
        };
        assert_eq!(reponer(&["taller-cpu"]), vec!["taller-cpu-2".to_owned()], "con 1/2 vivas se repone la que falta");
        assert!(reponer(&["taller-cpu", "taller-cpu-2"]).is_empty(), "con 2/2 no se crea nada");
        assert_eq!(reponer(&[]), vec!["taller-cpu".to_owned(), "taller-cpu-2".to_owned()], "con 0/2 se reponen las dos del tope, nunca colab-3");
        assert_eq!(reponer(&["taller-cpu-3"]), vec!["taller-cpu".to_owned()], "una viva fuera del tope ocupa cupo de la cuenta");
        let falta = vec!["taller-cpu-2".to_owned()];
        assert!(super::super::colab_cli::debe_reponer(Some(160.0), &falta), "saldo alto repone");
        assert!(!super::super::colab_cli::debe_reponer(Some(99.9), &falta), "saldo bajo no repone");
        assert!(!super::super::colab_cli::debe_reponer(None, &falta), "sin saldo en caché no repone");
        assert!(!super::super::colab_cli::debe_reponer(Some(160.0), &[]), "sin faltantes no repone");
        assert_eq!(super::super::colab_cli::parsear_saldo_cu("160.58 CU (~618h, 0.52/hr, 2 ses activas)"), Some(160.58));
        assert_eq!(super::super::colab_cli::parsear_saldo_cu("sin cache (`sentinela ruta --vivo`)"), None);
    }
