//! Chaves e logins ficam no Gerenciador de Credenciais do Windows, nunca no banco.

use keyring::{Entry, Error};

use crate::erro::Resultado;

/// As chaves foram guardadas com este nome, de antes de o app se chamar Prosa.
/// Se ele mudar, o app abre sem nenhuma delas.
const SERVICO: &str = "Editor de Pregações";

#[derive(Clone, Copy)]
pub enum Segredo {
    /// Chave da API do Claude.
    Claude,
    /// Credencial OAuth criada no Google Cloud, em JSON.
    Google,
    /// Login do canal: o refresh token do YouTube.
    Youtube,
}

fn entrada(segredo: Segredo) -> Resultado<Entry> {
    let nome = match segredo {
        Segredo::Claude => "claude",
        Segredo::Google => "google",
        Segredo::Youtube => "youtube",
    };
    Ok(Entry::new(SERVICO, nome)?)
}

pub fn ler(segredo: Segredo) -> Resultado<Option<String>> {
    match entrada(segredo)?.get_password() {
        Err(Error::NoEntry) => Ok(None),
        resultado => Ok(Some(resultado?)),
    }
}

pub fn guardar(segredo: Segredo, valor: &str) -> Resultado<()> {
    Ok(entrada(segredo)?.set_password(valor)?)
}

pub fn apagar(segredo: Segredo) -> Resultado<()> {
    match entrada(segredo)?.delete_credential() {
        Err(Error::NoEntry) => Ok(()),
        resultado => Ok(resultado?),
    }
}
