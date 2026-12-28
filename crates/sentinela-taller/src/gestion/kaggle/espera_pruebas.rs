use super::*;

#[test]
fn sg188_espera_gpu_maxima_cinco_minutos() {
    assert_eq!(ESPERA_GPU_MAX_S, 300);
    assert!(mensaje_sin_gpu(ESPERA_GPU_MAX_S).contains("5 min"));
    assert!(mensaje_sin_gpu(ESPERA_GPU_MAX_S).contains("otro medio"));
    assert!(estado_gpu_listo("RUNNING"));
    assert!(estado_gpu_listo("COMPLETE"));
    assert!(!estado_gpu_listo("QUEUED"));
    assert!(estado_terminal("ERROR"));
    assert!(estado_terminal("CANCEL_ACKNOWLEDGED"));
    let mut llamadas = 0;
    let ok = esperar_gpu_con(|| { llamadas += 1; Ok("RUNNING".to_owned()) }, ESPERA_GPU_MAX_S, |_| {});
    assert_eq!(ok.ok().as_deref(), Some("RUNNING"));
    assert_eq!(llamadas, 1);
    let mut dormidas = Vec::new();
    let mut estados = ["QUEUED", "RUNNING"].into_iter();
    let ok = esperar_gpu_con(|| Ok(estados.next().unwrap_or("RUNNING").to_owned()), ESPERA_GPU_MAX_S, |s| dormidas.push(s));
    assert_eq!(ok.ok().as_deref(), Some("RUNNING"));
    assert_eq!(dormidas, vec![ESPERA_GPU_PASO_S]);
    let timeout = esperar_gpu_con(|| Ok("QUEUED".to_owned()), 0, |_| {});
    let err = timeout.err().map(|e| e.to_string()).unwrap_or_default();
    assert!(err.contains("otro medio"), "{err}");
    let terminal = esperar_gpu_con(|| Ok("ERROR".to_owned()), ESPERA_GPU_MAX_S, |_| {});
    assert!(terminal.is_err());
}
