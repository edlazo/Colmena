//! Cómo están encriptados los datos de la Colmena de Electron, para leerlos sin escribir nada, y la base
//! propia de Colmena (Rust), que se encripta igual que `datos.db`.
//!
//! - Los `.bin` (clave de la base, credenciales, sesión, freno) los encripta `safeStorage` de Electron:
//!   `v10` + nonce (12) + AES-256-GCM + sello (16), con una clave que guarda "Local State"
//!   (`os_crypt.encrypted_key`: `DPAPI` + la clave protegida por Windows para ese usuario).
//! - `datos.db` es la base SQLite entera, encriptada con su propia clave (ver `src/core/db/cipher.ts`):
//!   `NUDB` + versión 1 + nonce (12) + AES-256-GCM + sello (16), con la cabecera como dato asociado.

use aes_gcm::aead::{Aead, AeadCore, OsRng, Payload};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use base64::prelude::*;

const NONCE: usize = 12;
const SELLO: usize = 16;

const PREFIJO_SAFE_STORAGE: &[u8] = b"v10";
const PREFIJO_DPAPI: &[u8] = b"DPAPI";
const CABECERA_BASE: &[u8] = &[0x4e, 0x55, 0x44, 0x42, 1]; // "NUDB", versión 1

/// Desencripta `nonce + datos + sello` con AES-256-GCM. `None` si la clave no es o algo cambió.
fn abrir_gcm(clave: &[u8], datos: &[u8], asociado: &[u8]) -> Option<Vec<u8>> {
    if datos.len() < NONCE + SELLO {
        return None;
    }
    let (nonce, cuerpo) = datos.split_at(NONCE);
    let cifrador = Aes256Gcm::new_from_slice(clave).ok()?;
    cifrador.decrypt(Nonce::from_slice(nonce), Payload { msg: cuerpo, aad: asociado }).ok()
}

/// La clave de `safeStorage` de una carpeta de datos de Electron.
pub struct ClaveDeElectron([u8; 32]);

impl ClaveDeElectron {
    /// La saca del texto de "Local State". Solo la puede abrir el usuario de Windows que la guardó.
    pub fn desde_local_state(texto: &str) -> Option<ClaveDeElectron> {
        let estado: serde_json::Value = serde_json::from_str(texto).ok()?;
        let protegida = BASE64_STANDARD.decode(estado["os_crypt"]["encrypted_key"].as_str()?).ok()?;
        let clave = dpapi::desproteger(protegida.strip_prefix(PREFIJO_DPAPI)?)?;
        Some(ClaveDeElectron(clave.try_into().ok()?))
    }

    /// Lo que escribió `safeStorage.encryptString`.
    pub fn desencriptar(&self, datos: &[u8]) -> Option<Vec<u8>> {
        abrir_gcm(&self.0, datos.strip_prefix(PREFIJO_SAFE_STORAGE)?, &[])
    }
}

/// La clave de la base, tal como la guarda `clave-datos.bin` ya desencriptado: 32 bytes en base64.
pub fn clave_de_la_base(texto: &[u8]) -> Option<[u8; 32]> {
    BASE64_STANDARD.decode(texto).ok()?.try_into().ok()
}

/// Los bytes de la base SQLite que guarda `datos.db`.
pub fn abrir_base(clave: &[u8; 32], sellada: &[u8]) -> Option<Vec<u8>> {
    abrir_gcm(clave, sellada.strip_prefix(CABECERA_BASE)?, CABECERA_BASE)
}

/// La base SQLite encriptada para guardarla, como `seal`. Un nonce nuevo por cada guardado: nunca se
/// repite con la misma clave.
pub fn sellar_base(clave: &[u8; 32], sqlite: &[u8]) -> Vec<u8> {
    let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
    let cuerpo = Aes256Gcm::new(clave.into())
        .encrypt(&nonce, Payload { msg: sqlite, aad: CABECERA_BASE })
        .expect("AES-GCM no falla al encriptar");
    [CABECERA_BASE, nonce.as_slice(), &cuerpo].concat()
}

/// Una clave nueva para la base, al azar.
pub fn clave_nueva() -> [u8; 32] {
    Aes256Gcm::generate_key(&mut OsRng).into()
}

/// La protección de datos de Windows (DPAPI), atada al usuario de Windows.
pub(crate) mod dpapi {
    use std::ptr::{null, null_mut};

    use windows_sys::Win32::Foundation::LocalFree;
    use windows_sys::Win32::Security::Cryptography::{CRYPT_INTEGER_BLOB, CryptUnprotectData};

    pub fn desproteger(datos: &[u8]) -> Option<Vec<u8>> {
        let entrada = CRYPT_INTEGER_BLOB { cbData: datos.len().try_into().ok()?, pbData: datos.as_ptr().cast_mut() };
        let mut salida = CRYPT_INTEGER_BLOB { cbData: 0, pbData: null_mut() };
        // SAFETY: `entrada` apunta a `datos`, que vive durante la llamada y Windows no modifica; si sale
        // bien, `salida` queda con memoria de Windows que se copia y se libera con `LocalFree`.
        unsafe {
            if CryptUnprotectData(&entrada, null_mut(), null(), null(), null(), 0, &mut salida) == 0 {
                return None;
            }
            let copia = std::slice::from_raw_parts(salida.pbData, salida.cbData as usize).to_vec();
            LocalFree(salida.pbData.cast());
            Some(copia)
        }
    }

    /// Lo inverso: lo que guarda Colmena (Rust) y los datos de prueba como los de Electron.
    pub fn proteger(datos: &[u8]) -> Option<Vec<u8>> {
        use windows_sys::Win32::Security::Cryptography::CryptProtectData;
        let entrada = CRYPT_INTEGER_BLOB { cbData: datos.len().try_into().ok()?, pbData: datos.as_ptr().cast_mut() };
        let mut salida = CRYPT_INTEGER_BLOB { cbData: 0, pbData: null_mut() };
        // SAFETY: igual que en `desproteger`.
        unsafe {
            if CryptProtectData(&entrada, null(), null(), null(), null(), 0, &mut salida) == 0 {
                return None;
            }
            let copia = std::slice::from_raw_parts(salida.pbData, salida.cbData as usize).to_vec();
            LocalFree(salida.pbData.cast());
            Some(copia)
        }
    }
}

/// Arma datos encriptados igual que la app de Electron, para los tests.
#[cfg(test)]
pub mod prueba {
    use super::*;

    fn sellar_gcm(clave: &[u8], datos: &[u8], asociado: &[u8]) -> Vec<u8> {
        let nonce = [7u8; NONCE];
        let cifrador = Aes256Gcm::new_from_slice(clave).unwrap();
        let cuerpo = cifrador.encrypt(Nonce::from_slice(&nonce), Payload { msg: datos, aad: asociado }).unwrap();
        [&nonce[..], &cuerpo].concat()
    }

    /// El "Local State" de Electron con esta clave de `safeStorage`.
    pub fn local_state(clave: &[u8; 32]) -> String {
        let protegida = [PREFIJO_DPAPI, &dpapi::proteger(clave).unwrap()].concat();
        serde_json::json!({ "os_crypt": { "audit_enabled": true, "encrypted_key": BASE64_STANDARD.encode(protegida) } })
            .to_string()
    }

    /// Lo que escribe `safeStorage.encryptString`.
    pub fn safe_storage(clave: &[u8; 32], texto: &[u8]) -> Vec<u8> {
        [PREFIJO_SAFE_STORAGE, &sellar_gcm(clave, texto, &[])].concat()
    }

    /// Lo que escribe `seal` de `src/core/db/cipher.ts`.
    pub fn base(clave: &[u8; 32], sqlite: &[u8]) -> Vec<u8> {
        [CABECERA_BASE, &sellar_gcm(clave, sqlite, CABECERA_BASE)].concat()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLAVE: [u8; 32] = [3; 32];
    const OTRA: [u8; 32] = [4; 32];

    #[test]
    fn saca_la_clave_de_local_state_y_desencripta_safe_storage() {
        let clave = ClaveDeElectron::desde_local_state(&prueba::local_state(&CLAVE)).unwrap();
        assert_eq!(clave.desencriptar(&prueba::safe_storage(&CLAVE, b"hola")).unwrap(), b"hola");
    }

    #[test]
    fn local_state_sin_clave_o_sin_dpapi_no_sirve() {
        assert!(ClaveDeElectron::desde_local_state("{}").is_none());
        assert!(ClaveDeElectron::desde_local_state("no es json").is_none());
        let sin_prefijo = serde_json::json!({ "os_crypt": { "encrypted_key": BASE64_STANDARD.encode(b"XXXXXabc") } });
        assert!(ClaveDeElectron::desde_local_state(&sin_prefijo.to_string()).is_none());
    }

    #[test]
    fn safe_storage_con_otra_clave_o_sin_prefijo_no_se_abre() {
        let encriptado = prueba::safe_storage(&CLAVE, b"hola");
        assert!(ClaveDeElectron(OTRA).desencriptar(&encriptado).is_none());
        assert!(ClaveDeElectron(CLAVE).desencriptar(&encriptado[3..]).is_none());
        assert!(ClaveDeElectron(CLAVE).desencriptar(b"v10").is_none());
    }

    #[test]
    fn abre_la_base_sellada() {
        assert_eq!(abrir_base(&CLAVE, &prueba::base(&CLAVE, b"SQLite")).unwrap(), b"SQLite");
    }

    #[test]
    fn la_base_no_se_abre_con_otra_clave_ni_tocada() {
        let sellada = prueba::base(&CLAVE, b"SQLite");
        assert!(abrir_base(&OTRA, &sellada).is_none());
        let mut otra_version = sellada.clone();
        otra_version[4] = 2;
        assert!(abrir_base(&CLAVE, &otra_version).is_none());
        let mut tocada = sellada.clone();
        let ultimo = tocada.len() - 1;
        tocada[ultimo] ^= 1;
        assert!(abrir_base(&CLAVE, &tocada).is_none());
        assert!(abrir_base(&CLAVE, &sellada[..20]).is_none());
    }

    #[test]
    fn la_clave_de_la_base_son_32_bytes_en_base64() {
        assert_eq!(clave_de_la_base(BASE64_STANDARD.encode(CLAVE).as_bytes()), Some(CLAVE));
        assert_eq!(clave_de_la_base(BASE64_STANDARD.encode([1u8; 16]).as_bytes()), None);
        assert_eq!(clave_de_la_base(b"no es base64!"), None);
    }
}
