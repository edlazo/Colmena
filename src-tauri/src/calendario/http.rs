//! Los pedidos a Google, detrás de un rasgo para probar sin servidores (como el `fetchFn` que reciben `GoogleAuth` y
//! `GoogleCalendarClient` en Electron). Los de verdad salen con wreq, sin imitar a Chrome: Google no es MIeL.

use std::time::Duration;

/// Cuánto se espera a Google antes de darlo por caído.
const ESPERA: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Metodo {
    /// Solo lo usan los tests, que hacen de navegador.
    #[cfg_attr(not(test), allow(dead_code))]
    Get,
    Post,
    Put,
    Delete,
}

impl Metodo {
    pub fn nombre(self) -> &'static str {
        match self {
            Metodo::Get => "GET",
            Metodo::Post => "POST",
            Metodo::Put => "PUT",
            Metodo::Delete => "DELETE",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PedidoHttp {
    pub metodo: Metodo,
    pub url: String,
    pub cabeceras: Vec<(&'static str, String)>,
    pub cuerpo: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RespuestaHttp {
    pub estado: u16,
    pub cuerpo: Vec<u8>,
}

/// No llegó respuesta: sin conexión o Google no contestó a tiempo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SinRespuesta;

pub trait Http: Send + Sync + 'static {
    fn pedir(&self, pedido: PedidoHttp) -> impl Future<Output = Result<RespuestaHttp, SinRespuesta>> + Send;
}

pub struct HttpDeVerdad(wreq::Client);

impl HttpDeVerdad {
    pub fn new() -> wreq::Result<HttpDeVerdad> {
        Ok(HttpDeVerdad(wreq::Client::builder().timeout(ESPERA).build()?))
    }
}

impl Http for HttpDeVerdad {
    async fn pedir(&self, pedido: PedidoHttp) -> Result<RespuestaHttp, SinRespuesta> {
        let mut armado = match pedido.metodo {
            Metodo::Get => self.0.get(&pedido.url),
            Metodo::Post => self.0.post(&pedido.url),
            Metodo::Put => self.0.put(&pedido.url),
            Metodo::Delete => self.0.delete(&pedido.url),
        };
        for (nombre, valor) in pedido.cabeceras {
            armado = armado.header(nombre, valor);
        }
        if let Some(cuerpo) = pedido.cuerpo {
            armado = armado.body(cuerpo);
        }
        let respuesta = armado.send().await.map_err(|_| SinRespuesta)?;
        let estado = respuesta.status().as_u16();
        let cuerpo = respuesta.bytes().await.map_err(|_| SinRespuesta)?;
        Ok(RespuestaHttp { estado, cuerpo: cuerpo.to_vec() })
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    #[tokio::test]
    async fn manda_el_metodo_las_cabeceras_y_el_cuerpo_y_devuelve_el_estado_y_lo_que_llega() {
        let escucha = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let direccion = format!("http://{}/calendar/v3/calendars", escucha.local_addr().unwrap());
        let servidor = tokio::spawn(async move {
            let (mut conexion, _) = escucha.accept().await.unwrap();
            // Lee hasta tener el pedido entero: el cuerpo puede llegar aparte de las cabeceras.
            let mut leido = Vec::new();
            let mut trozo = [0; 1024];
            while !String::from_utf8_lossy(&leido).ends_with('}') {
                let n = conexion.read(&mut trozo).await.unwrap();
                if n == 0 {
                    break;
                }
                leido.extend_from_slice(&trozo[..n]);
            }
            let respuesta = "HTTP/1.1 201 Created\r\nContent-Type: application/json\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"id\":\"c\"}\n";
            conexion.write_all(respuesta.as_bytes()).await.unwrap();
            String::from_utf8_lossy(&leido).into_owned()
        });

        let pedido = PedidoHttp {
            metodo: Metodo::Put,
            url: direccion,
            cabeceras: vec![("Authorization", "Bearer corto".into())],
            cuerpo: Some("{\"summary\":\"Colmena\"}".into()),
        };
        let respuesta = HttpDeVerdad::new().unwrap().pedir(pedido).await.unwrap();

        assert_eq!(respuesta, RespuestaHttp { estado: 201, cuerpo: b"{\"id\":\"c\"}\n".to_vec() });
        let recibido = servidor.await.unwrap();
        assert!(recibido.starts_with("PUT /calendar/v3/calendars HTTP/1.1\r\n"), "{recibido}");
        assert!(recibido.to_ascii_lowercase().contains("authorization: bearer corto"), "{recibido}");
        assert!(recibido.ends_with("{\"summary\":\"Colmena\"}"), "{recibido}");
    }

    #[tokio::test]
    async fn sin_nadie_que_conteste_no_hay_respuesta() {
        let puerto = TcpListener::bind("127.0.0.1:0").await.unwrap().local_addr().unwrap().port();
        let pedido = PedidoHttp { metodo: Metodo::Get, url: format!("http://127.0.0.1:{puerto}/"), cabeceras: vec![], cuerpo: None };

        assert_eq!(HttpDeVerdad::new().unwrap().pedir(pedido).await, Err(SinRespuesta));
    }
}
