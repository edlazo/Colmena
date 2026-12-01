//! Conectar la cuenta de Google, como `googleLogin` (`src/main/google-login.ts`): abre el navegador para autorizar y
//! espera la respuesta en un puerto de la propia PC (127.0.0.1), como pide Google para las apps de escritorio. Con
//! PKCE, el código que llega solo sirve con la clave que quedó en la app.

use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_util::sync::CancellationToken;

use super::google::{direccion_para_autorizar, pkce, PermisoDeGoogle};
use super::http::Http;

/// Si en este tiempo no se autoriza en el navegador, se deja de esperar.
pub const ESPERA: Duration = Duration::from_secs(5 * 60);

/// Lo que se le muestra a la persona en el navegador.
fn pagina(titulo: &str, texto: &str) -> String {
    format!(
        "<!doctype html><html lang=\"es\"><meta charset=\"utf-8\"><title>{titulo}</title>\
         <body style=\"font-family:Roboto,'Segoe UI',system-ui,sans-serif;max-width:480px;margin:64px auto;padding:0 16px\">\
         <h1 style=\"font-size:22px\">{titulo}</h1><p>{texto}</p></body></html>"
    )
}

/// Bytes al azar, del generador del sistema.
fn azar<const N: usize>() -> [u8; N] {
    use aes_gcm::aead::rand_core::RngCore;
    let mut bytes = [0; N];
    aes_gcm::aead::OsRng.fill_bytes(&mut bytes);
    bytes
}

/// Autoriza en el navegador y cambia el código por los permisos. `abrir` abre la dirección en el navegador.
pub async fn conectar<H: Http>(permiso: &PermisoDeGoogle<H>, abrir: impl FnOnce(&str), cancelar: &CancellationToken, espera: Duration) -> Result<(), String> {
    let (verificador, reto) = pkce(azar());
    let estado: String = azar::<16>().iter().map(|b| format!("{b:02x}")).collect();
    let escucha = TcpListener::bind("127.0.0.1:0").await.map_err(|err| format!("No se pudo esperar la respuesta de Google: {err}"))?;
    let puerto = escucha.local_addr().map_err(|err| err.to_string())?.port();
    let vuelta = format!("http://127.0.0.1:{puerto}");

    abrir(&direccion_para_autorizar(permiso.google(), permiso.cliente(), &vuelta, &reto, &estado));
    let codigo = tokio::select! {
        _ = cancelar.cancelled() => return Err("Se canceló la conexión.".into()),
        _ = tokio::time::sleep(espera) => return Err("No se autorizó a tiempo.".into()),
        codigo = esperar_el_codigo(&escucha, &estado) => codigo?,
    };
    permiso.canjear(&codigo, &verificador, &vuelta).await.map_err(|err| err.mensaje())
}

/// Atiende lo que llega al puerto hasta que llega la respuesta de Google. El navegador también pide el ícono de la
/// pestaña: eso no es la respuesta. Cada conexión se atiende aparte, porque el navegador puede abrir alguna de más
/// que no manda nada; si se atendieran de a una, esa trabaría la que trae el código.
async fn esperar_el_codigo(escucha: &TcpListener, estado: &str) -> Result<String, String> {
    let mut atendiendo = tokio::task::JoinSet::new();
    loop {
        tokio::select! {
            aceptada = escucha.accept() => match aceptada {
                Ok((conexion, _)) => {
                    atendiendo.spawn(atender(conexion, estado.to_string()));
                }
                // Si aceptar falla (por ejemplo, sin conexiones libres), se reintenta en un rato y no enseguida.
                Err(_) => tokio::time::sleep(Duration::from_millis(100)).await,
            },
            Some(Ok(Some(resultado))) = atendiendo.join_next() => return resultado,
        }
    }
}

/// `None` si el pedido no es la respuesta de Google.
async fn atender(mut conexion: TcpStream, estado: String) -> Option<Result<String, String>> {
    let mut leido = Vec::new();
    let mut trozo = [0; 2048];
    // Alcanza con la primera línea; un pedido que no la manda entera no es el de Google.
    while !leido.contains(&b'\n') && leido.len() < 16 * 1024 {
        let n = conexion.read(&mut trozo).await.ok()?;
        if n == 0 {
            break;
        }
        leido.extend_from_slice(&trozo[..n]);
    }
    let primera = String::from_utf8_lossy(&leido).lines().next().unwrap_or("").to_string();
    let ruta = primera.strip_prefix("GET ").and_then(|resto| resto.split(' ').next()).unwrap_or("");
    let url = tauri::Url::parse(&format!("http://127.0.0.1{ruta}")).ok();
    let Some(url) = url.filter(|u| u.path() == "/") else {
        let _ = conexion.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
        return None;
    };
    let parametro = |nombre: &str| url.query_pairs().find(|(clave, _)| clave == nombre).map(|(_, valor)| valor.into_owned());
    let codigo = parametro("code").filter(|_| parametro("state").as_deref() == Some(estado.as_str()));
    let (codigo_http, cuerpo) = match codigo {
        Some(_) => (
            "200 OK",
            pagina(
                "Colmena quedó conectada",
                "Ya podés cerrar esta pestaña y volver a Colmena: las entregas confirmadas se van a cargar en tu calendario \"Colmena\".",
            ),
        ),
        None => ("400 Bad Request", pagina("No se conectó", "Google no autorizó a Colmena. Podés cerrar esta pestaña y volver a intentarlo desde Cuenta.")),
    };
    let respuesta = format!(
        "HTTP/1.1 {codigo_http}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{cuerpo}",
        cuerpo.len()
    );
    let _ = conexion.write_all(respuesta.as_bytes()).await;
    let _ = conexion.shutdown().await;
    Some(codigo.ok_or_else(|| "Google no autorizó a Colmena.".to_string()))
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use chrono::{Local, TimeZone};
    use serde_json::json;

    use super::*;
    use crate::calendario::google::tests::{CuentaEnMemoria, HttpFalso};
    use crate::calendario::google::{ClienteDeGoogle, DireccionesDeGoogle};

    fn permiso(http: Arc<HttpFalso>) -> (PermisoDeGoogle<HttpFalso>, Arc<CuentaEnMemoria>) {
        let cuenta = Arc::new(CuentaEnMemoria::default());
        let cliente = ClienteDeGoogle { id: "cliente".into(), secreto: "secreto".into() };
        let reloj = Arc::new(|| Local.timestamp_millis_opt(0).unwrap());
        (PermisoDeGoogle::new(DireccionesDeGoogle::falso("http://127.0.0.1:4011"), cliente, Box::new(cuenta.clone()), http, reloj), cuenta)
    }

    /// Hace de navegador: pide una dirección de la PC y devuelve el estado y la página.
    async fn navegar(url: String) -> (u16, String) {
        let respuesta = crate::calendario::http::HttpDeVerdad::new()
            .unwrap()
            .pedir(crate::calendario::http::PedidoHttp { metodo: crate::calendario::http::Metodo::Get, url, cabeceras: vec![], cuerpo: None })
            .await
            .unwrap();
        (respuesta.estado, String::from_utf8_lossy(&respuesta.cuerpo).into_owned())
    }

    #[tokio::test]
    async fn abre_el_navegador_espera_la_respuesta_en_la_pc_y_cambia_el_codigo_con_el_verificador() {
        let http = HttpFalso::con([(200, json!({ "access_token": "corto", "refresh_token": "largo", "id_token": "a.e30.b" }))]);
        let (permiso, cuenta) = permiso(http.clone());
        let abierta = Arc::new(Mutex::new(String::new()));
        let anotada = abierta.clone();

        let cancelar = CancellationToken::new();
        let conectar = conectar(&permiso, move |url| *anotada.lock().unwrap() = url.to_string(), &cancelar, ESPERA);
        let navegador = async {
            while abierta.lock().unwrap().is_empty() {
                tokio::task::yield_now().await;
            }
            let url = tauri::Url::parse(&abierta.lock().unwrap()).unwrap();
            let parametro = |nombre: &str| url.query_pairs().find(|(c, _)| c == nombre).unwrap().1.into_owned();
            let vuelta = parametro("redirect_uri");
            // Una conexión que el navegador abre de más y no manda nada no traba la respuesta.
            let _ociosa = TcpStream::connect(vuelta.trim_start_matches("http://")).await.unwrap();
            // El ícono de la pestaña no es la respuesta; un `state` que no es el suyo, tampoco.
            assert_eq!(navegar(format!("{vuelta}/favicon.ico")).await.0, 404);
            let ok = navegar(format!("{vuelta}/?code=4%2Fcodigo&state={}", parametro("state"))).await;
            (ok, vuelta)
        };
        let (resultado, ((estado, pagina), vuelta)) = tokio::join!(conectar, navegador);

        resultado.unwrap();
        assert_eq!(estado, 200);
        assert!(pagina.contains("Colmena quedó conectada"), "{pagina}");
        assert_eq!(cuenta.0.lock().unwrap().as_ref().and_then(|c| c.refresh.clone()).as_deref(), Some("largo"));
        let formulario = http.formulario(0);
        assert!(formulario.contains(&("code".into(), "4/codigo".into())), "{formulario:?}");
        assert!(formulario.contains(&("redirect_uri".into(), vuelta)), "{formulario:?}");
        assert!(formulario.iter().any(|(c, v)| c == "code_verifier" && v.len() == 64));
    }

    #[tokio::test]
    async fn si_google_vuelve_sin_codigo_o_con_otro_state_no_se_conecta() {
        let (permiso, cuenta) = permiso(Arc::new(HttpFalso::default()));
        let abierta = Arc::new(Mutex::new(String::new()));
        let anotada = abierta.clone();

        let cancelar = CancellationToken::new();
        let conectar = conectar(&permiso, move |url| *anotada.lock().unwrap() = url.to_string(), &cancelar, ESPERA);
        let navegador = async {
            while abierta.lock().unwrap().is_empty() {
                tokio::task::yield_now().await;
            }
            let url = tauri::Url::parse(&abierta.lock().unwrap()).unwrap();
            let vuelta = url.query_pairs().find(|(c, _)| c == "redirect_uri").unwrap().1.into_owned();
            navegar(format!("{vuelta}/?error=access_denied&state=otro")).await
        };
        let (resultado, (estado, pagina)) = tokio::join!(conectar, navegador);

        assert_eq!(resultado, Err("Google no autorizó a Colmena.".into()));
        assert_eq!(estado, 400);
        assert!(pagina.contains("No se conectó"));
        assert_eq!(*cuenta.0.lock().unwrap(), None);
    }

    #[tokio::test]
    async fn se_corta_al_cancelar_o_si_no_se_autoriza_a_tiempo() {
        let (permiso, _) = permiso(Arc::new(HttpFalso::default()));
        let cancelar = CancellationToken::new();
        let cancelada = cancelar.clone();

        let resultado = conectar(&permiso, move |_| cancelada.cancel(), &cancelar, ESPERA).await;
        assert_eq!(resultado, Err("Se canceló la conexión.".into()));

        let resultado = conectar(&permiso, |_| {}, &CancellationToken::new(), Duration::from_millis(50)).await;
        assert_eq!(resultado, Err("No se autorizó a tiempo.".into()));
    }
}
