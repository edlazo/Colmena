//! Google Calendar: las entregas confirmadas van a un calendario "Colmena" en la cuenta de Google de la persona,
//! con alarmas que llegan al celular aunque la PC esté apagada. Por ahora solo en el modo pruebas, contra el Google
//! falso (`scripts/fake-google.mjs`): hasta el cambio final, Colmena (Rust) no le habla al Google real.

pub mod api;
pub mod en_la_app;
pub mod google;
pub mod http;
pub mod ingreso;
pub mod servicio;
pub mod sincronizar;
