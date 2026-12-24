use super::*;

fn bd() -> BaseDatos {
    BaseDatos { usuario: "dev".into(), socket: "/var/run/postgresql".into(), pg_dump_local: None }
}

fn plan(args: &[&str]) -> Plan {
    Plan {
        id: "app".into(), raiz: PathBuf::from("/area/app"),
        rutas: Rutas {
            dir_remoto: "~/taller/app".into(), dir_logs: "~/taller/_logs/app".into(),
            target: "/var/tmp/glory-target/app_main".into(),
        },
        args: args.iter().map(|s| (*s).to_owned()).collect(),
        env: Vec::new(), prepath: Vec::new(),
        nombre_bd: None, base_bd: None, semilla: None, stall_s: None,
    }
}

    #[test]
    fn sg78_cargo_run_release_se_redirige_a_colab() {
        let m = super::bloqueo_cargo_run(&["run".into(), "--release".into()]).unwrap_or_default();
        assert!(m.contains("run --colab"), "{m}");
        assert!(super::bloqueo_cargo_run(&["run".into(), "--profile".into(), "release-rapido".into()]).is_some());
        assert!(super::bloqueo_cargo_run(&["run".into()]).is_none(), "run dev corto sigue en la 66");
        assert!(super::bloqueo_cargo_run(&["build".into(), "--release".into()]).is_none());
    }

#[test]
fn la_base_del_subcomando_es_la_del_up() {
    let toml = "[package]\nname = \"glory-backend\"\n";
    assert_eq!(entorno::nombre_base(toml, "feat/x-1", None).ok().flatten().as_deref(), Some("glory_backend_feat_x_1"));
    assert_eq!(entorno::nombre_base(toml, "main", Some("kamples")).ok().flatten().as_deref(), Some("kamples"));
    assert_eq!(entorno::nombre_base("[workspace]\nmembers = []\n", "main", None).ok().flatten(), None);
}

#[test]
fn xwin_lleva_su_target_si_o_si() {
    let sin = con_target(&["xwin".into(), "build".into()]);
    assert_eq!(sin.last().map(String::as_str), Some(TARGET_WINDOWS));
    assert!(sin.contains(&"--target".to_owned()));
    let con = vec!["xwin".to_owned(), "build".to_owned(), "--target".to_owned(), "aarch64-pc-windows-msvc".to_owned()];
    assert_eq!(con_target(&con), con, "un target explícito no se toca");
    let test = vec!["test".to_owned()];
    assert_eq!(con_target(&test), test);
}

#[test]
fn el_lock_sale_de_la_carpeta_de_su_manifiesto() {
    assert_eq!(carpeta_del_lock(&["update".into()]), ".");
    assert_eq!(carpeta_del_lock(&["update".into(), "--manifest-path".into(), "pulse/Cargo.toml".into()]), "pulse");
    assert_eq!(carpeta_del_lock(&["update".into(), "--manifest-path=pulse/Cargo.toml".into()]), "pulse");
    assert_eq!(carpeta_del_lock(&["update".into(), "--manifest-path".into(), r"pulse\Cargo.toml".into()]), "pulse");
    assert!(escribe_lock(&["update".into()]));
    assert!(!escribe_lock(&["test".into()]));
}

#[test]
fn la_orden_crea_la_base_antes_de_cargo() {
    let mut p = plan(&["test"]);
    p.nombre_bd = Some("app_feat".into());
    p.base_bd = Some("app".into());
    p.semilla = Some("scripts/s.sql".into());
    let ajustes = Ajustes {
        lugar: "taller".into(), host: "dev66".into(), modo: "cohospedado".into(), dir_remoto: "/home/dev/taller".into(),
        target_base: "/var/tmp/glory-target".into(), lock: "/usr/local/bin/cm-heavy".into(),
    };
    let orden = orden_remota(&p, &ajustes, &bd(), true, None);
    let crear = orden.find("CREATE DATABASE").unwrap_or(usize::MAX);
    let clon = orden.find("pg_dump").unwrap_or(usize::MAX);
    let cargo = orden.find("cargo test").unwrap_or(usize::MAX);
    assert!(crear < clon && clon < cargo, "{orden}");
    assert!(orden.contains("SQLX_OFFLINE=true"), "{orden}");
    assert!(orden.contains("postgres://dev@%2Fvar%2Frun%2Fpostgresql/app_feat"), "{orden}");
    assert!(orden.contains("/usr/local/bin/cm-heavy cargo"), "{orden}");
    let mut main = p.clone();
    main.nombre_bd = Some("app".into());
    main.base_bd = None;
    assert!(!orden_remota(&main, &ajustes, &bd(), false, None).contains("pg_dump"));
}

fn ajustes() -> Ajustes {
    Ajustes {
        lugar: "taller".into(), host: "dev66".into(), modo: "cohospedado".into(), dir_remoto: "/home/dev/taller".into(),
        target_base: "/var/tmp/glory-target".into(), lock: "/usr/local/bin/cm-heavy".into(),
    }
}

#[test]
fn el_entorno_extra_llega_al_taller_citado() {
    let mut p = plan(&["xwin", "build"]);
    p.env = vec!["RUSTFLAGS=-C link-arg=a b".into()];
    p.prepath = vec!["/home/dev/.local/bin".into()];
    let orden = orden_remota(&p, &ajustes(), &bd(), false, None);
    assert!(orden.contains("RUSTFLAGS=") && orden.contains("-C link-arg=a b"), "{orden}");
    assert!(orden.contains("/home/dev/.local/bin"), "{orden}");
    assert!(orden.contains(":\"$PATH\""), "{orden}");
    assert!(orden.contains("XWIN_CACHE_DIR=~"), "{orden}");
}

#[test]
fn los_flags_del_taller_no_llegan_a_cargo() {
    let args: Vec<String> = ["--env=A=1", "--prepath=/x", "--proyecto=app", "--local", "--dry-run", "--stall-s=300", "--stall-s", "45", "test", "-p", "app"]
        .iter().map(|s| (*s).to_owned()).collect();
    let Ok((env, prepath, proyecto, cargo, _local_ram, stall_s)) = partir_flags(&args) else { return };
    assert_eq!(stall_s, Some(45));
    assert_eq!(proyecto.as_deref(), Some("app"));
    assert_eq!(env, vec!["A=1".to_owned()]);
    assert_eq!(prepath, vec!["/x".to_owned()]);
    assert_eq!(cargo, vec!["test".to_owned(), "-p".to_owned(), "app".to_owned()]);
    assert!(partir_flags(&["--local-ram".into(), "check".into()]).is_ok_and(|f| f.4 && f.3 == vec!["check".to_owned()]));
    assert!(partir_flags(&["--env=1A=x".into()]).is_err());
    assert!(partir_flags(&["--env=SOLO".into()]).is_err());
    assert!(nombre_de_variable("A=1"));
    assert!(!nombre_de_variable("A"));
}

#[test]
fn la_sonda_pide_marca_caliente_de_estos_args() {
    let p = plan(&["test", "--no-default-features", "los_picos_y_el_recorte"]);
    let orden = orden_remota(&p, &ajustes(), &bd(), false, Some(15));
    let marca = marca_caliente(&p);
    assert!(marca.starts_with("/var/tmp/glory-target/app_main/.sentinela-caliente-") && marca.len() == "/var/tmp/glory-target/app_main/.sentinela-caliente-".len() + 16, "{marca}");
    assert!(orden.contains("[ -f "), "{orden}");
    assert!(orden.contains("-lt 86400"), "marca de menos de 24 h: {orden}");
    assert!(orden.contains("rc=$?; touch ") && orden.contains("exit $rc"), "{orden}");
    assert_eq!(orden.matches(&marca).count(), 3, "marca en sonda y touch: {orden}");
    assert!(!orden.contains("[ -d "), "{orden}");
    // Args distintos no comparten marca: un `--no-default-features` no hereda la calidez de `test`.
    assert_ne!(marca_caliente(&plan(&["test"])), marca);
    let normal = orden_remota(&plan(&["test"]), &ajustes(), &bd(), false, None);
    assert!(normal.contains("rc=$?; touch ") && normal.contains(&marca_caliente(&plan(&["test"]))), "{normal}");
}

#[test]
fn marcas_distintas_con_prefijo_largo_compartido() {
    let base = "test ".repeat(30);
    let sufijo_a = format!("{base}alpha");
    let sufijo_b = format!("{base}beta");
    assert_ne!(marca_caliente(&plan(&["test", &sufijo_a])), marca_caliente(&plan(&["test", &sufijo_b])));
}

#[test]
fn sin_base_de_datos_la_orden_no_lleva_sqlx_ni_url() {
    let orden = orden_remota(&plan(&["check"]), &ajustes(), &bd(), false, None);
    assert!(!orden.contains("DATABASE_URL"), "{orden}");
    assert!(!orden.contains("SQLX_OFFLINE"), "{orden}");
    assert!(orden.starts_with("bash -lc "), "{orden}");
    assert!(orden.contains("CARGO_PROFILE_DEV_DEBUG=line-tables-only"), "{orden}");
    assert!(orden.contains("command -v sccache") && orden.contains("SCCACHE_CACHE_SIZE=80G"), "{orden}");
}

#[test]
fn la_suite_sin_filtro_se_detecta_entre_flags() {
    let v = |xs: &[&str]| xs.iter().map(|s| (*s).to_owned()).collect::<Vec<String>>();
    assert!(!tiene_filtro(&v(&["--workspace"])));
    assert!(!tiene_filtro(&v(&["-p", "app", "--no-default-features"])));
    assert!(!tiene_filtro(&v(&["--features", "x", "--", "--nocapture"])));
    assert!(tiene_filtro(&v(&["mi_filtro"])));
    assert!(tiene_filtro(&v(&["-p", "app", "mi_filtro"])));
    assert!(tiene_filtro(&v(&["--", "mi_filtro"])));
    // SG-89: `--test <archivo>` (con espacio o con `=`) es una suite acotada.
    assert!(tiene_filtro(&v(&["--test", "f2_nucleo"])));
    assert!(tiene_filtro(&v(&["--test=f2_nucleo"])));
    assert!(!tiene_filtro(&v(&["--test"])));
    assert!(!tiene_filtro(&v(&["--workspace", "--test"])));
}

#[test]
fn completa_y_motivo_no_llegan_a_cargo() {
    let args: Vec<String> = ["test", "--completa", "--motivo", "pre-deploy v2", "-p", "app"]
        .iter().map(|s| (*s).to_owned()).collect();
    let (completa, motivo, resto) = partir_completa(&args);
    assert!(completa);
    assert_eq!(motivo.as_deref(), Some("pre-deploy v2"));
    assert_eq!(resto, vec!["test".to_owned(), "-p".to_owned(), "app".to_owned()]);
    let (c2, m2, r2) = partir_completa(&["test".to_owned(), "--motivo=porque sí".to_owned()]);
    assert!(!c2);
    assert_eq!(m2.as_deref(), Some("porque sí"));
    assert_eq!(r2, vec!["test".to_owned()]);
}

#[test]
fn usa_bd_mira_ficha_y_sqlx_no_el_nombre_del_paquete() {
    use crate::taller::ProyectoTaller;
    let paquete = "[package]\nname = \"limpiador-pc\"\n";
    assert!(!usa_bd(&ProyectoTaller::default(), paquete));
    assert!(!usa_bd(&ProyectoTaller { bd: Some(false), ..Default::default() }, paquete));
    assert!(usa_bd(&ProyectoTaller { bd: Some(true), ..Default::default() }, paquete));
    assert!(usa_bd(&ProyectoTaller { basedatos: Some("app".into()), ..Default::default() }, paquete));
    let con_sqlx_postgres = "[package]\nname = \"app\"\n[dependencies]\nsqlx = { version = \"0.8\", features = [\"runtime-tokio\", \"postgres\"] }\n";
    assert!(usa_bd(&ProyectoTaller::default(), con_sqlx_postgres));
    assert!(!usa_bd(&ProyectoTaller { bd: Some(false), ..Default::default() }, con_sqlx_postgres));
    // SG-88: `sqlx` solo sqlite (cap-rust) no exige Postgres en el overflow.
    let con_sqlx_sqlite = "[package]\nname = \"app\"\n[dependencies]\nsqlx = { version = \"0.8\", features = [\"runtime-tokio\", \"sqlite\"] }\n";
    assert!(!usa_bd(&ProyectoTaller::default(), con_sqlx_sqlite));
    assert!(usa_bd(&ProyectoTaller { bd: Some(true), ..Default::default() }, con_sqlx_sqlite));
    // SG-97: forma tabla [dependencies.sqlx] con features en lineas siguientes.
    let tabla = "[package]\nname = \"app\"\n[dependencies.sqlx]\nversion = \"0.8\"\nfeatures = [\"runtime-tokio\", \"postgres\"]\n";
    assert!(usa_bd(&ProyectoTaller::default(), tabla));
    let tabla_sqlite = "[dependencies.sqlx]\nfeatures = [\"sqlite\"]\n[profile.dev]\n";
    assert!(!usa_bd(&ProyectoTaller::default(), tabla_sqlite));
    // SG-97: bdSqlite niega la BD del taller igual que bd=false, aun con postgres en el manifiesto.
    assert!(!usa_bd(&ProyectoTaller { bd_sqlite: Some(true), ..Default::default() }, con_sqlx_postgres));
}
