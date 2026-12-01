//! Los casos de "autorizar con Google" de `tests/calendar-connect.test.ts`.

use std::collections::VecDeque;

use chrono::TimeZone;
use serde_json::json;

use super::*;
use crate::calendario::http::{RespuestaHttp, SinRespuesta};

const EMAIL: &str = "lucia.fernandez@ejemplo.com";

fn cliente() -> ClienteDeGoogle {
    ClienteDeGoogle { id: "cliente.apps.googleusercontent.com".into(), secreto: "secreto-de-prueba".into() }
}

fn conectada() -> CuentaDeGoogle {
    CuentaDeGoogle {
        refresh: Some("largo".into()),
        email: Some(EMAIL.into()),
        calendar_id: Some("cal1".into()),
        synced_at: Some("2026-10-21T18:02:00.000Z".into()),
        leftover: None,
    }
}

/// El `id_token` que da Google con `openid email`: solo importa la parte del medio.
fn id_token(email: &str) -> String {
    format!("cabecera.{}.firma", URL_SAFE_NO_PAD.encode(json!({ "email": email }).to_string()))
}

#[derive(Default)]
pub(crate) struct CuentaEnMemoria(pub Mutex<Option<CuentaDeGoogle>>);

impl AlmacenDeLaCuenta for Arc<CuentaEnMemoria> {
    fn cargar(&self) -> Option<CuentaDeGoogle> {
        self.0.lock().unwrap().clone()
    }

    fn guardar(&self, cuenta: Option<&CuentaDeGoogle>) -> Result<(), String> {
        *self.0.lock().unwrap() = cuenta.cloned();
        Ok(())
    }
}

/// Google de mentira: responde lo que se le cargue (o `200 {}`) y anota cada pedido.
#[derive(Default)]
pub(crate) struct HttpFalso {
    pub pedidos: Mutex<Vec<PedidoHttp>>,
    pub respuestas: Mutex<VecDeque<Result<RespuestaHttp, SinRespuesta>>>,
}

impl HttpFalso {
    pub fn con(respuestas: impl IntoIterator<Item = (u16, Value)>) -> Arc<HttpFalso> {
        let falso = HttpFalso::default();
        falso.respuestas.lock().unwrap().extend(respuestas.into_iter().map(|(estado, cuerpo)| Ok(RespuestaHttp { estado, cuerpo: cuerpo.to_string().into_bytes() })));
        Arc::new(falso)
    }

    /// Los parámetros del formulario de un pedido.
    pub fn formulario(&self, i: usize) -> Vec<(String, String)> {
        let cuerpo = self.pedidos.lock().unwrap()[i].cuerpo.clone().unwrap_or_default();
        form_urlencoded::parse(cuerpo.as_bytes()).into_owned().collect()
    }
}

impl Http for HttpFalso {
    async fn pedir(&self, pedido: PedidoHttp) -> Result<RespuestaHttp, SinRespuesta> {
        self.pedidos.lock().unwrap().push(pedido);
        self.respuestas.lock().unwrap().pop_front().unwrap_or(Ok(RespuestaHttp { estado: 200, cuerpo: b"{}".to_vec() }))
    }
}

struct Prueba {
    cuenta: Arc<CuentaEnMemoria>,
    http: Arc<HttpFalso>,
    ahora: Arc<Mutex<DateTime<Local>>>,
    permiso: PermisoDeGoogle<HttpFalso>,
}

fn prueba(cuenta: Option<CuentaDeGoogle>, http: Arc<HttpFalso>) -> Prueba {
    let cuenta = Arc::new(CuentaEnMemoria(Mutex::new(cuenta)));
    let ahora = Arc::new(Mutex::new(Local.timestamp_millis_opt(0).unwrap()));
    let reloj = ahora.clone();
    let permiso = PermisoDeGoogle::new(DireccionesDeGoogle::de_google(), cliente(), Box::new(cuenta.clone()), http.clone(), Arc::new(move || *reloj.lock().unwrap()));
    Prueba { cuenta, http, ahora, permiso }
}

fn tiene(parametros: &[(String, String)], buscados: &[(&str, &str)]) -> bool {
    buscados.iter().all(|(clave, valor)| parametros.iter().any(|(c, v)| c == clave && v == valor))
}

#[test]
fn pkce_el_reto_es_el_sha_256_del_verificador_en_base64url() {
    let (verificador, reto) = pkce([7; 48]);

    assert_eq!(reto, URL_SAFE_NO_PAD.encode(Sha256::digest(verificador.as_bytes())));
    assert_eq!(verificador.len(), 64);
    assert!(verificador.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-'));
}

#[test]
fn la_direccion_pide_el_permiso_de_su_calendario_y_el_mail_con_pkce_y_un_permiso_que_dure() {
    let url = tauri::Url::parse(&direccion_para_autorizar(&DireccionesDeGoogle::de_google(), &cliente(), "http://127.0.0.1:5555", "reto", "estado")).unwrap();

    assert_eq!(format!("{}{}", url.origin().ascii_serialization(), url.path()), "https://accounts.google.com/o/oauth2/v2/auth");
    let parametros: Vec<(String, String)> = url.query_pairs().into_owned().collect();
    let esperado = [
        ("client_id", "cliente.apps.googleusercontent.com"),
        ("redirect_uri", "http://127.0.0.1:5555"),
        ("response_type", "code"),
        ("scope", "https://www.googleapis.com/auth/calendar.app.created openid email"),
        ("code_challenge", "reto"),
        ("code_challenge_method", "S256"),
        ("state", "estado"),
        ("access_type", "offline"),
        ("prompt", "consent"),
    ];
    assert_eq!(parametros, esperado.map(|(c, v)| (c.to_string(), v.to_string())));
    assert!(PERMISOS.starts_with(PERMISO_DE_CALENDAR));
}

#[tokio::test]
async fn guarda_el_permiso_que_dura_con_el_mail_y_reusa_el_corto_hasta_un_minuto_antes_de_que_venza() {
    let http = HttpFalso::con([
        (200, json!({ "access_token": "corto-1", "expires_in": 3600, "refresh_token": "largo", "id_token": id_token(EMAIL) })),
        (200, json!({ "access_token": "corto-2", "expires_in": 3600 })),
    ]);
    let p = prueba(None, http);

    p.permiso.canjear("codigo", "verificador", "http://127.0.0.1:5555").await.unwrap();
    let esperada = CuentaDeGoogle { refresh: Some("largo".into()), email: Some(EMAIL.into()), calendar_id: None, synced_at: None, leftover: None };
    assert_eq!(p.permiso.cuenta(), Some(esperada));
    assert!(tiene(&p.http.formulario(0), &[("grant_type", "authorization_code"), ("code", "codigo"), ("code_verifier", "verificador"), ("client_secret", "secreto-de-prueba")]));
    assert_eq!(p.http.pedidos.lock().unwrap()[0].url, "https://oauth2.googleapis.com/token");

    assert_eq!(p.permiso.vigente().await.unwrap(), "corto-1");
    *p.ahora.lock().unwrap() += TimeDelta::seconds(3539);
    assert_eq!(p.permiso.vigente().await.unwrap(), "corto-1");
    *p.ahora.lock().unwrap() += TimeDelta::seconds(1);
    assert_eq!(p.permiso.vigente().await.unwrap(), "corto-2");
    assert!(tiene(&p.http.formulario(1), &[("grant_type", "refresh_token"), ("refresh_token", "largo")]));
}

#[tokio::test]
async fn volver_a_conectar_la_misma_cuenta_sigue_con_su_calendario_y_otra_cuenta_arma_el_suyo() {
    let respuesta = |email: &str| (200, json!({ "access_token": "corto", "refresh_token": "nuevo", "id_token": id_token(email) }));
    let anterior = CuentaDeGoogle { refresh: None, ..conectada() };

    let misma = prueba(Some(anterior.clone()), HttpFalso::con([respuesta(EMAIL)]));
    misma.permiso.canjear("c", "v", "http://127.0.0.1:1").await.unwrap();
    let cuenta = misma.cuenta.0.lock().unwrap().clone().unwrap();
    assert_eq!((cuenta.refresh.as_deref(), cuenta.calendar_id.as_deref()), (Some("nuevo"), Some("cal1")));

    let otra = prueba(Some(anterior), HttpFalso::con([respuesta("otra@ejemplo.com")]));
    otra.permiso.canjear("c", "v", "http://127.0.0.1:1").await.unwrap();
    let cuenta = otra.cuenta.0.lock().unwrap().clone().unwrap();
    assert_eq!((cuenta.email.as_deref(), cuenta.calendar_id), (Some("otra@ejemplo.com"), None));
}

#[tokio::test]
async fn volver_a_conectar_la_misma_cuenta_despues_de_que_el_calendario_quedo_en_google_sigue_con_ese_calendario() {
    let sobrante = CuentaDeGoogle { refresh: None, synced_at: None, leftover: Some(Sobrante::Offline), ..conectada() };
    let p = prueba(Some(sobrante), HttpFalso::con([(200, json!({ "access_token": "corto", "refresh_token": "nuevo", "id_token": id_token(EMAIL) }))]));

    p.permiso.canjear("c", "v", "http://127.0.0.1:1").await.unwrap();

    assert_eq!(p.permiso.cuenta(), Some(CuentaDeGoogle { refresh: Some("nuevo".into()), synced_at: None, ..conectada() }));
}

#[tokio::test]
async fn si_google_ya_no_acepta_el_permiso_borra_solo_el_permiso_y_la_cuenta_y_su_calendario_quedan() {
    let p = prueba(Some(conectada()), HttpFalso::con([(400, json!({ "error": "invalid_grant" }))]));

    assert_eq!(p.permiso.vigente().await, Err(ErrorDeGoogle::PermisoVencido));

    assert_eq!(p.permiso.cuenta(), Some(CuentaDeGoogle { refresh: None, ..conectada() }));
    // Sin el permiso que dura, ni se le pregunta a Google.
    assert_eq!(p.permiso.vigente().await, Err(ErrorDeGoogle::PermisoVencido));
    assert_eq!(p.http.pedidos.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn otra_respuesta_de_google_o_ninguna_no_borran_el_permiso() {
    let p = prueba(Some(conectada()), HttpFalso::con([(500, json!({}))]));
    assert_eq!(p.permiso.vigente().await, Err(ErrorDeGoogle::Otro("Google respondió 500 al pedir el permiso.".into())));

    p.http.respuestas.lock().unwrap().push_back(Err(SinRespuesta));
    assert_eq!(p.permiso.vigente().await, Err(ErrorDeGoogle::SinConexion));
    assert_eq!(p.permiso.cuenta(), Some(conectada()));
}

#[tokio::test]
async fn desconectar_avisa_a_google_y_borra_la_cuenta_de_la_pc_aunque_google_no_conteste() {
    let http = Arc::new(HttpFalso::default());
    http.respuestas.lock().unwrap().push_back(Err(SinRespuesta));
    let p = prueba(Some(conectada()), http);

    p.permiso.desconectar(None, None).await.unwrap();

    assert_eq!(p.http.pedidos.lock().unwrap()[0].url, "https://oauth2.googleapis.com/revoke");
    assert!(tiene(&p.http.formulario(0), &[("token", "largo")]));
    assert_eq!(p.permiso.cuenta(), None);
}

#[tokio::test]
async fn desconectar_sin_poder_borrar_el_calendario_lo_deja_anotado() {
    let p = prueba(Some(conectada()), Arc::new(HttpFalso::default()));

    p.permiso.desconectar(Some(Sobrante::Expired), Some("cal1".into())).await.unwrap();

    let esperada = CuentaDeGoogle { refresh: None, email: Some(EMAIL.into()), calendar_id: Some("cal1".into()), synced_at: None, leftover: Some(Sobrante::Expired) };
    assert_eq!(p.permiso.cuenta(), Some(esperada));
}

#[test]
fn lo_guardado_que_no_se_entiende_cuenta_como_nada_y_se_guarda_como_en_electron() {
    let texto = serde_json::to_string(&conectada()).unwrap();
    assert_eq!(texto, r#"{"refresh":"largo","email":"lucia.fernandez@ejemplo.com","calendarId":"cal1","syncedAt":"2026-10-21T18:02:00.000Z"}"#);
    assert_eq!(cuenta_guardada(Some(&texto)), Some(conectada()));
    assert_eq!(cuenta_guardada(Some("un-permiso-de-una-version-de-prueba")), None);
    assert_eq!(cuenta_guardada(Some(r#"{"email":"x"}"#)), None);
    assert_eq!(cuenta_guardada(None), None);
    let sobrante = r#"{"refresh":null,"email":null,"calendarId":"cal1","syncedAt":null,"leftover":"offline"}"#;
    assert_eq!(cuenta_guardada(Some(sobrante)).unwrap().leftover, Some(Sobrante::Offline));
}

#[test]
fn la_cuenta_queda_protegida_en_su_archivo_y_se_borra_con_nada() {
    let (archivo, ruta) = crate::archivo_protegido::de_prueba("google");

    archivo.guardar(Some(&conectada())).unwrap();
    assert_eq!(archivo.cargar(), Some(conectada()));
    assert!(!std::fs::read(&ruta).unwrap().windows(5).any(|w| w == b"largo"));

    archivo.guardar(None).unwrap();
    assert_eq!(archivo.cargar(), None);
}
