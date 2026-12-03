//! El canal hacia MIeL, como `ElectronMielSession` (`src/main/miel-session.ts`): se comporta como una
//! pestaña de Chrome, con las cookies y la página abierta. Los pedidos salen con wreq, con la huella
//! TLS y HTTP/2 de Chrome, y con las cabeceras de `chrome.rs`. Las cookies se guardan protegidas por
//! Windows para la próxima vez que se abra la app; el freno y el formulario con archivo van aparte.

use std::convert::Infallible;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use bytes::Bytes;
use http_body::{Frame, SizeHint};
use tokio::time::Instant;
use wreq::cookie::Jar;
use wreq::header::OrigHeaderMap;
use wreq::redirect::Policy;
use wreq_util::{Emulation, Platform, Profile};

use crate::archivo_protegido::ArchivoProtegido;
use crate::chrome::{self, Ajax, Clase, Contexto};
use crate::subida::{self, Subida};

/// Cuánto se espera una respuesta; en una bajada, cuánto puede pasar sin que lleguen datos.
const ESPERA: Duration = Duration::from_secs(30);

/// Una entrega se da por perdida si pasa esto sin que avance la subida ni llegue la respuesta.
const ESPERA_DE_LA_SUBIDA: Duration = Duration::from_secs(60);

/// De a cuánto sale el archivo de una entrega: cada trozo que sale cuenta como avance.
const TROZO_DE_LA_SUBIDA: usize = 64 * 1024;

/// Cuántas redirecciones se siguen, como Chrome.
const REDIRECCIONES: usize = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Metodo {
    Get,
    Post,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pedido {
    pub metodo: Metodo,
    /// Ruta dentro de MIeL, por ejemplo `/principal/interno/`.
    pub ruta: String,
    /// Campos de formulario para un POST, en orden.
    pub formulario: Option<Vec<(String, String)>>,
    /// Un pedido del JavaScript de la página y no una navegación: no cambia la página abierta.
    pub ajax: Option<Ajax>,
    /// Bajar un archivo, como al tocar su enlace: la respuesta trae los bytes y la página abierta sigue igual.
    pub bajada: bool,
    /// Un formulario con archivo, como "Nueva entrega": sale como `multipart/form-data`.
    pub subida: Option<Subida>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Respuesta {
    pub estado: u16,
    /// Vacío en una bajada.
    pub cuerpo: String,
    /// Solo en una bajada.
    pub bytes: Option<Vec<u8>>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ErrorDeMiel {
    /// No se pudo abrir la conexión con MIeL: sin internet, o MIeL no la acepta.
    Red,
    /// MIeL recibió el pedido pero no respondió a tiempo.
    SinRespuesta,
    /// La conexión se cortó a mitad del pedido o de la respuesta.
    Cortada,
    /// Una entrega dejó de avanzar y MIeL no respondió a tiempo.
    SubidaSinRespuesta,
}

impl ErrorDeMiel {
    pub fn mensaje(&self) -> &'static str {
        match self {
            ErrorDeMiel::Red => "No se pudo conectar con MIeL",
            ErrorDeMiel::SinRespuesta => "MIeL no respondió en 30 segundos",
            ErrorDeMiel::Cortada => "Se cortó la conexión con MIeL",
            // Llega tal cual a la pantalla, como detalle de por qué no se sabe si la entrega llegó.
            ErrorDeMiel::SubidaSinRespuesta => "MIeL no respondió en 60 segundos",
        }
    }
}

pub struct SesionMiel {
    cliente: wreq::Client,
    cookies: Arc<Jar>,
    archivo_de_cookies: ArchivoProtegido,
    origen: String,
    idiomas: String,
    pagina: Option<String>,
}

impl SesionMiel {
    /// `origen` es el MIeL al que apunta (`https://miel.unlam.edu.ar`) y `locale`, el idioma de la
    /// interfaz como lo informa Chrome (`es-419`). Arranca con las cookies que se guardaron la vez anterior.
    pub fn new(origen: &str, locale: &str, archivo_de_cookies: ArchivoProtegido) -> wreq::Result<SesionMiel> {
        let cookies = Arc::new(Jar::default());
        cargar_cookies(&cookies, &archivo_de_cookies);
        let emulacion = Emulation::builder()
            .profile(Profile::Chrome149)
            .platform(Platform::Windows)
            // Las cabeceras las arma `chrome.rs`, igual que en la app de Electron.
            .headers(false)
            .build();
        let cliente = wreq::Client::builder()
            .emulation(emulacion)
            .cookie_provider(cookies.clone())
            .redirect(Policy::limited(REDIRECCIONES))
            .build()?;
        Ok(SesionMiel {
            cliente,
            cookies,
            archivo_de_cookies,
            origen: origen.to_string(),
            idiomas: chrome::idiomas(locale),
            pagina: None,
        })
    }

    /// El MIeL al que apunta: el de la carrera o el de ingreso.
    #[allow(dead_code)] // Lo usan los enlaces a MIeL del panel, que llegan con las vueltas.
    pub fn origen(&self) -> &str {
        &self.origen
    }

    /// Cambia de MIeL. Se llama antes de entrar, nunca con un pedido en curso. Si es otro MIeL, la página
    /// abierta era del anterior: se cierra, así el próximo pedido abre la portada del nuevo y recibe su
    /// cookie de sesión, como en una pestaña nueva.
    pub fn cambiar_origen(&mut self, origen: &str) {
        if origen != self.origen {
            self.pagina = None;
        }
        self.origen = origen.to_string();
    }

    /// Dirección de la página abierta, o `None` si todavía no se abrió ninguna.
    pub fn pagina_abierta(&self) -> Option<&str> {
        self.pagina.as_deref()
    }

    pub fn tiene_cookies(&self) -> bool {
        self.cookies.matches(self.origen.as_str()).next().is_some()
    }

    /// Guarda las cookies protegidas por Windows para la próxima vez que se abra la app. Cada una va
    /// como la mandaría MIeL, con su vencimiento como fecha (un `Max-Age` ya quedó convertido al
    /// recibirla), junto con el sitio que la mandó: así vuelve a ese MIeL y no al que esté abierto.
    pub fn guardar(&self) -> std::io::Result<()> {
        let guardadas: Vec<(String, String)> = self
            .cookies
            .get_all()
            .filter_map(|cookie| {
                let esquema = if cookie.secure() { "https" } else { "http" };
                let sitio = format!("{esquema}://{}/", cookie.host()?);
                Some((sitio, cookie.to_string()))
            })
            .collect();
        self.archivo_de_cookies.escribir(serde_json::to_string(&guardadas)?.as_bytes())
    }

    /// Borra las cookies de la memoria y del disco, y cierra la página abierta.
    pub fn borrar(&mut self) -> std::io::Result<()> {
        self.cookies.clear();
        self.pagina = None;
        self.archivo_de_cookies.borrar()
    }

    /// Un pedido que se deja de esperar (se suelta el futuro) se corta.
    pub async fn pedir(&mut self, pedido: &Pedido) -> Result<Respuesta, ErrorDeMiel> {
        let clase = match (&pedido.subida, pedido.ajax) {
            (Some(subida), _) => Clase::Subida { separador: &subida.separador },
            (None, Some(espera)) => Clase::Ajax { espera, con_formulario: pedido.formulario.is_some() },
            (None, None) => Clase::Navegacion,
        };
        let cabeceras = chrome::cabeceras(
            clase,
            &Contexto {
                version: chrome::VERSION_DE_CHROME,
                origen: &self.origen,
                pagina: self.pagina.as_deref(),
                idiomas: &self.idiomas,
            },
        );

        let url = format!("{}{}", self.origen, pedido.ruta);
        let mut orden = OrigHeaderMap::with_capacity(cabeceras.len());
        let mut armado = match pedido.metodo {
            Metodo::Get => self.cliente.get(url),
            Metodo::Post => self.cliente.post(url),
        };
        for (nombre, valor) in cabeceras {
            // La cookie la agrega wreq desde el frasco; Chrome la manda justo antes de `priority`.
            if nombre == "priority" {
                orden.insert("cookie");
            }
            orden.insert(nombre);
            armado = armado.header(nombre, valor);
        }
        armado = armado.orig_headers(orden).default_headers(false);
        if let Some(campos) = &pedido.formulario {
            armado = armado.body(form_urlencoded::Serializer::new(String::new()).extend_pairs(campos).finish());
        }
        let avance = Arc::new(Mutex::new(Instant::now()));
        if let Some(subida) = &pedido.subida {
            armado = armado.body(wreq::Body::wrap(CuerpoDeLaSubida { datos: subida::cuerpo(subida).into(), avance: avance.clone() }));
        } else if pedido.bajada {
            // Un archivo grande puede tardar más que el límite: se corta solo si deja de llegar.
            armado = armado.read_timeout(ESPERA);
        } else {
            armado = armado.timeout(ESPERA);
        }

        let enviar = async {
            let respuesta = armado.send().await.map_err(causa)?;
            let estado = respuesta.status().as_u16();
            let direccion = respuesta.uri().to_string();
            let bytes = respuesta.bytes().await.map_err(causa)?;
            Ok::<_, ErrorDeMiel>((estado, direccion, bytes))
        };
        let (estado, direccion, bytes) = if pedido.subida.is_some() {
            // Una entrega puede tardar varios minutos en subir: se corta solo si deja de avanzar.
            tokio::select! {
                resultado = enviar => resultado?,
                () = sin_avance(&avance) => return Err(ErrorDeMiel::SubidaSinRespuesta),
            }
        } else {
            enviar.await?
        };

        // Una navegación cambia la página abierta; un pedido del JavaScript del sitio o una bajada, no.
        if pedido.ajax.is_none() && !pedido.bajada && (200..300).contains(&estado) {
            self.pagina = Some(direccion);
        }
        Ok(if pedido.bajada {
            Respuesta { estado, cuerpo: String::new(), bytes: Some(bytes.to_vec()) }
        } else {
            Respuesta { estado, cuerpo: String::from_utf8_lossy(&bytes).into_owned(), bytes: None }
        })
    }
}

/// Por qué un pedido se quedó sin respuesta, para decirlo en pantalla y anotarlo: "no se pudo conectar" solo no
/// distingue a MIeL caído de una conexión cortada.
fn causa(err: wreq::Error) -> ErrorDeMiel {
    if err.is_timeout() {
        ErrorDeMiel::SinRespuesta
    } else if err.is_connect() {
        ErrorDeMiel::Red
    } else {
        ErrorDeMiel::Cortada
    }
}

/// El cuerpo de una entrega, que sale de a trozos y anota cuándo salió el último. Declara su largo, así sale
/// con `Content-Length` como en Chrome.
struct CuerpoDeLaSubida {
    datos: Bytes,
    avance: Arc<Mutex<Instant>>,
}

impl http_body::Body for CuerpoDeLaSubida {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(mut self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Option<Result<Frame<Bytes>, Infallible>>> {
        if self.datos.is_empty() {
            return Poll::Ready(None);
        }
        let largo = self.datos.len().min(TROZO_DE_LA_SUBIDA);
        let trozo = self.datos.split_to(largo);
        *self.avance.lock().unwrap() = Instant::now();
        Poll::Ready(Some(Ok(Frame::data(trozo))))
    }

    fn is_end_stream(&self) -> bool {
        self.datos.is_empty()
    }

    fn size_hint(&self) -> SizeHint {
        SizeHint::with_exact(self.datos.len() as u64)
    }
}

/// Termina cuando pasó `ESPERA_DE_LA_SUBIDA` desde el último avance de la subida.
async fn sin_avance(avance: &Mutex<Instant>) {
    loop {
        let limite = *avance.lock().unwrap() + ESPERA_DE_LA_SUBIDA;
        if Instant::now() >= limite {
            return;
        }
        tokio::time::sleep_until(limite).await;
    }
}

/// Carga las cookies guardadas, cada una en el sitio que la mandó. Las vencidas no entran; si el
/// archivo no se entiende, se arranca sin cookies: a lo sumo hay que iniciar sesión de nuevo.
fn cargar_cookies(cookies: &Jar, archivo: &ArchivoProtegido) {
    let Some(datos) = archivo.leer() else { return };
    let Ok(guardadas) = serde_json::from_slice::<Vec<(String, String)>>(datos.as_slice()) else { return };
    for (sitio, texto) in guardadas {
        cookies.add(texto, sitio.as_str());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archivo_protegido::de_prueba;
    use crate::subida::ArchivoSubido;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    /// Lo que recibió el servidor de prueba: la línea del pedido, las cabeceras en orden y el cuerpo.
    #[derive(Clone, Debug)]
    struct Recibido {
        linea: String,
        cabeceras: Vec<(String, String)>,
        cuerpo: String,
    }

    impl Recibido {
        fn cabecera(&self, nombre: &str) -> Option<&str> {
            self.cabeceras.iter().find(|(n, _)| n.eq_ignore_ascii_case(nombre)).map(|(_, v)| v.as_str())
        }
    }

    /// Un MIeL mínimo en 127.0.0.1, con HTTP/1.1 sin cifrar, que anota cada pedido.
    async fn servidor() -> (String, Arc<Mutex<Vec<Recibido>>>) {
        let escucha = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let origen = format!("http://{}", escucha.local_addr().unwrap());
        let anotados = Arc::new(Mutex::new(Vec::new()));
        let lista = anotados.clone();
        tokio::spawn(async move {
            loop {
                let (mut conexion, _) = escucha.accept().await.unwrap();
                let lista = lista.clone();
                tokio::spawn(async move {
                    loop {
                        let mut leido = Vec::new();
                        let mut trozo = [0u8; 4096];
                        let fin = loop {
                            let n = conexion.read(&mut trozo).await.unwrap_or(0);
                            if n == 0 {
                                return;
                            }
                            leido.extend_from_slice(&trozo[..n]);
                            if let Some(fin) = leido.windows(4).position(|w| w == b"\r\n\r\n") {
                                break fin;
                            }
                        };
                        let cabeza = String::from_utf8_lossy(&leido[..fin]).into_owned();
                        let mut lineas = cabeza.split("\r\n");
                        let linea = lineas.next().unwrap().to_string();
                        let cabeceras: Vec<(String, String)> = lineas
                            .filter_map(|l| l.split_once(": ").map(|(n, v)| (n.to_string(), v.to_string())))
                            .collect();
                        let largo: usize = cabeceras
                            .iter()
                            .find(|(n, _)| n.eq_ignore_ascii_case("content-length"))
                            .map_or(0, |(_, v)| v.parse().unwrap());
                        let mut cuerpo = leido[fin + 4..].to_vec();
                        while cuerpo.len() < largo {
                            let n = conexion.read(&mut trozo).await.unwrap();
                            cuerpo.extend_from_slice(&trozo[..n]);
                        }
                        let recibido = Recibido { linea: linea.clone(), cabeceras, cuerpo: String::from_utf8_lossy(&cuerpo).into_owned() };
                        lista.lock().unwrap().push(recibido.clone());

                        let ruta = linea.split(' ').nth(1).unwrap_or("/");
                        let (estado, extra, cuerpo): (&str, String, Vec<u8>) = match ruta {
                            "/" => ("200 OK", "Set-Cookie: sid=abc; Path=/; HttpOnly\r\n".into(), b"<html>inicio</html>".to_vec()),
                            "/redirige" => ("302 Found", "Location: /destino\r\n".into(), Vec::new()),
                            "/max-age" => ("200 OK", "Set-Cookie: dura=1; Path=/; Max-Age=3600\r\n".into(), Vec::new()),
                            "/archivo" => ("200 OK", "Content-Type: application/pdf\r\n".into(), vec![0, 159, 255, 1]),
                            "/eco" => ("200 OK", String::new(), recibido.cabecera("cookie").unwrap_or("").as_bytes().to_vec()),
                            "/no-existe" => ("404 Not Found", String::new(), b"no".to_vec()),
                            // Recibe el pedido entero y nunca responde.
                            "/muda" => std::future::pending().await,
                            // Recibe el pedido entero y cierra la conexión sin responder.
                            "/corta" => return,
                            _ => ("200 OK", String::new(), "pagina ñ".as_bytes().to_vec()),
                        };
                        let cabeza = format!("HTTP/1.1 {estado}\r\n{extra}Content-Length: {}\r\n\r\n", cuerpo.len());
                        if conexion.write_all(&[cabeza.as_bytes(), &cuerpo].concat()).await.is_err() {
                            return;
                        }
                    }
                });
            }
        });
        (origen, anotados)
    }

    /// Una sesión con su propio archivo de cookies, vacío.
    fn sesion(origen: &str, nombre: &str) -> SesionMiel {
        SesionMiel::new(origen, "es-419", de_prueba(nombre).0).unwrap()
    }

    fn navegar(ruta: &str) -> Pedido {
        Pedido { metodo: Metodo::Get, ruta: ruta.into(), formulario: None, ajax: None, bajada: false, subida: None }
    }

    #[tokio::test]
    async fn la_primera_pagina_sale_como_desde_la_barra_con_las_cabeceras_de_chrome_en_orden() {
        let (origen, anotados) = servidor().await;
        let mut sesion = sesion(&origen, "barra");

        let respuesta = sesion.pedir(&navegar("/")).await.unwrap();

        assert_eq!((respuesta.estado, respuesta.cuerpo.as_str()), (200, "<html>inicio</html>"));
        let recibido = anotados.lock().unwrap()[0].clone();
        assert_eq!(recibido.linea, "GET / HTTP/1.1");
        let propias: Vec<&str> = recibido
            .cabeceras
            .iter()
            .map(|(n, _)| n.as_str())
            .filter(|n| !["host", "connection", "cookie"].contains(&n.to_ascii_lowercase().as_str()))
            .collect();
        assert_eq!(
            propias,
            [
                "sec-ch-ua",
                "sec-ch-ua-mobile",
                "sec-ch-ua-platform",
                "Upgrade-Insecure-Requests",
                "User-Agent",
                "Accept",
                "Sec-Fetch-Site",
                "Sec-Fetch-Mode",
                "Sec-Fetch-User",
                "Sec-Fetch-Dest",
                "Accept-Encoding",
                "Accept-Language",
                "priority",
            ]
        );
        assert_eq!(recibido.cabecera("Sec-Fetch-Site"), Some("none"));
        assert_eq!(recibido.cabecera("Accept-Language"), Some("es-419,es;q=0.9"));
        assert!(recibido.cabecera("User-Agent").unwrap().contains("Chrome/149.0.0.0"));
        assert_eq!(sesion.pagina_abierta(), Some(format!("{origen}/").as_str()));
    }

    #[tokio::test]
    async fn guarda_las_cookies_y_las_manda_con_la_pagina_abierta_como_referer() {
        let (origen, anotados) = servidor().await;
        let mut sesion = sesion(&origen, "cookies");
        assert!(!sesion.tiene_cookies());

        sesion.pedir(&navegar("/")).await.unwrap();
        let eco = sesion.pedir(&navegar("/eco")).await.unwrap();

        assert!(sesion.tiene_cookies());
        assert_eq!(eco.cuerpo, "sid=abc");
        let recibido = anotados.lock().unwrap()[1].clone();
        assert_eq!(recibido.cabecera("Referer"), Some(format!("{origen}/").as_str()));
        assert_eq!(recibido.cabecera("Sec-Fetch-Site"), Some("same-origin"));
        // Como Chrome: la cookie va al final, justo antes de la prioridad.
        let ultimas: Vec<&str> =
            recibido.cabeceras.iter().rev().map(|(n, _)| n.as_str()).filter(|n| *n != "host").take(3).collect();
        assert_eq!(ultimas, ["priority", "cookie", "Accept-Language"]);
    }

    #[tokio::test]
    async fn despues_de_una_redireccion_la_pagina_abierta_es_la_final() {
        let (origen, _) = servidor().await;
        let mut sesion = sesion(&origen, "redireccion");

        let respuesta = sesion.pedir(&navegar("/redirige")).await.unwrap();

        assert_eq!(respuesta.estado, 200);
        assert_eq!(sesion.pagina_abierta(), Some(format!("{origen}/destino").as_str()));
    }

    #[tokio::test]
    async fn un_formulario_por_ajax_sale_como_con_jquery_y_no_cambia_la_pagina() {
        let (origen, anotados) = servidor().await;
        let mut sesion = sesion(&origen, "ajax");
        sesion.pedir(&navegar("/")).await.unwrap();

        let formulario = vec![("usuario".to_string(), "alumna ficción".to_string()), ("clave".to_string(), "a&b=c".to_string())];
        let pedido = Pedido {
            metodo: Metodo::Post,
            ruta: "/principal/event/login/".into(),
            formulario: Some(formulario),
            ajax: Some(Ajax::Json),
            bajada: false,
            subida: None,
        };
        sesion.pedir(&pedido).await.unwrap();

        let recibido = anotados.lock().unwrap()[1].clone();
        assert_eq!(recibido.linea, "POST /principal/event/login/ HTTP/1.1");
        assert_eq!(recibido.cuerpo, "usuario=alumna+ficci%C3%B3n&clave=a%26b%3Dc");
        assert_eq!(recibido.cabecera("Content-Type"), Some("application/x-www-form-urlencoded; charset=UTF-8"));
        assert_eq!(recibido.cabecera("X-Requested-With"), Some("XMLHttpRequest"));
        assert_eq!(recibido.cabecera("Origin"), Some(origen.as_str()));
        assert_eq!(sesion.pagina_abierta(), Some(format!("{origen}/").as_str()));
    }

    #[tokio::test]
    async fn una_bajada_trae_los_bytes_y_no_cambia_la_pagina() {
        let (origen, _) = servidor().await;
        let mut sesion = sesion(&origen, "bajada");
        sesion.pedir(&navegar("/")).await.unwrap();

        let pedido = Pedido { bajada: true, ..navegar("/archivo") };
        let respuesta = sesion.pedir(&pedido).await.unwrap();

        assert_eq!(respuesta, Respuesta { estado: 200, cuerpo: String::new(), bytes: Some(vec![0, 159, 255, 1]) });
        assert_eq!(sesion.pagina_abierta(), Some(format!("{origen}/").as_str()));
    }

    fn entrega(ruta: &str, datos: &[u8]) -> Pedido {
        let archivo = ArchivoSubido { campo: "archivo".into(), nombre: "tp.pdf".into(), datos: datos.to_vec() };
        let subida = subida::armar(vec![("codPractica".into(), "90001".into())], archivo, &mut crate::vuelta::azar());
        Pedido { metodo: Metodo::Post, subida: Some(subida), ..navegar(ruta) }
    }

    #[tokio::test]
    async fn una_entrega_sale_como_el_formulario_de_chrome_con_su_largo_y_desde_la_practica() {
        let (origen, anotados) = servidor().await;
        let mut sesion = sesion(&origen, "entrega");
        sesion.pedir(&navegar("/portafolio/entregas/comision/1001/id/90001")).await.unwrap();

        // Más grande que un trozo, para que salga de a partes.
        let datos: Vec<u8> = (0..150_000).map(|i| b'a' + (i % 26) as u8).collect();
        let pedido = entrega("/portafolio/event/nuevaEntrega/comision/1001", &datos);
        let respuesta = sesion.pedir(&pedido).await.unwrap();

        assert_eq!(respuesta.estado, 200);
        let recibido = anotados.lock().unwrap()[1].clone();
        let subida = pedido.subida.as_ref().unwrap();
        assert_eq!(recibido.linea, "POST /portafolio/event/nuevaEntrega/comision/1001 HTTP/1.1");
        assert_eq!(recibido.cuerpo.as_bytes(), subida::cuerpo(subida).as_slice());
        assert_eq!(recibido.cabecera("Content-Length"), Some(subida::cuerpo(subida).len().to_string().as_str()));
        assert_eq!(recibido.cabecera("Transfer-Encoding"), None);
        let tipo = format!("multipart/form-data; boundary={}", subida.separador);
        assert_eq!(recibido.cabecera("Content-Type"), Some(tipo.as_str()));
        assert_eq!(recibido.cabecera("Origin"), Some(origen.as_str()));
        assert_eq!(recibido.cabecera("Referer"), Some(format!("{origen}/portafolio/entregas/comision/1001/id/90001").as_str()));
        // Es una navegación: la página abierta pasa a ser la respuesta.
        assert_eq!(sesion.pagina_abierta(), Some(format!("{origen}/portafolio/event/nuevaEntrega/comision/1001").as_str()));
    }

    #[tokio::test(start_paused = true)]
    async fn una_entrega_sin_respuesta_se_da_por_perdida_al_minuto_sin_avance() {
        let (origen, _) = servidor().await;
        let mut sesion = sesion(&origen, "entrega-muda");

        let resultado = sesion.pedir(&entrega("/muda", b"%PDF")).await;

        assert_eq!(resultado, Err(ErrorDeMiel::SubidaSinRespuesta));
        assert_eq!(ErrorDeMiel::SubidaSinRespuesta.mensaje(), "MIeL no respondió en 60 segundos");
    }

    #[tokio::test]
    async fn una_pagina_que_no_existe_no_cambia_la_pagina_abierta() {
        let (origen, _) = servidor().await;
        let mut sesion = sesion(&origen, "no-existe");
        sesion.pedir(&navegar("/")).await.unwrap();

        assert_eq!(sesion.pedir(&navegar("/no-existe")).await.unwrap().estado, 404);
        assert_eq!(sesion.pagina_abierta(), Some(format!("{origen}/").as_str()));
    }

    #[tokio::test]
    async fn borrar_saca_las_cookies_de_la_memoria_y_del_disco_y_cierra_la_pagina() {
        let (origen, _) = servidor().await;
        let (archivo, ruta) = de_prueba("borrar");
        let mut sesion = SesionMiel::new(&origen, "es-419", archivo).unwrap();
        sesion.pedir(&navegar("/")).await.unwrap();
        sesion.guardar().unwrap();

        sesion.borrar().unwrap();

        assert!(!sesion.tiene_cookies());
        assert_eq!(sesion.pagina_abierta(), None);
        assert!(!ruta.exists());
    }

    #[tokio::test]
    async fn la_proxima_vez_arranca_con_las_cookies_guardadas() {
        let (origen, _) = servidor().await;
        let (archivo, ruta) = de_prueba("recuperar");
        let mut primera = SesionMiel::new(&origen, "es-419", archivo).unwrap();
        primera.pedir(&navegar("/")).await.unwrap();
        primera.guardar().unwrap();

        let mut segunda = SesionMiel::new(&origen, "es-419", ArchivoProtegido::new(ruta)).unwrap();

        assert!(segunda.tiene_cookies());
        assert_eq!(segunda.pedir(&navegar("/eco")).await.unwrap().cuerpo, "sid=abc");
    }

    #[tokio::test]
    async fn un_max_age_se_guarda_como_fecha_de_vencimiento() {
        let (origen, _) = servidor().await;
        let (archivo, ruta) = de_prueba("max-age");
        let mut sesion = SesionMiel::new(&origen, "es-419", archivo).unwrap();
        sesion.pedir(&navegar("/max-age")).await.unwrap();
        sesion.guardar().unwrap();

        let guardado = ArchivoProtegido::new(ruta).leer().unwrap();
        let guardadas: Vec<(String, String)> = serde_json::from_slice(guardado.as_slice()).unwrap();
        assert_eq!(guardadas.len(), 1);
        let (sitio, texto) = &guardadas[0];
        assert_eq!(sitio, "http://127.0.0.1/");
        assert!(texto.starts_with("dura=1"));
        assert!(texto.contains("Expires="));
        assert!(!texto.contains("Max-Age"));
    }

    #[tokio::test]
    async fn las_cookies_vencidas_no_se_cargan() {
        let (origen, _) = servidor().await;
        let (archivo, ruta) = de_prueba("vencidas");
        let guardadas = [
            ("http://127.0.0.1/", "viejo=1; Path=/; Expires=Wed, 01 Jan 2020 00:00:00 GMT"),
            ("http://127.0.0.1/", "sid=abc; Path=/"),
        ];
        archivo.escribir(serde_json::to_string(&guardadas).unwrap().as_bytes()).unwrap();

        let mut sesion = SesionMiel::new(&origen, "es-419", ArchivoProtegido::new(ruta)).unwrap();

        assert_eq!(sesion.pedir(&navegar("/eco")).await.unwrap().cuerpo, "sid=abc");
    }

    #[tokio::test]
    async fn una_cookie_de_otro_miel_no_se_manda() {
        let (origen, _) = servidor().await;
        let (archivo, ruta) = de_prueba("otro-miel");
        // Una cookie sin `Domain` es de un solo sitio, como la de MIeL Ingreso.
        let guardadas = [("http://mielingreso.ejemplo/", "sid=ajena; Path=/"), ("http://127.0.0.1/", "sid=abc; Path=/")];
        archivo.escribir(serde_json::to_string(&guardadas).unwrap().as_bytes()).unwrap();

        let mut sesion = SesionMiel::new(&origen, "es-419", ArchivoProtegido::new(ruta)).unwrap();

        assert_eq!(sesion.pedir(&navegar("/eco")).await.unwrap().cuerpo, "sid=abc");
    }

    #[tokio::test]
    async fn una_cookie_guardada_vuelve_al_sitio_que_la_mando() {
        let (origen, _) = servidor().await;
        let (archivo, ruta) = de_prueba("su-sitio");
        let mut primera = SesionMiel::new(&origen, "es-419", archivo).unwrap();
        primera.pedir(&navegar("/")).await.unwrap();
        primera.guardar().unwrap();

        let otra = SesionMiel::new("http://mielingreso.ejemplo", "es-419", ArchivoProtegido::new(ruta)).unwrap();

        assert!(!otra.tiene_cookies());
    }

    #[tokio::test]
    async fn al_cambiar_de_miel_se_cierra_la_pagina_del_otro() {
        let (origen, _) = servidor().await;
        let mut sesion = sesion(&origen, "cambiar-origen");
        sesion.pedir(&navegar("/")).await.unwrap();

        sesion.cambiar_origen(&origen);
        assert_eq!(sesion.pagina_abierta(), Some(format!("{origen}/").as_str()));

        sesion.cambiar_origen("http://mielingreso.ejemplo");
        assert_eq!(sesion.pagina_abierta(), None);
        assert_eq!(sesion.origen(), "http://mielingreso.ejemplo");
    }

    #[test]
    fn un_archivo_de_cookies_que_no_se_entiende_arranca_sin_cookies() {
        let (archivo, ruta) = de_prueba("roto");
        archivo.escribir(b"esto no es json").unwrap();
        let sesion = SesionMiel::new("http://127.0.0.1:9", "es-419", ArchivoProtegido::new(ruta)).unwrap();
        assert!(!sesion.tiene_cookies());
    }

    #[tokio::test]
    async fn sin_conexion_es_un_error_de_red() {
        // Un puerto que se abre y se cierra enseguida: nadie escucha ahí.
        let puerto = TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap().port();
        let mut sesion = sesion(&format!("http://127.0.0.1:{puerto}"), "sin-conexion");

        assert_eq!(sesion.pedir(&navegar("/")).await, Err(ErrorDeMiel::Red));
    }

    #[tokio::test(start_paused = true)]
    async fn si_miel_no_responde_a_tiempo_es_sin_respuesta() {
        let (origen, _) = servidor().await;
        let mut sesion = sesion(&origen, "sin-respuesta");

        assert_eq!(sesion.pedir(&navegar("/muda")).await, Err(ErrorDeMiel::SinRespuesta));
        assert_eq!(ErrorDeMiel::SinRespuesta.mensaje(), "MIeL no respondió en 30 segundos");
    }

    #[tokio::test]
    async fn si_la_conexion_se_corta_sin_respuesta_es_cortada() {
        let (origen, _) = servidor().await;
        let mut sesion = sesion(&origen, "cortada");

        assert_eq!(sesion.pedir(&navegar("/corta")).await, Err(ErrorDeMiel::Cortada));
    }
}
