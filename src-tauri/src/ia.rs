//! Pede ao Claude a sugestão dos cortes e dos títulos. Só o texto da
//! transcrição sai do computador; o áudio e o vídeo, não.

use std::{fmt::Write, fs, sync::Arc};

use anthropic::{
    ApiErrorKind, CallError, Client,
    types::beta::messages::{
        BetaEffortLevel, BetaFallbacksParam, BetaMessageParam, BetaOutputConfig,
        MessageCreateParams,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::{
    banco::{Confianca, Ponto, Sugestao, Trecho},
    erro::{Erro, Resultado},
    nomes,
    nucleo::Nucleo,
    segredos::{self, Segredo},
    transcricao::{self, arquivo_de_volume},
    volume::Volume,
};

pub const PROMPT_CORTES: &str = include_str!("prompts/cortes.txt");
pub const PROMPT_TITULO: &str = include_str!("prompts/titulo.txt");

/// Parte do pedido que não é editável: o app depende deste formato.
const FORMATO_CORTES: &str = "\
Você recebe a transcrição automática, com erros de reconhecimento, em linhas numeradas com o \
minuto e o segundo em que cada uma começa. Para cada corte, devolva o motivo em uma frase curta \
que cite a fala decisiva, o número da linha e a sua confiança. No início, a linha é a primeira \
que fica no vídeo; no fim, a última que fica. Quando o ponto não estiver nas linhas recebidas, \
devolva null no número da linha.";

const FORMATO_TITULO: &str = "\
Você recebe a transcrição automática da mensagem, com erros de reconhecimento. Devolva três \
títulos diferentes entre si, sem passar do limite de caracteres pedido. O primeiro é o que o \
aplicativo adota enquanto ninguém escolhe outro. Não inclua o nome da sequência, o do pregador, a \
data nem o culto: o aplicativo acrescenta a sequência e o pregador depois do título.";

#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Pedido {
    Cortes,
    Titulo,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct Cortes {
    inicio: Corte,
    fim: Corte,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct Corte {
    motivo: String,
    linha: Option<usize>,
    confianca: Confianca,
}

#[derive(Debug, Deserialize, JsonSchema)]
struct Titulos {
    titulos: Vec<String>,
}

/// Faz o pedido em segundo plano. Sem chave cadastrada, ou sem nenhuma fala na
/// gravação, não faz nada: os cortes e o título ficam por conta de quem edita.
pub fn pedir(n: &Arc<Nucleo>, id: i64, pedido: Pedido) {
    let Ok(Some(chave)) = segredos::ler(Segredo::Claude) else { return };
    let sem_fala = n.banco.trechos(id).is_ok_and(|t| t.is_empty());
    if sem_fala || !n.pensando().insert((id, pedido)) {
        return;
    }
    n.mudou();
    let n = n.clone();
    tauri::async_runtime::spawn(async move {
        let resultado = async {
            let cliente = Client::new(chave)
                .map_err(|_| Erro::aviso("A chave do Claude está em um formato inválido."))?;
            match pedido {
                Pedido::Cortes => sugerir_cortes(&n, id, &cliente).await,
                Pedido::Titulo => sugerir_titulos(&n, id, &cliente).await,
            }
        };
        if let Err(e) = resultado.await {
            let _ = n.banco.gravar(id, "aviso_ia", e.to_string());
        }
        n.pensando().remove(&(id, pedido));
        n.mudou();
    });
}

async fn sugerir_cortes(n: &Nucleo, id: i64, cliente: &Client) -> Resultado<()> {
    let gravacao = n.banco.gravacao(id)?;
    // A lista pode crescer durante a resposta; os números valem para esta cópia.
    let trechos = n.banco.trechos(id)?;
    let sistema = n.banco.config()?.prompt_cortes.unwrap_or(PROMPT_CORTES.into());
    let texto = numerar(&trechos, gravacao.duracao.unwrap_or_default());
    let cortes: Cortes =
        perguntar(n, cliente, &sistema, FORMATO_CORTES, texto, BetaEffortLevel::High).await?;

    let volume = Volume::novo(fs::read(arquivo_de_volume(n, id)?)?);
    let ponto = |c: Corte, tempo: fn(&Volume, &[Trecho], usize) -> f64| {
        let linha = c.linha.filter(|&l| l < trechos.len())?;
        let tempo = tempo(&volume, &trechos, linha);
        Some(Ponto { tempo, confianca: c.confianca, motivo: c.motivo })
    };
    let mut sugestao = Sugestao {
        inicio: ponto(cortes.inicio, transcricao::inicio_em),
        fim: ponto(cortes.fim, transcricao::fim_em),
    };
    if let (Some(inicio), Some(fim)) = (&sugestao.inicio, &sugestao.fim)
        && inicio.tempo >= fim.tempo
    {
        sugestao.fim = None;
    }
    n.banco.guardar_sugestao(id, &sugestao)
}

/// Uma linha por trecho. Onde falta transcrever, avisa que há um pedaço faltando.
fn numerar(trechos: &[Trecho], duracao: f64) -> String {
    let mut texto = format!("Duração da gravação: {}\n\n", minutos(duracao));
    let mut ate = 0.0;
    for (i, t) in trechos.iter().enumerate() {
        if t.inicio - ate > 60.0 {
            let _ = writeln!(texto, "(de {} a {}: sem transcrição)", minutos(ate), minutos(t.inicio));
        }
        let _ = writeln!(texto, "[{i}] {} {}", minutos(t.inicio), t.texto);
        ate = t.fim;
    }
    texto
}

fn minutos(t: f64) -> String {
    let t = t as u64;
    format!("{:02}:{:02}", t / 60, t % 60)
}

async fn sugerir_titulos(n: &Nucleo, id: i64, cliente: &Client) -> Resultado<()> {
    let gravacao = n.banco.gravacao(id)?;
    let (inicio, fim) = (gravacao.inicio.unwrap_or(0.0), gravacao.fim.unwrap_or(f64::MAX));
    let mensagem: Vec<_> = n
        .banco
        .trechos(id)?
        .into_iter()
        .filter(|t| t.fim > inicio && t.inicio < fim)
        .map(|t| t.texto)
        .collect();
    // Sem pregador escolhido, reserva espaço para o nome mais comprido.
    let pregador = match gravacao.pregador.as_str() {
        "" => "Ir. Guilherme Santos",
        pregador => pregador,
    };
    let sequencia = gravacao.sequencia.trim();
    let limite = nomes::espaco_do_titulo(sequencia, pregador);
    let mut pergunta = format!("Cada título pode ter até {limite} caracteres.\n");
    if !sequencia.is_empty() {
        let _ = writeln!(pergunta, "A mensagem faz parte da sequência \"{sequencia}\".");
    }
    if !gravacao.opcoes.is_empty() {
        let _ = writeln!(pergunta, "Já sugeridos, não repita: {}", gravacao.opcoes.join("; "));
    }
    let _ = write!(pergunta, "\nTranscrição:\n{}", mensagem.join("\n"));

    let sistema = n.banco.config()?.prompt_titulo.unwrap_or(PROMPT_TITULO.into());
    let resposta: Titulos =
        perguntar(n, cliente, &sistema, FORMATO_TITULO, pergunta, BetaEffortLevel::Medium).await?;

    let mut opcoes: Vec<_> = resposta
        .titulos
        .iter()
        .map(|t| t.trim().trim_end_matches('.').replace(['<', '>'], ""))
        .filter(|t| !t.is_empty() && t.chars().count() <= limite)
        .collect();
    let Some(melhor) = opcoes.first().cloned() else {
        return Err(Erro::aviso("O Claude não sugeriu um título que coubesse. Tente de novo."));
    };
    opcoes.extend(gravacao.opcoes);
    n.banco.gravar(id, "opcoes", serde_json::to_string(&opcoes)?)?;
    // Lê de novo: alguém pode ter escrito um título enquanto a resposta vinha.
    if n.banco.gravacao(id)?.titulo.is_empty() {
        n.banco.gravar(id, "titulo", melhor)?;
    }
    n.banco.gravar(id, "aviso_ia", None::<String>)
}

async fn perguntar<T: DeserializeOwned + JsonSchema>(
    n: &Nucleo,
    cliente: &Client,
    sistema: &str,
    formato: &str,
    pergunta: String,
    esforco: BetaEffortLevel,
) -> Resultado<T> {
    let modelo = n.banco.config()?.modelo_ia;
    let parametros = MessageCreateParams::new(modelo, [BetaMessageParam::user(pergunta)], 16_000)
        .system(format!("{}\n\n{formato}", sistema.trim()))
        .output_config(BetaOutputConfig::new().effort(esforco))
        // Se um filtro de segurança recusar a pergunta por engano, a própria
        // API tenta outro modelo.
        .add_beta("server-side-fallback-2026-07-01")
        .fallbacks(BetaFallbacksParam::Default);
    let resposta = cliente.beta().messages().parse::<T>(parametros).await.map_err(explicar)?;
    resposta
        .parsed_output
        .map_err(|e| Erro::aviso(format!("O Claude não concluiu a resposta. Tente de novo. ({e})")))
}

fn explicar(erro: CallError) -> Erro {
    let texto = match &erro {
        CallError::Api(e) => match (e.kind(), e.message().unwrap_or_default()) {
            (ApiErrorKind::Authentication, _) => "O Claude recusou a chave. Confira em Ajustes.",
            (ApiErrorKind::PaymentRequired, _) => "Acabaram os créditos da conta do Claude.",
            (_, m) if m.contains("credit balance") => "Acabaram os créditos da conta do Claude.",
            (ApiErrorKind::RateLimit | ApiErrorKind::Overloaded, _) => {
                "O Claude está ocupado agora. Tente de novo em alguns minutos."
            }
            (_, m) => return Erro::aviso(format!("O Claude respondeu com erro: {m}")),
        },
        CallError::Timeout(_) | CallError::Connection(_) => {
            "Sem resposta do Claude. Confira a internet e tente de novo."
        }
        _ => return Erro::aviso(format!("Não consegui falar com o Claude: {erro}")),
    };
    Erro::aviso(texto)
}

#[cfg(test)]
mod testes {
    use anthropic::transport::mock::MockHttpClient;
    use serde_json::{Value, json};

    use super::*;
    use crate::volume::testes::com_fala;

    fn cliente(http: &MockHttpClient) -> Client {
        let cliente = Client::builder().api_key("chave").http_client(http.clone());
        cliente.max_retries(0).build().unwrap()
    }

    fn resposta(http: &MockHttpClient, texto: Value) {
        let corpo = json!({
            "id": "msg_1", "type": "message", "role": "assistant", "model": "claude-opus-5-5",
            "content": [{"type": "text", "text": texto.to_string()}],
            "stop_reason": "end_turn", "stop_sequence": null,
            "usage": {"input_tokens": 1, "output_tokens": 1},
        });
        http.push_json(200, corpo.to_string());
    }

    fn com_transcricao() -> (tempfile::TempDir, Arc<Nucleo>, i64) {
        let pasta = tempfile::tempdir().unwrap();
        let n = Nucleo::de_teste(pasta.path());
        let id = n.banco.gravacao_de_teste();
        let trecho = |inicio, fim, texto: &str| Trecho { inicio, fim, texto: texto.into() };
        let trechos = [
            trecho(0.0, 9.0, "Bom dia, irmãos."),
            trecho(9.0, 15.0, "Vou convidar os irmãos a abrirem suas bíblias."),
            trecho(500.0, 508.0, "Nas forças de Deus. Amém?"),
            trecho(508.0, 515.0, "Vamos ficar em pé para orar."),
        ];
        n.banco.concluir_parte(id, 0, &trechos).unwrap();
        let falas = [(0.0, 8.0), (10.0, 507.0), (510.0, 515.0)];
        fs::write(arquivo_de_volume(&n, id).unwrap(), com_fala(520.0, &falas).niveis).unwrap();
        (pasta, n, id)
    }

    fn corte(linha: Option<usize>) -> Value {
        json!({"motivo": "convite a abrir a Bíblia", "linha": linha, "confianca": "alta"})
    }

    #[tokio::test]
    async fn linhas_escolhidas_viram_cortes_nas_pausas() {
        let (_pasta, n, id) = com_transcricao();
        let http = MockHttpClient::new();
        resposta(&http, json!({"inicio": corte(Some(1)), "fim": corte(Some(2))}));
        sugerir_cortes(&n, id, &cliente(&http)).await.unwrap();

        let g = n.banco.gravacao(id).unwrap();
        assert!((g.inicio.unwrap() - 9.9).abs() < 0.01 && (g.fim.unwrap() - 507.2).abs() < 0.01);
        assert_eq!(g.sugestao.unwrap().inicio.unwrap().confianca, Confianca::Alta);

        let pedido = http.last_request().json();
        assert_eq!(pedido["model"], "claude-opus-5-5");
        assert_eq!(pedido["fallbacks"], "default");
        assert_eq!(pedido["output_config"]["effort"], "high");
        let texto = pedido["messages"][0]["content"].to_string();
        assert!(texto.contains("[1] 00:09 Vou convidar"), "{texto}");
        assert!(texto.contains("(de 00:15 a 08:20: sem transcrição)"), "{texto}");
    }

    #[tokio::test]
    async fn ponto_nao_encontrado_ou_invertido_fica_em_aberto() {
        let (_pasta, n, id) = com_transcricao();
        let http = MockHttpClient::new();
        resposta(&http, json!({"inicio": corte(None), "fim": corte(Some(99))}));
        sugerir_cortes(&n, id, &cliente(&http)).await.unwrap();
        assert_eq!(n.banco.gravacao(id).unwrap().sugestao, Some(Sugestao::default()));

        resposta(&http, json!({"inicio": corte(Some(3)), "fim": corte(Some(0))}));
        sugerir_cortes(&n, id, &cliente(&http)).await.unwrap();
        let g = n.banco.gravacao(id).unwrap();
        assert!(g.inicio.is_some() && g.fim.is_none());
    }

    #[tokio::test]
    async fn titulo_usa_so_a_mensagem_e_respeita_o_limite() {
        let (_pasta, n, id) = com_transcricao();
        n.banco.gravar(id, "pregador", "Ir. Guilherme Santos").unwrap();
        n.banco.gravar(id, "inicio", 9.9).unwrap();
        n.banco.gravar(id, "fim", 507.2).unwrap();
        let http = MockHttpClient::new();
        let comprido = "a".repeat(78);
        resposta(&http, json!({"titulos": [comprido, "Forças renovadas.", "Deus não se cansa"]}));
        sugerir_titulos(&n, id, &cliente(&http)).await.unwrap();
        let g = n.banco.gravacao(id).unwrap();
        assert_eq!(g.titulo, "Forças renovadas");
        assert_eq!(g.opcoes, ["Forças renovadas", "Deus não se cansa"]);
        let pedido = http.last_request().json()["messages"][0]["content"].to_string();
        assert!(pedido.contains("até 77 caracteres") && pedido.contains("forças de Deus"));
        assert!(!pedido.contains("Bom dia") && !pedido.contains("ficar em pé"), "{pedido}");
        assert!(!pedido.contains("sequência"), "{pedido}");

        // Outra rodada não troca o título que a pessoa já escreveu.
        n.banco.gravar(id, "titulo", "Meu título").unwrap();
        n.banco.gravar(id, "sequencia", "Carta aos Filipenses ").unwrap();
        resposta(&http, json!({"titulos": ["Outro"]}));
        sugerir_titulos(&n, id, &cliente(&http)).await.unwrap();
        let g = n.banco.gravacao(id).unwrap();
        assert_eq!((g.titulo.as_str(), g.opcoes.len()), ("Meu título", 3));
        let pedido = http.last_request().json()["messages"][0]["content"].to_string();
        assert!(pedido.contains("até 54 caracteres"), "{pedido}");
        assert!(pedido.contains(r#"da sequência \"Carta aos Filipenses\"."#), "{pedido}");
    }

    #[tokio::test]
    async fn erros_da_api_viram_mensagens_claras() {
        let (_pasta, n, id) = com_transcricao();
        let http = MockHttpClient::new();
        for (status, mensagem, esperado) in [
            (401, "invalid x-api-key", "recusou a chave"),
            (400, "Your credit balance is too low", "Acabaram os créditos"),
            (529, "Overloaded", "ocupado"),
        ] {
            let erro = json!({"type": "error", "error": {"type": "x", "message": mensagem}});
            http.push_json(status, erro.to_string());
            let erro = sugerir_cortes(&n, id, &cliente(&http)).await.unwrap_err().to_string();
            assert!(erro.contains(esperado), "{status}: {erro}");
        }
    }
}
