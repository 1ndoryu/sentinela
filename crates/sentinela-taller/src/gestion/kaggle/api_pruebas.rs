use super::*;
use crate::taller::KaggleCfg;

#[test]
fn sg176_slug_y_titulo_son_estables() {
    assert_eq!(normalizar_slug("Pulso ADT / Entrenar"), "pulso-adt-entrenar");
    assert_eq!(normalizar_slug("ab"), "ab-kernel");
    assert_eq!(titulo_de_slug("pulso-adt-entrenar"), "Pulso Adt Entrenar");
    assert!(normalizar_slug(&"x".repeat(80)).len() <= 50);
    assert_eq!(limpiar_ref("/code/andrwnaw/sentinela-canario-v1"), "andrwnaw/sentinela-canario-v1");
    assert_eq!(limpiar_ref("https://www.kaggle.com/code/andrwnaw/x"), "andrwnaw/x");
}

#[test]
fn sg176_empaqueta_archivo_y_carpeta() {
    let dir = std::env::temp_dir().join(format!("sentinela-kaggle-pack-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    if std::fs::create_dir_all(&dir).is_err() { return; }
    let kernel = dir.join("kernel.py");
    let modulo = dir.join("modulo.py");
    if std::fs::write(&kernel, "print('hola')\n").is_err() { return; }
    if std::fs::write(&modulo, "VALOR = 7\n").is_err() { return; }
    let Ok((texto, code_file)) = empaquetar(&dir, None) else { return };
    assert_eq!(code_file, "kernel.py");
    assert!(texto.contains("runpy.run_path"), "{texto}");
    assert!(texto.contains("sys.path.insert"), "{texto}");
    assert!(texto.contains("modulo.py"), "{texto}");
    let Ok((suelto, nombre)) = empaquetar(&kernel, None) else { return };
    assert_eq!(nombre, "kernel.py");
    assert_eq!(suelto, "print('hola')\n");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sg176_manifiesto_y_sha256() {
    let dir = std::env::temp_dir().join(format!("sentinela-kaggle-sha-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    if std::fs::create_dir_all(&dir).is_err() { return; }
    let archivo = dir.join("modelo.bin");
    if std::fs::write(&archivo, b"hola").is_err() { return; }
    let hash = crate::transporte::sha256_local(&archivo).unwrap_or_default();
    let manifiesto = dir.join("manifiesto.json");
    let json = serde_json::json!({ "files": [{ "name": "modelo.bin", "sha256": hash }] });
    if std::fs::write(&manifiesto, json.to_string()).is_err() { return; }
    assert!(verificar_manifiesto(&manifiesto, &dir).is_ok());
    let malo = dir.join("malo.json");
    if std::fs::write(&malo, r#"{"modelo.bin":"0000"}"#).is_err() { return; }
    assert!(verificar_manifiesto(&malo, &dir).is_err());
    assert!(sanitizar_nombre("../x").is_err());
    assert!(sanitizar_nombre("a/b").is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sg176_manifiesto_entrada_incompleta_falla() {
    let dir = std::env::temp_dir().join(format!("sentinela-kaggle-manifiesto-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    if std::fs::create_dir_all(&dir).is_err() { return; }
    let archivo = dir.join("modelo.bin");
    if std::fs::write(&archivo, b"hola").is_err() { return; }
    let hash = crate::transporte::sha256_local(&archivo).unwrap_or_default();
    let manifiesto = dir.join("incompleto.json");
    let json = serde_json::json!({ "files": [{ "name": "modelo.bin", "sha256": hash }, { "name": "otro.bin" }] });
    if std::fs::write(&manifiesto, json.to_string()).is_err() { return; }
    assert!(verificar_manifiesto(&manifiesto, &dir).is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sg176_gpu_e_internet_se_eligen_sin_ambiguedad() {
    let cfg = KaggleCfg::default();
    assert!(elegir_gpu(&cfg, false, false).unwrap_or(false));
    assert!(!elegir_gpu(&cfg, false, true).unwrap_or(true));
    assert!(elegir_gpu(&cfg, true, true).is_err());
    assert!(elegir_internet(false, false).unwrap_or(false));
    assert!(!elegir_internet(false, true).unwrap_or(true));
    assert!(elegir_internet(true, true).is_err());
}
