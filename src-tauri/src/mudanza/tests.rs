
use base64::prelude::*;
use serde_json::json;

use super::*;
use crate::cifrado::prueba;

const CLAVE_ELECTRON: [u8; 32] = [5; 32];
const CLAVE_BASE: [u8; 32] = [6; 32];

fn origen_de(sitio: Sitio) -> String {
    match sitio {
        Sitio::Miel => "https://miel.ejemplo".into(),
        Sitio::Ingreso => "https://mielingreso.ejemplo".into(),
    }
}

/// Una carpeta de Electron con datos inventados, y la de Colmena (Rust), que ya tiene su tema.
fn carpetas(nombre: &str) -> (PathBuf, PathBuf) {
    let raiz = std::env::temp_dir().join(format!("colmena-mudanza-{nombre}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&raiz);
    let (electron, rust) = (raiz.join("Colmena"), raiz.join("Colmena (Rust)"));
    fs::create_dir_all(&electron).unwrap();
    fs::create_dir_all(&rust).unwrap();
    fs::write(rust.join("tema.txt"), "dark").unwrap();
    fs::write(electron.join("Local State"), prueba::local_state(&CLAVE_ELECTRON)).unwrap();
    guardar(&electron, CLAVE, BASE64_STANDARD.encode(CLAVE_BASE).as_bytes());
    fs::write(electron.join(BASE), prueba::base(&CLAVE_BASE, b"la base")).unwrap();
    guardar(&electron, CREDENCIALES, br#"{"usuario":"alumno","clave":"secreta","sitio":"ingreso"}"#);
    guardar(&electron, "freno.bin", br#"{"state":{"status":"running"}}"#);
    guardar(&electron, "google.bin", br#"{"refresh":"largo"}"#);
    guardar(
        &electron,
        SESION,
        json!([{ "name": "sid", "value": "abc", "path": "/", "hostOnly": true, "secure": true, "httpOnly": true }]).to_string().as_bytes(),
    );
    fs::write(electron.join("simulacion.txt"), "apagado").unwrap();
    fs::write(electron.join("tema.txt"), "light").unwrap();
    fs::create_dir_all(electron.join("material/1001")).unwrap();
    fs::write(electron.join("material/1001/7-apunte.pdf"), "pdf").unwrap();
    fs::write(electron.join("material/1001/7-apunte.pdf:Zone.Identifier"), "[ZoneTransfer]\r\nZoneId=3\r\n").unwrap();
    fs::create_dir_all(electron.join("material/otra cosa")).unwrap();
    fs::write(electron.join("material/otra cosa/x"), "x").unwrap();
    fs::create_dir_all(electron.join("material-texto/1001")).unwrap();
    fs::write(electron.join("material-texto/1001/7.txt"), "texto").unwrap();
    (electron, rust)
}

fn guardar(electron: &Path, nombre: &str, texto: &[u8]) {
    fs::write(electron.join(nombre), prueba::safe_storage(&CLAVE_ELECTRON, texto)).unwrap();
}

fn protegido(rust: &Path, nombre: &str) -> Option<String> {
    ArchivoProtegido::new(rust.join(nombre)).leer().map(|t| String::from_utf8(t).unwrap())
}

/// Todo lo que hay en una carpeta, con su contenido.
fn contenido(carpeta: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut todo = Vec::new();
    for entrada in fs::read_dir(carpeta).unwrap() {
        let ruta = entrada.unwrap().path();
        if ruta.is_dir() {
            todo.extend(contenido(&ruta));
        } else {
            todo.push((ruta.clone(), fs::read(&ruta).unwrap()));
        }
    }
    todo.sort();
    todo
}

#[test]
fn copia_los_datos_protegidos_de_nuevo_y_no_toca_la_carpeta_de_electron() {
    let (electron, rust) = carpetas("copia");
    let antes = contenido(&electron);

    assert_eq!(mudar(&electron, &rust, origen_de).unwrap(), Mudanza::Hecha);

    assert_eq!(contenido(&electron), antes);
    let clave = clave_de_la_base(protegido(&rust, CLAVE).unwrap().as_bytes()).unwrap();
    assert_eq!(abrir_base(&clave, &fs::read(rust.join(BASE)).unwrap()).unwrap(), b"la base");
    let credenciales = ArchivoDeCredenciales(ArchivoProtegido::new(rust.join(CREDENCIALES))).cargar().unwrap();
    assert_eq!((credenciales.usuario.as_str(), credenciales.sitio), ("alumno", Sitio::Ingreso));
    assert_eq!(protegido(&rust, "freno.bin").unwrap(), r#"{"state":{"status":"running"}}"#);
    assert_eq!(protegido(&rust, "google.bin").unwrap(), r#"{"refresh":"largo"}"#);
    // Las cookies son del MIeL de la cuenta.
    assert_eq!(protegido(&rust, SESION).unwrap(), r#"[["https://mielingreso.ejemplo/","sid=abc; Path=/; Secure; HttpOnly"]]"#);
    assert_eq!(fs::read_to_string(rust.join("simulacion.txt")).unwrap(), "apagado");
    assert_eq!(fs::read_to_string(rust.join("material/1001/7-apunte.pdf")).unwrap(), "pdf");
    assert_eq!(fs::read_to_string(rust.join("material/1001/7-apunte.pdf:Zone.Identifier")).unwrap(), "[ZoneTransfer]\r\nZoneId=3\r\n");
    assert_eq!(fs::read_to_string(rust.join("material-texto/1001/7.txt")).unwrap(), "texto");
    assert!(!rust.join("material/otra cosa").exists());
    // Lo que ya se eligió en Colmena (Rust) queda, y no quedan restos.
    assert_eq!(fs::read_to_string(rust.join("tema.txt")).unwrap(), "dark");
    assert!(!rust.join(APARTE).exists());
    assert!(!rust.join("Local State").exists());
}

#[test]
fn si_ya_hay_datos_no_los_pisa_y_sin_datos_de_electron_no_copia_nada() {
    let (electron, rust) = carpetas("no-pisa");
    fs::write(rust.join(BASE), "mía").unwrap();
    assert_eq!(mudar(&electron, &rust, origen_de).unwrap(), Mudanza::NoHaceFalta);
    assert_eq!(fs::read_to_string(rust.join(BASE)).unwrap(), "mía");
    assert!(!rust.join(CREDENCIALES).exists());

    let (electron, rust) = carpetas("sin-datos");
    fs::remove_file(electron.join(BASE)).unwrap();
    assert_eq!(mudar(&electron, &rust, origen_de).unwrap(), Mudanza::SinDatos);
    assert_eq!(contenido(&rust).len(), 1);
}

#[test]
fn con_electron_abierta_no_copia_y_un_candado_que_quedo_no_molesta() {
    let (electron, rust) = carpetas("abierta");
    let candado = electron.join("lockfile");
    // Como lo abre Chromium: se puede leer, pero no pedir en exclusiva.
    let abierto = OpenOptions::new().write(true).create(true).truncate(false).share_mode(7).open(&candado).unwrap();
    assert!(matches!(mudar(&electron, &rust, origen_de), Err(ErrorDeMudanza::ElectronAbierta)));
    assert!(!rust.join(BASE).exists());

    drop(abierto);
    assert!(candado.exists());
    assert_eq!(mudar(&electron, &rust, origen_de).unwrap(), Mudanza::Hecha);
}

#[test]
fn si_no_se_puede_mirar_el_candado_solo_frena_la_mudanza_que_falta() {
    let (electron, rust) = carpetas("candado-raro");
    // Windows no deja abrir una carpeta como archivo: acceso denegado, ni "no existe" ni "en uso".
    fs::create_dir(electron.join("lockfile")).unwrap();
    assert!(esta_abierta(&electron).is_err());
    assert!(matches!(mudar(&electron, &rust, origen_de), Err(ErrorDeMudanza::Archivo(_))));
    assert!(!rust.join(BASE).exists());

    fs::write(rust.join(BASE), "mía").unwrap();
    assert_eq!(mudar(&electron, &rust, origen_de).unwrap(), Mudanza::NoHaceFalta);
}

#[test]
fn con_electron_abierta_no_se_abre_aunque_la_mudanza_este_hecha_y_se_avisa_si_se_abre_despues() {
    let (electron, rust) = carpetas("ya-mudada");
    assert_eq!(mudar(&electron, &rust, origen_de).unwrap(), Mudanza::Hecha);
    let veces = std::cell::Cell::new(0);
    let avisar = || veces.set(veces.get() + 1);
    revisar(&electron, avisar);
    assert_eq!(veces.get(), 0);

    let abierto = OpenOptions::new().write(true).create(true).truncate(false).share_mode(7).open(electron.join("lockfile")).unwrap();
    assert!(matches!(mudar(&electron, &rust, origen_de), Err(ErrorDeMudanza::ElectronAbierta)));
    revisar(&electron, avisar);
    revisar(&electron, avisar);
    assert_eq!(veces.get(), 2);

    drop(abierto);
    revisar(&electron, avisar);
    assert_eq!(veces.get(), 2);
    assert_eq!(mudar(&electron, &rust, origen_de).unwrap(), Mudanza::NoHaceFalta);
    // Sin la carpeta de Electron, no está abierta.
    assert!(!esta_abierta(&electron.join("no está")).unwrap());
}

#[test]
fn si_la_base_no_se_puede_abrir_no_copia_nada() {
    for (nombre, clave_de_los_datos) in [("otra-base", [9; 32]), ("otro-usuario", CLAVE_BASE)] {
        let (electron, rust) = carpetas(nombre);
        fs::write(electron.join(BASE), prueba::base(&clave_de_los_datos, b"la base")).unwrap();
        if nombre == "otro-usuario" {
            fs::write(electron.join("Local State"), prueba::local_state(&[8; 32])).unwrap();
        }
        assert!(matches!(mudar(&electron, &rust, origen_de), Err(ErrorDeMudanza::Ilegible)));
        assert_eq!(contenido(&rust).len(), 1);
    }
}

#[test]
fn sin_la_clave_o_sin_local_state_los_datos_no_se_pueden_leer() {
    for nombre in [CLAVE, "Local State"] {
        let (electron, rust) = carpetas("sin-la-clave");
        fs::remove_file(electron.join(nombre)).unwrap();
        assert!(matches!(mudar(&electron, &rust, origen_de), Err(ErrorDeMudanza::Ilegible)), "{nombre}");
        assert_eq!(contenido(&rust).len(), 1);
    }
}

#[test]
fn una_mudanza_cortada_empieza_de_nuevo_y_un_archivo_ilegible_cuenta_como_que_no_esta() {
    let (electron, rust) = carpetas("cortada");
    // Lo que dejó la anterior: una parte aparte y otra ya movida, sin la base.
    fs::create_dir_all(rust.join(APARTE)).unwrap();
    fs::write(rust.join(APARTE).join("viejo"), "x").unwrap();
    fs::create_dir_all(rust.join("material/9999")).unwrap();
    fs::write(rust.join("freno.bin"), "viejo").unwrap();
    fs::write(electron.join("google.bin"), "no es de safeStorage").unwrap();

    assert_eq!(mudar(&electron, &rust, origen_de).unwrap(), Mudanza::Hecha);

    assert!(!rust.join("viejo").exists());
    assert!(!rust.join("material/9999").exists());
    assert_eq!(protegido(&rust, "freno.bin").unwrap(), r#"{"state":{"status":"running"}}"#);
    assert!(!rust.join("google.bin").exists());
}

#[test]
fn las_cookies_van_con_su_vencimiento_y_su_dominio_y_las_raras_se_saltean() {
    let cookies = json!([
        { "name": "dura", "value": "1", "path": "/x", "domain": ".ejemplo.com", "hostOnly": false, "secure": false, "httpOnly": false,
          "expirationDate": 1798761600.5, "sameSite": "lax" },
        { "name": "rara", "value": "a; Domain=otro", "path": "/", "hostOnly": true },
        { "value": "sin nombre", "hostOnly": true },
        { "name": "sin-dominio", "value": "1", "hostOnly": false }
    ]);
    assert_eq!(
        cookies_de_electron(cookies.to_string().as_bytes(), "http://127.0.0.1:4010"),
        [("http://127.0.0.1/".to_string(), "dura=1; Path=/x; Domain=ejemplo.com; Expires=Fri, 01 Jan 2027 00:00:00 GMT; SameSite=Lax".to_string())]
    );
    assert!(cookies_de_electron(b"no es json", "http://127.0.0.1").is_empty());
}

#[test]
fn si_electron_se_abre_mientras_se_copia_no_queda_nada_a_medias() {
    let (electron, rust) = carpetas("se-abre");
    let candado = std::cell::RefCell::new(None);
    // La dirección del MIeL se pide a mitad de camino, con las credenciales ya copiadas.
    let abrir_electron = |sitio| {
        let abierto = OpenOptions::new().write(true).create(true).truncate(false).share_mode(7).open(electron.join("lockfile")).unwrap();
        *candado.borrow_mut() = Some(abierto);
        origen_de(sitio)
    };

    assert!(matches!(mudar(&electron, &rust, abrir_electron), Err(ErrorDeMudanza::ElectronAbierta)));

    // Queda como estaba: aunque después se abra sin la mudanza, no entra con los datos de Electron y sin su base.
    let queda: Vec<_> = fs::read_dir(&rust).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(queda, ["tema.txt"]);

    candado.take();
    assert_eq!(mudar(&electron, &rust, origen_de).unwrap(), Mudanza::Hecha);
}

#[test]
fn con_electron_abierta_se_reintenta_hasta_que_se_cierra_o_la_persona_deja() {
    let (electron, rust) = carpetas("insistir");
    let candado = electron.join("lockfile");
    let abrir = || OpenOptions::new().write(true).create(true).truncate(false).share_mode(7).open(&candado).unwrap();

    let abierto = abrir();
    let mut preguntas = vec![];
    let dejar = |err: &ErrorDeMudanza| {
        preguntas.push(err.to_string());
        Eleccion::Cerrar
    };
    assert_eq!(insistir(|| mudar(&electron, &rust, origen_de), dejar), None);
    assert_eq!(preguntas.len(), 1);
    assert!(preguntas[0].contains("Reintentar"));
    assert!(!rust.join(BASE).exists());

    // La persona cierra Electron y toca Reintentar.
    let mut abierto = Some(abierto);
    let cerrar = |_: &ErrorDeMudanza| {
        abierto.take();
        Eleccion::Reintentar
    };
    assert_eq!(insistir(|| mudar(&electron, &rust, origen_de), cerrar), Some(Mudanza::Hecha));
}

#[test]
fn espera_un_rato_a_que_electron_termine_de_cerrarse_antes_de_preguntar() {
    let (electron, rust) = carpetas("paciencia");
    let candado = electron.join("lockfile");
    let abrir = || OpenOptions::new().write(true).create(true).truncate(false).share_mode(7).open(&candado).unwrap();
    let mut abierto = Some(abrir());
    let mut esperas = 0;
    let cerrar_a_la_tercera = || {
        esperas += 1;
        if esperas == 3 {
            abierto.take();
        }
    };
    assert_eq!(con_paciencia(|| mudar(&electron, &rust, origen_de), cerrar_a_la_tercera).unwrap(), Mudanza::Hecha);
    assert_eq!(esperas, 3);

    let _abierto = abrir();
    let mut esperas = 0;
    assert!(matches!(con_paciencia(|| mudar(&electron, &rust, origen_de), || esperas += 1), Err(ErrorDeMudanza::ElectronAbierta)));
    assert_eq!(esperas, PACIENCIA);

    // Lo que se reintenta a mano no vuelve a esperar.
    let mut esperas = 0;
    let mut mudar = con_paciencia_al_empezar(|| mudar(&electron, &rust, origen_de), || esperas += 1);
    for _ in 0..3 {
        assert!(matches!(mudar(), Err(ErrorDeMudanza::ElectronAbierta)));
    }
    drop(mudar);
    assert_eq!(esperas, PACIENCIA);
}

#[test]
fn con_datos_ilegibles_solo_se_sigue_sin_ellos_si_la_persona_quiere() {
    let (electron, rust) = carpetas("insistir-ilegible");
    fs::write(electron.join(BASE), prueba::base(&[9; 32], b"la base")).unwrap();

    let cerrar = |err: &ErrorDeMudanza| {
        assert!(err.to_string().contains("empezar sin ellos"));
        Eleccion::Cerrar
    };
    assert_eq!(insistir(|| mudar(&electron, &rust, origen_de), cerrar), None);
    assert_eq!(insistir(|| mudar(&electron, &rust, origen_de), |_| Eleccion::Seguir), Some(Mudanza::SinDatos));
    assert!(electron.join(BASE).exists());
}
