use super::dentro_de;
use sentinela_core::motor::Resultado;

/// SG-128: una linea de arreglo por regla distinta, en orden de aparicion.
#[test]
fn sg128_sugerencias_compactas_por_regla() {
    let h = |regla: &'static str, s: &'static str| sentinela_core::hallazgo::Hallazgo {
        regla, ruta: "a.rs".into(), linea: 1, mensaje: "m".into(), sugerencia: s, reemplazo: None, seguridad: None,
    };
    let hallazgos = vec![h("regla-b", "haz B"), h("regla-a", "haz A"), h("regla-b", "haz B")];
    let lineas = super::lineas_de_sugerencia(&hallazgos);
    assert_eq!(lineas, vec!["  -> [regla-b] haz B".to_owned(), "  -> [regla-a] haz A".to_owned()]);
}

#[test]
fn v173_fix_no_se_combina_con_alcance_ni_sarif() {
    let base = super::Opciones {
        todo: false, todos: false, tocados_stdin: false, raiz: std::path::PathBuf::from("."),
        json: false, sarif: false, rutas: Vec::new(), alcance: None, en_taller: false,
        solo_nuevo: false, fix: true, fix_inseguro: false,
    };
    assert_eq!(super::incompatible_con_fix(&base), None);
    assert_eq!(super::incompatible_con_fix(&super::Opciones { sarif: true, ..base.clone() }), Some("--sarif"));
    assert_eq!(super::incompatible_con_fix(&super::Opciones { solo_nuevo: true, ..base.clone() }), Some("--solo-nuevo"));
    assert_eq!(super::incompatible_con_fix(&super::Opciones { tocados_stdin: true, ..base.clone() }), Some("--touched-stdin"));
    assert!(super::incompatible_con_fix(&super::Opciones { alcance: Some(std::path::PathBuf::from("m.json")), ..base.clone() }).is_some());
    assert!(super::incompatible_con_fix(&super::Opciones { en_taller: true, ..base.clone() }).is_some());
    assert_eq!(super::incompatible_con_fix(&super::Opciones { todos: true, ..base }), Some("--todos"));
}

/// V179: `--fix-inseguro` es un nivel de `--fix`; con ambos no cambia lo incompatible.
#[test]
fn v179_fix_inseguro_no_cambia_las_incompatibilidades_de_fix() {
    let base = super::Opciones {
        todo: false, todos: false, tocados_stdin: false, raiz: std::path::PathBuf::from("."),
        json: false, sarif: false, rutas: Vec::new(), alcance: None, en_taller: false,
        solo_nuevo: false, fix: true, fix_inseguro: true,
    };
    assert_eq!(super::incompatible_con_fix(&base), None);
    assert_eq!(super::incompatible_con_fix(&super::Opciones { sarif: true, ..base }), Some("--sarif"));
}

#[test]
fn sg129_filtrar_solo_nuevo_conserva_lo_del_diff() {
    let mut resultado = Resultado::default();
    let h = |ruta: &str, linea: usize| sentinela_core::hallazgo::Hallazgo::nuevo("x", ruta, linea, "m");
    resultado.hallazgos = vec![h("src/a.rs", 1), h("src/a.rs", 2), h("src/a.rs", 5), h("src/b.rs", 2)];
    let mut rangos: std::collections::BTreeMap<String, Vec<(usize, usize)>> = std::collections::BTreeMap::new();
    rangos.insert("src/a.rs".to_owned(), vec![(2, 3)]);
    let fuera = super::filtrar_solo_nuevo(&mut resultado, &rangos);
    assert_eq!(fuera, 3);
    assert_eq!(resultado.hallazgos.len(), 1);
    assert_eq!(resultado.hallazgos[0].linea, 2);
}
/// La réplica del taller analiza en local; una carpeta vecina no.
#[test]
fn replica_reconocida_por_ruta() {
    let casa = std::env::temp_dir().join(format!("sentinela-replica-{}", std::process::id()));
    let dentro = casa.join("taller").join("PROYECTO TASKS");
    let Ok(()) = std::fs::create_dir_all(&dentro) else { return };
    assert!(dentro_de(&casa.join("taller"), &dentro));
    assert!(!dentro_de(&casa.join("taller"), &casa));
    let _ = std::fs::remove_dir_all(&casa);
}

fn plan_con(cubiertas: Vec<sentinela_alcance::nivel::Etapa>) -> sentinela_alcance::plan::Plan {
    let huella = sentinela_alcance::huella::Huella {
        valor: "a".repeat(64), commit: "c".into(), rama: "main".into(),
        rutas: vec![], raiz: std::path::PathBuf::from("."),
    };
    sentinela_alcance::plan::Plan {
        huella, nivel: sentinela_alcance::nivel::Nivel::Completo,
        stack: sentinela_alcance::stack::Stack::default(), pendientes: vec![], cubiertas,
    }
}

/// V140: un alcance sin fuentes (solo docs o config) no firma `analisis` en el portátil.
#[test]
fn v140_sin_fuentes_no_firma_analisis() {
    let raiz = std::env::temp_dir().join(format!("sentinela-v140-{}", std::process::id()));
    let _ = std::fs::create_dir_all(raiz.join("docs"));
    let _ = std::fs::write(raiz.join("docs/a.md"), "# a\n");
    let _ = std::fs::write(raiz.join("a.rs"), "fn main() {}\n");
    let man = |rutas: Vec<String>| sentinela_alcance::Manifiesto {
        huella: "a".repeat(64), commit: "c".into(), rama: "main".into(), proyecto: "p".into(),
        nivel: sentinela_alcance::nivel::Nivel::Completo, version: "1.0.0".into(), rutas, lineas_nuevas: Default::default(),
    };
    assert!(!super::firma_analisis(&man(vec!["docs/a.md".into()]), &raiz));
    assert!(super::firma_analisis(&man(vec!["a.rs".into()]), &raiz));
    assert!(super::firma_analisis(&man(vec![]), &raiz));
    let _ = std::fs::remove_dir_all(&raiz);
}

/// V106: con --all o --solo-nuevo un sello que cubre el analisis no contesta la pasada.
#[test]
fn v106_el_sello_no_contesta_all_ni_solo_nuevo() {
    let cubierto = plan_con(vec![sentinela_alcance::nivel::Etapa::Analisis]);
    assert!(super::se_responde_sin_analizar(&cubierto, false, false));
    assert!(!super::se_responde_sin_analizar(&cubierto, false, true), "con --all hay que analizar");
    assert!(!super::se_responde_sin_analizar(&cubierto, true, false), "con --solo-nuevo hay que analizar");
    assert!(!super::se_responde_sin_analizar(&plan_con(vec![]), false, false));
}
