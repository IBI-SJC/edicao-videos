//! Regras de nome: culto pela data, título do YouTube e arquivo final.

use chrono::{Datelike, NaiveDateTime, Timelike, Weekday};

use crate::erro::{Erro, Resultado};

/// Limite do YouTube, contando o sufixo com o pregador.
const LIMITE_TITULO: usize = 100;

/// Lê a data que o OBS põe no nome do arquivo: `2026-09-27 10-38-28.mkv`.
pub fn data_do_nome(nome: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(nome.get(..19)?, "%Y-%m-%d %H-%M-%S").ok()
}

/// Palpite pelo dia da semana e horário; vazio quando não é dia de culto.
pub fn culto(data: NaiveDateTime) -> &'static str {
    match (data.weekday(), data.hour()) {
        (Weekday::Sun, ..14) => "Matutino",
        (Weekday::Sun, _) => "Evangelístico",
        (Weekday::Wed, _) => "Oração",
        _ => "",
    }
}

fn sufixo(pregador: &str) -> String {
    format!(" - {pregador}")
}

/// Quantos caracteres sobram para a parte editável do título.
pub fn espaco_do_titulo(pregador: &str) -> usize {
    LIMITE_TITULO.saturating_sub(sufixo(pregador).chars().count())
}

pub fn titulo_completo(titulo: &str, pregador: &str) -> Resultado<String> {
    let titulo = titulo.trim();
    if titulo.is_empty() {
        return Err(Erro::aviso("Escreva o título do vídeo."));
    }
    if titulo.contains(['<', '>']) {
        return Err(Erro::aviso("O YouTube não aceita os sinais < e > no título."));
    }
    let sobra = espaco_do_titulo(pregador);
    if titulo.chars().count() > sobra {
        return Err(Erro::aviso(format!(
            "O título pode ter até {sobra} caracteres, para caber o nome do pregador."
        )));
    }
    Ok(titulo.to_owned() + &sufixo(pregador))
}

/// `2026-09-27 - Matutino - Ir. Victor Ferro`, sem a extensão.
pub fn arquivo_final(data: NaiveDateTime, culto: &str, pregador: &str) -> String {
    let limpo = |s: &str| {
        s.replace(|c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c), " ").trim().to_owned()
    };
    format!("{} - {} - {}", data.format("%Y-%m-%d"), limpo(culto), limpo(pregador))
}

#[cfg(test)]
mod testes {
    use super::*;

    fn data(nome: &str) -> NaiveDateTime {
        data_do_nome(nome).unwrap()
    }

    #[test]
    fn culto_vem_do_dia_e_do_horario() {
        for (nome, esperado) in [
            ("2026-09-27 10-38-28.mkv", "Matutino"),
            ("2026-09-20 18-31-13.mkv", "Evangelístico"),
            ("2026-09-23 19-41-39.mkv", "Oração"),
            ("2026-08-08 19-23-08.mkv", ""),
        ] {
            assert_eq!(culto(data(nome)), esperado, "{nome}");
        }
        assert_eq!(data_do_nome("VINHETA ABERTURA.mp4"), None);
        assert_eq!(data_do_nome("ção ção ção ção ção.mkv"), None);
    }

    #[test]
    fn titulo_sempre_termina_com_o_pregador() {
        assert_eq!(
            titulo_completo(" Renovando as forças ", "Ir. Victor Ferro").unwrap(),
            "Renovando as forças - Ir. Victor Ferro"
        );
        assert!(titulo_completo("  ", "Ir. Victor Ferro").is_err());
        assert!(titulo_completo("A <fé>", "Ir. Victor Ferro").is_err());
    }

    #[test]
    fn titulo_completo_nunca_passa_do_limite_do_youtube() {
        let pregador = "Ir. Guilherme Santos";
        let cabe = "ã".repeat(espaco_do_titulo(pregador));
        assert_eq!(titulo_completo(&cabe, pregador).unwrap().chars().count(), 100);
        assert!(titulo_completo(&(cabe + "a"), pregador).is_err());
    }

    #[test]
    fn arquivo_final_segue_o_padrao_da_pasta_youtube() {
        let data = data("2026-09-27 10-38-28.mkv");
        assert_eq!(
            arquivo_final(data, "Matutino", "Ir. Victor Ferro"),
            "2026-09-27 - Matutino - Ir. Victor Ferro"
        );
        assert_eq!(arquivo_final(data, "Ceia/Batismo?", "Pr. A"), "2026-09-27 - Ceia Batismo - Pr. A");
    }
}
