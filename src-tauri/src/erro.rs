use serde::{Serialize, Serializer};

pub type Resultado<T> = Result<T, Erro>;

#[derive(Debug, thiserror::Error)]
pub enum Erro {
    /// Mensagem já escrita para quem usa o app.
    #[error("{0}")]
    Aviso(String),
    #[error("Cancelado.")]
    Cancelado,
    #[error("Erro no banco de dados: {0}")]
    Banco(#[from] rusqlite::Error),
    #[error("Erro ao acessar um arquivo: {0}")]
    Arquivo(#[from] std::io::Error),
    #[error("Dados em formato inesperado: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Erro no cofre de senhas do Windows: {0}")]
    Cofre(#[from] keyring::Error),
    #[error("Sem resposta da internet: {0}")]
    Rede(#[from] reqwest::Error),
    #[error(transparent)]
    App(#[from] tauri::Error),
}

impl Erro {
    pub fn aviso(texto: impl Into<String>) -> Self {
        Self::Aviso(texto.into())
    }
}

impl Serialize for Erro {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_string())
    }
}
