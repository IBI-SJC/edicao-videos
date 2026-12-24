//! Regras de nome: culto pela data, título e descrição do YouTube e arquivo final.

use chrono::{Datelike, NaiveDateTime, Timelike, Weekday};

use crate::erro::{Erro, Resultado};

/// Limite do YouTube, contando a sequência e o pregador.
const LIMITE_TITULO: usize = 100;
const MESES: [&str; 12] = [
    "janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro",
    "outubro", "novembro", "dezembro",
];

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

/// A descrição que o vídeo ganha sozinho: `Culto de oração. 09 de dezembro de 2026.`
pub fn descricao(data: NaiveDateTime, culto: &str) -> String {
    let dia = format!("{:02} de {} de {}", data.day(), MESES[data.month0() as usize], data.year());
    let culto = culto.trim();
    // Quem escreve "Culto de Natal" não quer "Culto Culto de Natal".
    let culto = match culto.get(..6) {
        Some(comeco) if comeco.eq_ignore_ascii_case("culto ") => culto[6..].trim_start(),
        _ => culto,
    };
    match culto.to_lowercase().as_str() {
        "" => dia,
        "oração" => format!("Culto de oração. {dia}."),
        nome @ ("matutino" | "evangelístico") => format!("Culto {nome}. {dia}."),
        _ => format!("Culto {culto}. {dia}."),
    }
}

/// O que o aplicativo acrescenta ao título: ` - Distorções da Fé - Ir. Gabriel Augusto`.
fn sufixo(sequencia: &str, pregador: &str) -> String {
    match sequencia.trim() {
        "" => format!(" - {pregador}"),
        sequencia => format!(" - {sequencia} - {pregador}"),
    }
}

/// Quantos caracteres sobram para a parte editável do título.
pub fn espaco_do_titulo(sequencia: &str, pregador: &str) -> usize {
    LIMITE_TITULO.saturating_sub(sufixo(sequencia, pregador).chars().count())
}

pub fn titulo_completo(titulo: &str, sequencia: &str, pregador: &str) -> Resultado<String> {
    let titulo = titulo.trim();
    if titulo.is_empty() {
        return Err(Erro::aviso("Escreva o título do vídeo."));
    }
    if [titulo, sequencia].iter().any(|t| t.contains(['<', '>'])) {
        return Err(Erro::aviso("O YouTube não aceita os sinais < e > no título."));
    }
    let sobra = espaco_do_titulo(sequencia, pregador);
    if titulo.chars().count() > sobra {
        return Err(Erro::aviso(format!(
            "O título pode ter até {sobra} caracteres, para caber o que vem depois dele."
        )));
    }
    Ok(titulo.to_owned() + &sufixo(sequencia, pregador))
}

/// `2026-09-27 - Matutino - Ir. Victor Ferro`, sem a extensão.
pub fn arquivo_final(data: NaiveDateTime, culto: &str, pregador: &str) -> String {
    let limpo = |s: &str| {
        s.replace(|c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c), " ").trim().to_owned()
    };
    let partes = [data.format("%Y-%m-%d").to_string(), limpo(culto), limpo(pregador)];
    partes.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" - ")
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
    fn descricao_traz_o_culto_e_a_data_por_extenso() {
        for (nome, culto, esperado) in [
            ("2026-09-27 10-38-28.mkv", "Matutino", "Culto matutino. 27 de setembro de 2026."),
            ("2026-09-20 18-31-13.mkv", "Evangelístico", "Culto evangelístico. 20 de setembro de 2026."),
            ("2026-12-09 19-50-00.mkv", " oração ", "Culto de oração. 09 de dezembro de 2026."),
            ("2026-12-25 19-00-00.mkv", "Culto de Natal", "Culto de Natal. 25 de dezembro de 2026."),
            ("2026-03-14 19-00-00.mkv", "Santa Ceia", "Culto Santa Ceia. 14 de março de 2026."),
            ("2026-08-08 19-23-08.mkv", "", "08 de agosto de 2026"),
        ] {
            assert_eq!(descricao(data(nome), culto), esperado, "{nome}");
        }
    }

    #[test]
    fn titulo_sempre_termina_com_o_pregador() {
        assert_eq!(
            titulo_completo(" Renovando as forças ", " ", "Ir. Victor Ferro").unwrap(),
            "Renovando as forças - Ir. Victor Ferro"
        );
        assert_eq!(
            titulo_completo("O objetivo da fé", "Distorções da Fé ", "Ir. Gabriel Augusto").unwrap(),
            "O objetivo da fé - Distorções da Fé - Ir. Gabriel Augusto"
        );
        for (titulo, sequencia) in [("  ", ""), ("A <fé>", ""), ("A fé", "Fé > obras")] {
            assert!(titulo_completo(titulo, sequencia, "Ir. Victor Ferro").is_err());
        }
    }

    #[test]
    fn titulo_completo_nunca_passa_do_limite_do_youtube() {
        let pregador = "Ir. Guilherme Santos";
        for sequencia in ["", "Carta aos Filipenses"] {
            let cabe = "ã".repeat(espaco_do_titulo(sequencia, pregador));
            assert_eq!(titulo_completo(&cabe, sequencia, pregador).unwrap().chars().count(), 100);
            assert!(titulo_completo(&(cabe + "a"), sequencia, pregador).is_err());
        }
    }

    #[test]
    fn arquivo_final_segue_o_padrao_da_pasta_youtube() {
        let data = data("2026-09-27 10-38-28.mkv");
        assert_eq!(
            arquivo_final(data, "Matutino", "Ir. Victor Ferro"),
            "2026-09-27 - Matutino - Ir. Victor Ferro"
        );
        assert_eq!(arquivo_final(data, "Ceia/Batismo?", "Pr. A"), "2026-09-27 - Ceia Batismo - Pr. A");
        assert_eq!(arquivo_final(data, "Matutino", ""), "2026-09-27 - Matutino");
    }
}
