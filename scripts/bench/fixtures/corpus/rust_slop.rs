pub fn leer(ruta: &str) -> String {
    let texto = std::fs::read_to_string(ruta).unwrap();
    // TODO: validar la ruta antes de leer
    texto
}

pub fn ejecutar(cmd: &str) -> String {
    let salida = std::process::Command::new("sh")
        .arg("-c")
        .arg(format!("echo {cmd}"))
        .output()
        .unwrap();
    String::from_utf8_lossy(&salida.stdout).into_owned()
}
