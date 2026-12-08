#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error("{0}")]
    Invalid(String),
    #[error("文件操作失败：{0}")]
    Io(#[from] std::io::Error),
    #[error("Windows 操作失败：{0}")]
    Windows(#[from] windows::core::Error),
    #[error("{operation} 失败：{source}")]
    WindowsCall {
        operation: &'static str,
        #[source]
        source: windows::core::Error,
    },
    #[error("配置格式错误，原文件已保留：{0}")]
    ConfigRead(#[from] toml::de::Error),
    #[error("无法生成配置：{0}")]
    ConfigWrite(#[from] toml::ser::Error),
}

pub(crate) type Result<T> = std::result::Result<T, Error>;
