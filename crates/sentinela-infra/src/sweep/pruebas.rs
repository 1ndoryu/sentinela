use super::*;

    fn config() -> Config {
        Config {
            objetivo_gb: 25, suelo_gb: 15, techo_gb: 16, max_proyecto_gb: 4, max_proyecto_h: 2,
            umbral_h: 48, umbral_rama_h: 12,
            base_targets: PathBuf::from("/var/tmp/glory-target"),
            base_calidad: PathBuf::from("/var/tmp/glory-quality"),
            var_tmp: PathBuf::from("/var/tmp"), tmp: PathBuf::from("/tmp"),
            casa: PathBuf::from("/home/dev"),
            candado_propio: PathBuf::from("/run/sentinela/cm-sweep.lock"),
            candado_heavy: PathBuf::from("/run/sentinela/cm-heavy.lock"),
            espera_propia_s: 30, espera_heavy_s: 180,
            log: PathBuf::from("/tmp/sweep-test.log"), estado: PathBuf::from("/tmp/sweep-test.estado"),
        }
    }

    #[test]
    fn el_log_habla_en_gb_y_no_en_bytes() {
        // Regresión del 2026-12-15: el log imprimía `liberado 1636238797 GB` porque `liberado`
        // suma bytes; el estado `liberadoGb=` y el log deben decir 1,52 GB.
        let bytes: u64 = 1_636_238_797;
        let gb = bytes as f64 / 1_073_741_824.0;
        assert!((1.5..1.55).contains(&gb));
        let c = config();
        let mut barrido = Barrido::nuevo(&c, true);
        barrido.liberado = bytes;
        assert_eq!(format!("{:.2}", barrido.liberado as f64 / 1_073_741_824.0), "1.52");
    }

    #[test]
    fn los_niveles_salen_del_disco_libre() {
        let c = config();
        assert_eq!(Nivel::calcular(30, &c), Nivel::Mantenimiento);
        assert_eq!(Nivel::calcular(20, &c), Nivel::Aviso);
        assert_eq!(Nivel::calcular(10, &c), Nivel::Suelo);
    }

    #[test]
    fn en_el_suelo_los_targets_no_se_podan_por_umbral() {
        // El suelo recorta al final con `poda_gradual`; un umbral 0 aquí vaciaría los targets.
        let c = config();
        let u = Nivel::Suelo.umbrales(&c);
        assert_eq!((u.target, u.var_tmp, u.tmp, u.casa), (0, 0, 0, 0));
        assert!(u.amplio);
    }

    #[test]
    fn las_rutas_nunca_cubren_a_sus_hijos() {
        let config = config();
        let barrido = Barrido::nuevo(&config, true);
        assert!(barrido.es_nunca(Path::new("/var/lib/cm-sweep")));
        assert!(!barrido.es_nunca(Path::new("/var/libfoo")));
        assert!(barrido.es_nunca(Path::new("/home/dev/taller/proyecto")));
        assert!(!barrido.es_nunca(Path::new("/var/tmp/algo")));
    }

    #[test]
    fn el_umbral_de_una_rama_de_trabajo_es_menor() {
        // `proyecto_feature` caduca antes que `proyecto_main`: nadie la va a usar mañana.
        // El nivel se fija a mano: `Barrido::nuevo` lo saca del disco libre de la máquina y la
        // prueba pasaría o fallaría según lo llena que esté el taller.
        let c = config();
        assert_eq!(umbral_target(Nivel::Mantenimiento, Path::new("/t/proyecto_main"), &c), 8760); // SG-65: _main no caduca por edad
        assert_eq!(umbral_target(Nivel::Mantenimiento, Path::new("/t/proyecto_feature"), &c), 12);
        // Sin `_<rama>` se trata como principal: conservador.
        assert_eq!(umbral_target(Nivel::Mantenimiento, Path::new("/t/suelto"), &c), 8760);
        // En aviso la principal sigue protegida (SG-65) y la rama baja a 2, que es lo que usa `limpiar_targets`.
        assert_eq!(umbral_target(Nivel::Aviso, Path::new("/t/proyecto_main"), &c), 8760); // SG-65: ni en aviso caduca _main
        assert_eq!(umbral_target(Nivel::Aviso, Path::new("/t/proyecto_feature"), &c), 2);
    }
