//! A thumbnail. Quem desenha é a tela, que manda a imagem pronta em um endereço
//! `data:image/png;base64,…`.

use std::{fs, path::PathBuf};

use base64::{Engine, prelude::BASE64_STANDARD};

use crate::{
    erro::{Erro, Resultado},
    nucleo::Nucleo,
};

/// Onde a imagem espera o envio, que pode terminar só na próxima vez que o app
/// for aberto.
pub fn arquivo(n: &Nucleo, id: i64) -> Resultado<PathBuf> {
    Ok(n.pasta_de("thumbnails")?.join(format!("{id}.png")))
}

pub fn guardar(n: &Nucleo, id: i64, imagem: &str) -> Resultado<()> {
    Ok(fs::write(arquivo(n, id)?, ler(imagem)?)?)
}

pub fn ler(imagem: &str) -> Resultado<Vec<u8>> {
    let base64 = imagem.strip_prefix("data:image/png;base64,");
    let png = base64.and_then(|b| BASE64_STANDARD.decode(b).ok()).filter(|png| !png.is_empty());
    png.ok_or_else(|| Erro::aviso("A thumbnail não ficou pronta. Tente de novo."))
}
