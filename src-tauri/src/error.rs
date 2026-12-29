use serde::Serialize;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("Lỗi cơ sở dữ liệu: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("Lỗi mã hóa: {0}")]
    Crypto(String),
    #[error("Lỗi IO: {0}")]
    Io(#[from] std::io::Error),
    #[error("Lỗi JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Lỗi dữ liệu đầu vào: {0}")]
    InvalidInput(String),
    #[error("Lỗi kết nối ZKBio: {0}")]
    Collector(String),
    #[error("Không tìm thấy: {0}")]
    NotFound(String),
    #[error("Lỗi Tauri: {0}")]
    Tauri(String),
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

pub type AppResult<T> = Result<T, AppError>;
