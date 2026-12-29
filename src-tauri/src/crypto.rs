use std::fs;
use std::path::Path;

use aes_gcm::{
    aead::{Aead, KeyInit},
    Aes256Gcm, Nonce,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use rand::RngCore;
use zeroize::Zeroizing;

use crate::error::{AppError, AppResult};

pub struct LocalCipher {
    key: Zeroizing<[u8; 32]>,
}

impl LocalCipher {
    pub fn load_or_create(key_path: &Path) -> AppResult<Self> {
        if let Some(parent) = key_path.parent() {
            fs::create_dir_all(parent)?;
        }
        if key_path.exists() {
            let raw = fs::read_to_string(key_path)?;
            let decoded = B64
                .decode(raw.trim())
                .map_err(|e| AppError::Crypto(format!("Không giải mã được khóa cục bộ: {e}")))?;
            if decoded.len() != 32 {
                return Err(AppError::Crypto("Độ dài khóa cục bộ không hợp lệ".into()));
            }
            let mut key = Zeroizing::new([0u8; 32]);
            key.copy_from_slice(&decoded);
            return Ok(Self { key });
        }

        let mut key = Zeroizing::new([0u8; 32]);
        rand::rngs::OsRng.fill_bytes(key.as_mut());
        fs::write(key_path, B64.encode(key.as_ref()))?;
        Ok(Self { key })
    }

    #[cfg(test)]
    pub fn ephemeral() -> Self {
        let mut key = Zeroizing::new([0u8; 32]);
        rand::rngs::OsRng.fill_bytes(key.as_mut());
        Self { key }
    }

    pub fn encrypt(&self, plaintext: &str) -> AppResult<(String, String)> {
        let cipher = Aes256Gcm::new_from_slice(self.key.as_ref())
            .map_err(|e| AppError::Crypto(format!("Khởi tạo AES-GCM thất bại: {e}")))?;
        let mut nonce_bytes = [0u8; 12];
        rand::rngs::OsRng.fill_bytes(&mut nonce_bytes);
        let nonce = Nonce::from_slice(&nonce_bytes);
        let ct = cipher
            .encrypt(nonce, plaintext.as_bytes())
            .map_err(|e| AppError::Crypto(format!("Mã hóa thất bại: {e}")))?;
        Ok((B64.encode(ct), B64.encode(nonce_bytes)))
    }

    pub fn decrypt(&self, ct_b64: &str, nonce_b64: &str) -> AppResult<String> {
        let cipher = Aes256Gcm::new_from_slice(self.key.as_ref())
            .map_err(|e| AppError::Crypto(format!("Khởi tạo AES-GCM thất bại: {e}")))?;
        let ct = B64
            .decode(ct_b64)
            .map_err(|e| AppError::Crypto(format!("Ciphertext không hợp lệ: {e}")))?;
        let nonce_bytes = B64
            .decode(nonce_b64)
            .map_err(|e| AppError::Crypto(format!("Nonce không hợp lệ: {e}")))?;
        if nonce_bytes.len() != 12 {
            return Err(AppError::Crypto("Nonce không đủ 12 bytes".into()));
        }
        let plain = cipher
            .decrypt(Nonce::from_slice(&nonce_bytes), ct.as_ref())
            .map_err(|e| AppError::Crypto(format!("Giải mã thất bại: {e}")))?;
        String::from_utf8(plain)
            .map_err(|e| AppError::Crypto(format!("Dữ liệu giải mã không phải UTF-8: {e}")))
    }
}
