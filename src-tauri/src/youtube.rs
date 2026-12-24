//! Login e envio ao YouTube. O vídeo sempre sobe como privado; quando há uma
//! data marcada, é o próprio YouTube que o torna público naquela hora.

use std::{
    io::{ErrorKind, SeekFrom},
    sync::atomic::{AtomicBool, Ordering::Relaxed},
    time::Duration,
};

use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use chrono::{DateTime, Utc};
use reqwest::{
    Client, Response, StatusCode,
    header::{CONTENT_RANGE, CONTENT_TYPE, LOCATION, RANGE},
    redirect::Policy,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::{
    fs::{self, File},
    io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt},
    net::TcpListener,
    time::{sleep, timeout},
};
use url::Url;

use crate::{
    banco::{Gravacao, Tipo},
    erro::{Erro, Resultado},
    nomes,
    nucleo::{Fim, Nucleo},
    segredos::{self, Segredo},
    thumbnail,
};

const AUTORIZACAO: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const ESCOPO_ENVIO: &str = "https://www.googleapis.com/auth/youtube.upload";
const ESCOPO_LEITURA: &str = "https://www.googleapis.com/auth/youtube.readonly";
/// O YouTube exige múltiplos de 256 KiB.
const PEDACO: u64 = if cfg!(test) { 256 << 10 } else { 8 << 20 };
/// Espera inicial entre tentativas; dobra a cada falha seguida.
const ESPERA: Duration = Duration::from_millis(if cfg!(test) { 1 } else { 1000 });
const TENTATIVAS: u32 = 8;

/// Credencial do tipo "Desktop app" (app para computador), criada no Google Cloud.
#[derive(Deserialize, Serialize)]
struct Credencial {
    client_id: String,
    client_secret: String,
}

#[derive(Deserialize)]
struct Login {
    access_token: String,
    refresh_token: Option<String>,
    #[serde(default)]
    scope: String,
}

struct Google {
    http: Client,
    token: String,
    api: String,
    credencial: Credencial,
    acesso: String,
}

/// Guarda a credencial a partir do arquivo baixado do Google Cloud.
pub fn importar_credencial(json: &str) -> Resultado<()> {
    let arquivo: Value = serde_json::from_str(json)
        .map_err(|_| Erro::aviso("Este arquivo não é o JSON da credencial do Google."))?;
    let credencial = Credencial::deserialize(&arquivo["installed"]).map_err(|_| {
        Erro::aviso("Use o JSON de uma credencial do tipo \"Desktop app\" (app para computador).")
    })?;
    segredos::guardar(Segredo::Google, &serde_json::to_string(&credencial)?)
}

/// Abre o navegador para o login e guarda a permissão de enviar vídeos.
pub async fn conectar(n: &Nucleo) -> Resultado<()> {
    let mut google = Google::novo()?;
    let ouvinte = TcpListener::bind(("127.0.0.1", 0)).await?;
    let retorno = format!("http://127.0.0.1:{}", ouvinte.local_addr()?.port());
    let verificador = aleatorio();
    let estado = aleatorio();
    let url = Url::parse_with_params(
        AUTORIZACAO,
        [
            ("client_id", google.credencial.client_id.as_str()),
            ("redirect_uri", &retorno),
            ("response_type", "code"),
            ("scope", &format!("{ESCOPO_ENVIO} {ESCOPO_LEITURA}")),
            ("code_challenge", &BASE64_URL_SAFE_NO_PAD.encode(Sha256::digest(&verificador))),
            ("code_challenge_method", "S256"),
            ("state", &estado),
            // Sem isto o Google só manda o refresh token no primeiro login.
            ("access_type", "offline"),
            ("prompt", "consent select_account"),
        ],
    )
    .expect("endereço fixo");
    tauri_plugin_opener::open_url(url.as_str(), None::<&str>)
        .map_err(|e| Erro::aviso(format!("Não consegui abrir o navegador: {e}")))?;

    let codigo = timeout(Duration::from_secs(300), esperar_codigo(&ouvinte, &estado))
        .await
        .map_err(|_| Erro::aviso("O login não foi concluído a tempo. Tente de novo."))??;
    let login = google
        .entrar(&[
            ("grant_type", "authorization_code"),
            ("code", &codigo),
            ("code_verifier", &verificador),
            ("redirect_uri", &retorno),
        ])
        .await?;
    if !login.scope.contains(ESCOPO_ENVIO) || !login.scope.contains(ESCOPO_LEITURA) {
        return Err(Erro::aviso("Na tela do Google, marque as duas permissões do YouTube."));
    }
    let Some(permissao) = login.refresh_token else {
        return Err(Erro::aviso("O Google não liberou o acesso permanente. Tente de novo."));
    };
    google.acesso = login.access_token;
    let canal = google.canal().await?;
    segredos::guardar(Segredo::Youtube, &permissao)?;
    let mut config = n.banco.config()?;
    config.canal = Some(canal);
    n.banco.salvar_config(&config)
}

pub fn desconectar(n: &Nucleo) -> Resultado<()> {
    segredos::apagar(Segredo::Youtube)?;
    let mut config = n.banco.config()?;
    config.canal = None;
    n.banco.salvar_config(&config)
}

/// 32 bytes sorteados, em um formato que pode ir no endereço.
fn aleatorio() -> String {
    BASE64_URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>())
}

/// Espera o navegador voltar do Google com o código do login.
async fn esperar_codigo(ouvinte: &TcpListener, estado: &str) -> Resultado<String> {
    loop {
        let (mut conexao, _) = ouvinte.accept().await?;
        let mut pedido = [0; 8192];
        // O navegador às vezes abre conexões e não manda nada.
        let Ok(Ok(lidos)) = timeout(Duration::from_secs(2), conexao.read(&mut pedido)).await else {
            continue;
        };
        let codigo = ler_retorno(&String::from_utf8_lossy(&pedido[..lidos]), estado);
        let (status, texto) = match &codigo {
            Some(Ok(_)) => ("200 OK", "Tudo certo! Pode voltar ao Prosa."),
            Some(Err(_)) => ("200 OK", "O acesso não foi liberado. Volte ao Prosa."),
            None => ("404 Not Found", ""),
        };
        let pagina = format!(
            "<!doctype html><meta charset=utf-8><title>Prosa</title>\
             <p style='font:20px system-ui;text-align:center;margin-top:20vh'>{texto}"
        );
        let tamanho = pagina.len();
        let resposta = format!(
            "HTTP/1.1 {status}\r\nContent-Type: text/html\r\nContent-Length: {tamanho}\r\n\
             Connection: close\r\n\r\n{pagina}"
        );
        let _ = conexao.write_all(resposta.as_bytes()).await;
        if let Some(codigo) = codigo {
            return codigo;
        }
    }
}

/// `None` se o pedido não é a volta do login (um favicon, por exemplo).
fn ler_retorno(pedido: &str, estado: &str) -> Option<Resultado<String>> {
    let caminho = pedido.strip_prefix("GET ")?.split(' ').next()?;
    let url = Url::parse("http://127.0.0.1").ok()?.join(caminho).ok()?;
    let campo = |nome| url.query_pairs().find(|(n, _)| n == nome).map(|(_, v)| v.into_owned());
    if campo("state")? != estado {
        return None;
    }
    let recusado = || Erro::aviso("O acesso ao YouTube não foi liberado.");
    Some(campo("code").ok_or_else(recusado))
}

impl Google {
    fn novo() -> Resultado<Self> {
        let credencial = segredos::ler(Segredo::Google)?
            .ok_or_else(|| Erro::aviso("Importe antes a credencial do Google em Ajustes."))?;
        Ok(Self {
            http: Client::builder()
                .connect_timeout(Duration::from_secs(30))
                .timeout(Duration::from_secs(600))
                // O YouTube usa o status 308 para dizer "continue", não para redirecionar.
                .redirect(Policy::none())
                .build()?,
            token: "https://oauth2.googleapis.com/token".into(),
            api: "https://www.googleapis.com".into(),
            credencial: serde_json::from_str(&credencial)?,
            acesso: String::new(),
        })
    }

    async fn entrar(&self, campos: &[(&str, &str)]) -> Resultado<Login> {
        let mut formulario = vec![
            ("client_id", self.credencial.client_id.as_str()),
            ("client_secret", &self.credencial.client_secret),
        ];
        formulario.extend(campos);
        let resposta = self.http.post(&self.token).form(&formulario).send().await?;
        if resposta.status().is_success() {
            return Ok(resposta.json().await?);
        }
        let erro: Value = resposta.json().await.unwrap_or_default();
        Err(Erro::aviso(match erro["error"].as_str().unwrap_or_default() {
            "invalid_grant" => "O login do YouTube venceu. Conecte o canal de novo em Ajustes.".into(),
            "invalid_client" => "O Google não reconheceu a credencial. Importe o JSON de novo.".into(),
            outro => format!("O Google recusou o login ({outro})."),
        }))
    }

    /// O acesso vale uma hora; a permissão guardada serve para pedir outro.
    async fn renovar(&mut self, permissao: &str) -> Resultado<()> {
        let campos = [("grant_type", "refresh_token"), ("refresh_token", permissao)];
        self.acesso = self.entrar(&campos).await?.access_token;
        Ok(())
    }

    async fn canal(&self) -> Resultado<String> {
        let url = format!("{}/youtube/v3/channels?part=snippet&mine=true", self.api);
        let resposta = self.http.get(url).bearer_auth(&self.acesso).send().await?;
        if !resposta.status().is_success() {
            return Err(recusa(resposta).await);
        }
        let canais: Value = resposta.json().await?;
        let nome = canais["items"][0]["snippet"]["title"].as_str();
        nome.map(str::to_owned)
            .ok_or_else(|| Erro::aviso("Esta conta Google não tem um canal no YouTube."))
    }

    /// Anuncia o vídeo ao YouTube e recebe o endereço para onde mandar os bytes.
    async fn abrir_envio(&self, dados: &Value, tamanho: u64) -> Resultado<Response> {
        let url = format!(
            "{}/upload/youtube/v3/videos?uploadType=resumable&part=snippet,status",
            self.api
        );
        let pedido = self
            .http
            .post(url)
            .bearer_auth(&self.acesso)
            .header("X-Upload-Content-Length", tamanho)
            .header("X-Upload-Content-Type", "video/mp4")
            .json(dados);
        Ok(pedido.send().await?)
    }

    /// Manda um pedaço do arquivo, ou só pergunta até onde chegou (`de: None`).
    async fn mandar(&self, sessao: &str, arquivo: &mut File, de: Option<u64>, total: u64) -> Resultado<Response> {
        let mut pedaco = Vec::new();
        let faixa = match de {
            None => format!("bytes */{total}"),
            Some(de) => {
                arquivo.seek(SeekFrom::Start(de)).await?;
                arquivo.take(PEDACO).read_to_end(&mut pedaco).await?;
                format!("bytes {de}-{}/{total}", de + pedaco.len() as u64 - 1)
            }
        };
        let pedido = self.http.put(sessao).bearer_auth(&self.acesso).header(CONTENT_RANGE, faixa);
        Ok(pedido.body(pedaco).send().await?)
    }

    async fn por_thumbnail(&self, video: &str, png: Vec<u8>) -> Resultado<Response> {
        let url = format!(
            "{}/upload/youtube/v3/thumbnails/set?uploadType=media&videoId={video}",
            self.api
        );
        let pedido = self.http.post(url).bearer_auth(&self.acesso).header(CONTENT_TYPE, "image/png");
        Ok(pedido.body(png).send().await?)
    }
}

async fn recusa(resposta: Response) -> Erro {
    let status = resposta.status();
    let erro: Value = resposta.json().await.unwrap_or_default();
    let erro = &erro["error"];
    Erro::aviso(match erro["errors"][0]["reason"].as_str().unwrap_or_default() {
        "quotaExceeded" | "rateLimitExceeded" | "uploadLimitExceeded" | "uploadRateLimitExceeded" => {
            "O limite de envios do YouTube por hoje acabou. Tente de novo amanhã.".into()
        }
        "accessNotConfigured" => {
            "Ative a \"YouTube Data API v3\" no projeto do Google Cloud e tente de novo.".into()
        }
        "youtubeSignupRequired" => "Esta conta Google não tem um canal no YouTube.".into(),
        _ => format!("O YouTube recusou ({status}): {}", erro["message"].as_str().unwrap_or("sem detalhes")),
    })
}

/// Título, descrição e visibilidade que vão para o YouTube.
fn dados_do_video(g: &Gravacao) -> Resultado<Value> {
    let mut status = json!({ "privacyStatus": "private", "selfDeclaredMadeForKids": false });
    if let Some(quando) = &g.publicar_em {
        let quando: DateTime<Utc> =
            quando.parse().map_err(|_| Erro::aviso("A data de publicação é inválida."))?;
        // Com uma data vencida o YouTube publicaria na mesma hora.
        if quando <= Utc::now() {
            return Err(Erro::aviso("O horário marcado para publicar já passou. Escolha outro."));
        }
        status["publishAt"] = json!(quando.to_rfc3339());
    }
    Ok(json!({
        "snippet": {
            "title": nomes::titulo_completo(&g.titulo, &g.sequencia, &g.pregador)?,
            "description": g.descricao,
            "categoryId": "22",
            "defaultLanguage": "pt-BR",
            "defaultAudioLanguage": "pt-BR",
        },
        "status": status,
    }))
}

/// Confere o que dá para conferir antes de pôr o envio na fila. Enquanto há uma
/// renderização pendente, o arquivo que existe é o da versão antiga.
pub fn validar(g: &Gravacao) -> Resultado<()> {
    if g.arquivo_final.is_none() || g.tarefas.iter().any(|t| t.tipo == Tipo::Render) {
        return Err(Erro::aviso("Renderize o vídeo antes de enviar."));
    }
    dados_do_video(g).map(|_| ())
}

pub async fn executar(n: &Nucleo, id: i64, parar: &AtomicBool) -> Resultado<Fim> {
    let permissao = segredos::ler(Segredo::Youtube)?
        .ok_or_else(|| Erro::aviso("Conecte o canal do YouTube em Ajustes."))?;
    enviar(n, id, Google::novo()?, &permissao, parar).await
}

/// Envia o vídeo e, depois dele, a thumbnail. Se só ela falhar, tentar de novo
/// não repete o vídeo.
async fn enviar(
    n: &Nucleo,
    id: i64,
    mut google: Google,
    permissao: &str,
    parar: &AtomicBool,
) -> Resultado<Fim> {
    let g = n.banco.gravacao(id)?;
    let video = match g.youtube_id.clone() {
        Some(video) => video,
        None => enviar_video(n, g, &mut google, permissao, parar).await?,
    };
    let thumbnail = enviar_thumbnail(n, id, &video, &mut google, permissao, parar).await;
    thumbnail.map(|()| Fim::Concluida).map_err(|e| match e {
        Erro::Cancelado => e,
        e => Erro::aviso(format!("O vídeo está no YouTube, mas a thumbnail não. {e}")),
    })
}

async fn enviar_thumbnail(
    n: &Nucleo,
    id: i64,
    video: &str,
    google: &mut Google,
    permissao: &str,
    parar: &AtomicBool,
) -> Resultado<()> {
    let arquivo = thumbnail::arquivo(n, id)?;
    let png = match fs::read(&arquivo).await {
        // Um envio que já estava na fila quando o app ainda não fazia thumbnails.
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
        png => png?,
    };
    let mut falhas = 0;
    loop {
        let resposta = tokio::select! {
            resposta = google.por_thumbnail(video, png.clone()) => resposta,
            () = esperar_parada(parar) => return Err(Erro::Cancelado),
        };
        match resposta {
            Ok(r) if r.status().is_success() => break,
            Ok(r) if r.status() == StatusCode::UNAUTHORIZED => google.renovar(permissao).await?,
            Ok(r) if !r.status().is_server_error() => return Err(recusa(r).await),
            Ok(_) | Err(Erro::Rede(_)) => {}
            Err(e) => return Err(e),
        }
        esperar_para_repetir(&mut falhas, parar).await?;
    }
    n.banco.gravar(id, "thumb_enviada", true)?;
    let _ = fs::remove_file(arquivo).await;
    Ok(())
}

/// Devolve o código que o vídeo ganhou no YouTube.
async fn enviar_video(
    n: &Nucleo,
    g: Gravacao,
    google: &mut Google,
    permissao: &str,
    parar: &AtomicBool,
) -> Resultado<String> {
    let id = g.id;
    let dados = dados_do_video(&g)?;
    let mut arquivo = File::open(g.arquivo_final.unwrap_or_default()).await?;
    let total = arquivo.metadata().await?.len();

    let mut sessao = g.envio_url;
    // De onde mandar o próximo pedaço; `None` quando é preciso perguntar.
    let mut posicao = None;
    let mut recebido = 0;
    let mut falhas = 0;
    loop {
        let pedido = async {
            match &sessao {
                None => google.abrir_envio(&dados, total).await,
                Some(sessao) => google.mandar(sessao, &mut arquivo, posicao, total).await,
            }
        };
        let resposta = tokio::select! {
            resposta = pedido => resposta,
            () = esperar_parada(parar) => return Err(Erro::Cancelado),
        };
        match resposta {
            Ok(r) if sessao.is_none() && r.status().is_success() => {
                let url = r.headers().get(LOCATION).and_then(|l| l.to_str().ok());
                let url = url.ok_or_else(|| Erro::aviso("O YouTube não abriu o envio."))?.to_owned();
                n.banco.gravar(id, "envio_url", &url)?;
                (sessao, posicao, recebido) = (Some(url), Some(0), 0);
                continue;
            }
            Ok(r) if r.status().is_success() => {
                let video: Value = r.json().await?;
                let video = video["id"].as_str();
                let video = video.ok_or_else(|| Erro::aviso("O YouTube não confirmou o envio."))?;
                n.banco.concluir_video(id, video)?;
                return Ok(video.to_owned());
            }
            Ok(r) if r.status() == StatusCode::PERMANENT_REDIRECT => {
                let ate = ultimo_byte(&r).map_or(0, |ultimo| ultimo + 1);
                let so_perguntou = posicao.is_none();
                posicao = (ate < total).then_some(ate);
                if ate > recebido {
                    recebido = ate;
                    falhas = 0;
                    n.progresso(id, Tipo::Envio, recebido as f64 / total as f64);
                    continue;
                }
                if so_perguntou && posicao.is_some() {
                    continue;
                }
            }
            Ok(r) if r.status() == StatusCode::UNAUTHORIZED => google.renovar(permissao).await?,
            // A sessão vale uma semana; vencida, o envio recomeça.
            Ok(r) if sessao.is_some() && matches!(r.status().as_u16(), 404 | 410) => sessao = None,
            Ok(r) if !r.status().is_server_error() => return Err(recusa(r).await),
            Ok(_) | Err(Erro::Rede(_)) => posicao = None,
            Err(e) => return Err(e),
        }
        esperar_para_repetir(&mut falhas, parar).await?;
    }
}

/// Conta mais uma falha e espera, cada vez mais. Depois de muitas, desiste.
async fn esperar_para_repetir(falhas: &mut u32, parar: &AtomicBool) -> Resultado<()> {
    *falhas += 1;
    if *falhas > TENTATIVAS {
        return Err(Erro::aviso(
            "A conexão com o YouTube caiu. Tente de novo: o envio continua de onde parou.",
        ));
    }
    tokio::select! {
        () = sleep(ESPERA * 2u32.pow(*falhas - 1)) => Ok(()),
        () = esperar_parada(parar) => Err(Erro::Cancelado),
    }
}

async fn esperar_parada(parar: &AtomicBool) {
    while !parar.load(Relaxed) {
        sleep(Duration::from_millis(200)).await;
    }
}

/// Lê `Range: bytes=0-524287`, o que o YouTube diz já ter recebido.
fn ultimo_byte(resposta: &Response) -> Option<u64> {
    resposta.headers().get(RANGE)?.to_str().ok()?.rsplit('-').next()?.parse().ok()
}

#[cfg(test)]
mod testes {
    use std::sync::{Arc, Mutex};

    use base64::prelude::BASE64_STANDARD;

    use super::*;
    use crate::limpeza;

    struct Pedido {
        texto: String,
        corpo: Vec<u8>,
    }

    impl Pedido {
        fn ler(bytes: &[u8]) -> Option<Self> {
            let fim = bytes.windows(4).position(|j| j == b"\r\n\r\n")?;
            let texto = String::from_utf8_lossy(&bytes[..fim]).into_owned();
            let mut pedido = Self { texto, corpo: bytes[fim + 4..].to_vec() };
            let tamanho = pedido.cabecalho("content-length").parse().unwrap_or(0);
            pedido.corpo.truncate(tamanho);
            (pedido.corpo.len() == tamanho).then_some(pedido)
        }

        fn cabecalho(&self, nome: &str) -> &str {
            let linhas = self.texto.lines().filter_map(|l| l.split_once(": "));
            linhas.filter(|(n, _)| n.eq_ignore_ascii_case(nome)).map(|(_, v)| v).next().unwrap_or("")
        }
    }

    fn resposta(status: &str, cabecalho: &str, corpo: &str) -> Option<String> {
        let tamanho = corpo.len();
        Some(format!(
            "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {tamanho}\r\n{cabecalho}\r\n{corpo}"
        ))
    }

    /// Faz as vezes do YouTube. Quando `responder` devolve `None`, a conexão cai.
    async fn servidor(mut responder: impl FnMut(Pedido) -> Option<String> + Send + 'static) -> Google {
        let ouvinte = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let base = format!("http://{}", ouvinte.local_addr().unwrap());
        tokio::spawn(async move {
            loop {
                let (mut conexao, _) = ouvinte.accept().await.unwrap();
                let mut bytes = Vec::new();
                let pedido = loop {
                    conexao.read_buf(&mut bytes).await.unwrap();
                    if let Some(pedido) = Pedido::ler(&bytes) {
                        break pedido;
                    }
                };
                if let Some(resposta) = responder(pedido) {
                    conexao.write_all(resposta.as_bytes()).await.unwrap();
                }
            }
        });
        Google {
            http: Client::builder().redirect(Policy::none()).build().unwrap(),
            token: format!("{base}/token"),
            api: base,
            credencial: Credencial { client_id: "c".into(), client_secret: "s".into() },
            acesso: "velho".into(),
        }
    }

    fn pronto_para_enviar() -> (tempfile::TempDir, Arc<Nucleo>, i64, Vec<u8>) {
        let pasta = tempfile::tempdir().unwrap();
        let n = Nucleo::de_teste(pasta.path());
        let id = n.banco.gravacao_de_teste();
        let video: Vec<u8> = (0..600u32 << 8).flat_map(u32::to_le_bytes).collect();
        let arquivo = pasta.path().join("final.mp4");
        std::fs::write(&arquivo, &video).unwrap();
        for (coluna, valor) in [
            ("titulo", "Renovando as forças"),
            ("pregador", "Ir. Victor Ferro"),
            ("arquivo_final", arquivo.to_str().unwrap()),
        ] {
            n.banco.gravar(id, coluna, valor).unwrap();
        }
        (pasta, n, id, video)
    }

    fn sessao(p: &Pedido) -> Option<String> {
        resposta("200 OK", &format!("Location: http://{}/sessao\r\n", p.cabecalho("host")), "")
    }

    #[tokio::test]
    async fn envio_que_cai_continua_de_onde_parou() {
        let (_pasta, n, id, video) = pronto_para_enviar();
        let recebido = Arc::new(Mutex::new(Vec::<u8>::new()));
        let pedidos = Arc::new(Mutex::new(Vec::new()));
        let (guardado, anotados) = (recebido.clone(), pedidos.clone());
        let total = video.len();
        let google = servidor(move |p| {
            if p.texto.starts_with("POST /upload") {
                anotados.lock().unwrap().push(String::from_utf8(p.corpo.clone()).unwrap());
                return sessao(&p);
            }
            let mut guardado = guardado.lock().unwrap();
            let mut anotados = anotados.lock().unwrap();
            anotados.push(p.cabecalho("content-range").to_owned());
            if anotados.len() == 3 {
                guardado.extend(&p.corpo[..100_000]);
                return None;
            }
            guardado.extend(&p.corpo);
            if guardado.len() == total {
                return resposta("201 Created", "", r#"{"id":"abc123"}"#);
            }
            resposta("308 Resume Incomplete", &format!("Range: bytes=0-{}\r\n", guardado.len() - 1), "")
        });
        enviar(&n, id, google.await, "", &AtomicBool::new(false)).await.unwrap();

        assert!(*recebido.lock().unwrap() == video, "o arquivo chegou diferente");
        let g = n.banco.gravacao(id).unwrap();
        assert_eq!((g.youtube_id.as_deref(), g.envio_url), (Some("abc123"), None));
        assert_eq!((g.arquivo_final, n.banco.sobras().unwrap().len()), (None, 1));
        let pedidos = pedidos.lock().unwrap();
        let dados: Value = serde_json::from_str(&pedidos[0]).unwrap();
        assert_eq!(dados["snippet"]["title"], "Renovando as forças - Ir. Victor Ferro");
        assert_eq!(dados["status"], json!({"privacyStatus": "private", "selfDeclaredMadeForKids": false}));
        assert_eq!(
            pedidos[1..],
            [
                "bytes 0-262143/614400",
                "bytes 262144-524287/614400",
                "bytes */614400",
                "bytes 362144-614399/614400",
            ]
        );
    }

    #[tokio::test]
    async fn renova_o_login_e_reabre_sessao_vencida() {
        let (_pasta, n, id, _) = pronto_para_enviar();
        n.banco.gravar(id, "envio_url", "http://127.0.0.1:1/de-outro-dia").unwrap();
        let mut google = servidor(move |p| match p.texto.split(' ').nth(1).unwrap() {
            "/token" => {
                assert!(String::from_utf8_lossy(&p.corpo).contains("refresh_token=permissao"));
                resposta("200 OK", "", r#"{"access_token":"novo"}"#)
            }
            _ if p.cabecalho("authorization") == "Bearer velho" => resposta("401 Unauthorized", "", "{}"),
            "/vencida" => resposta("404 Not Found", "", ""),
            "/sessao" => resposta("200 OK", "", r#"{"id":"abc123"}"#),
            _ => sessao(&p),
        })
        .await;
        n.banco.gravar(id, "envio_url", format!("{}/vencida", google.api)).unwrap();
        google.acesso = "velho".into();
        enviar(&n, id, google, "permissao", &AtomicBool::new(false)).await.unwrap();
        assert_eq!(n.banco.gravacao(id).unwrap().youtube_id.as_deref(), Some("abc123"));
    }

    #[tokio::test]
    async fn se_so_a_thumbnail_falhar_o_video_nao_sobe_de_novo() {
        let (pasta, n, id, _) = pronto_para_enviar();
        n.banco.gravar(id, "sequencia", "Distorções da Fé").unwrap();
        let png = [&b"\x89PNG"[..], &[7; 9000]].concat();
        thumbnail::guardar(&n, id, &format!("data:image/png;base64,{}", BASE64_STANDARD.encode(&png))).unwrap();

        let pedidos = Arc::new(Mutex::new(Vec::new()));
        // Recusa a primeira thumbnail; na segunda vez, cai e depois aceita.
        let respostas = Arc::new(Mutex::new(vec!["200 OK", "500 Internal Server Error", "403 Forbidden"]));
        let youtube = || {
            let (anotados, respostas) = (pedidos.clone(), respostas.clone());
            servidor(move |p| {
                let caminho = p.texto.split(' ').nth(1).unwrap().to_owned();
                anotados.lock().unwrap().push((caminho.clone(), p.cabecalho("content-type").to_owned(), p.corpo.clone()));
                if caminho.contains("/thumbnails/set") {
                    let status = respostas.lock().unwrap().pop().unwrap();
                    return resposta(status, "", r#"{"error":{"message":"sem permissão"}}"#);
                }
                if caminho == "/sessao" { resposta("200 OK", "", r#"{"id":"abc123"}"#) } else { sessao(&p) }
            })
        };
        let parar = AtomicBool::new(false);
        let erro = enviar(&n, id, youtube().await, "", &parar).await.err().unwrap().to_string();
        assert!(erro.contains("thumbnail não") && erro.contains("sem permissão"), "{erro}");
        let g = n.banco.gravacao(id).unwrap();
        assert_eq!((g.youtube_id.as_deref(), g.thumb_enviada), (Some("abc123"), false));
        // O vídeo já chegou: a thumbnail que falta não o segura no computador.
        limpeza::apagar_sobras(&n).unwrap();
        assert!(!pasta.path().join("final.mp4").exists());

        enviar(&n, id, youtube().await, "", &parar).await.unwrap();
        assert!(n.banco.gravacao(id).unwrap().thumb_enviada);
        assert!(!thumbnail::arquivo(&n, id).unwrap().exists());

        let pedidos = pedidos.lock().unwrap();
        let caminhos: Vec<_> = pedidos.iter().map(|(caminho, ..)| caminho.as_str()).collect();
        let da_thumbnail = "/upload/youtube/v3/thumbnails/set?uploadType=media&videoId=abc123";
        assert_eq!(caminhos[1..], ["/sessao", da_thumbnail, da_thumbnail, da_thumbnail]);
        assert!(pedidos[2..].iter().all(|(_, tipo, corpo)| tipo == "image/png" && *corpo == png));
        let dados: Value = serde_json::from_slice(&pedidos[0].2).unwrap();
        assert_eq!(dados["snippet"]["title"], "Renovando as forças - Distorções da Fé - Ir. Victor Ferro");
    }

    #[tokio::test]
    async fn desiste_com_aviso_e_guarda_a_sessao() {
        let (_pasta, n, id, _) = pronto_para_enviar();
        let google = servidor(|p| if p.texto.starts_with("POST") { sessao(&p) } else { None }).await;
        let erro = enviar(&n, id, google, "", &AtomicBool::new(false)).await.err().unwrap();
        assert!(erro.to_string().contains("continua de onde parou"), "{erro}");
        let g = n.banco.gravacao(id).unwrap();
        assert!(g.envio_url.is_some() && g.arquivo_final.is_some());
        assert!(n.banco.sobras().unwrap().is_empty(), "sem o envio, o vídeo fica");

        n.banco.gravar(id, "envio_url", None::<String>).unwrap();
        let cota = r#"{"error":{"message":"m","errors":[{"reason":"quotaExceeded"}]}}"#;
        let google = servidor(move |_| resposta("403 Forbidden", "", cota)).await;
        let erro = enviar(&n, id, google, "", &AtomicBool::new(false)).await.err().unwrap();
        assert!(erro.to_string().contains("amanhã"), "{erro}");
    }

    #[test]
    fn agendamento_so_vale_para_o_futuro() {
        let (_pasta, n, id, _) = pronto_para_enviar();
        let mut g = n.banco.gravacao(id).unwrap();
        g.publicar_em = Some("2999-01-03T22:00:00.000Z".into());
        let status = dados_do_video(&g).unwrap()["status"].take();
        assert_eq!(status["privacyStatus"], "private");
        assert_eq!(status["publishAt"], "2999-01-03T22:00:00+00:00");
        g.publicar_em = Some("2026-09-27T22:00:00.000Z".into());
        assert!(validar(&g).unwrap_err().to_string().contains("já passou"));
        g.publicar_em = None;
        validar(&g).unwrap();
        g.arquivo_final = None;
        assert!(validar(&g).is_err());
    }

    #[test]
    fn nao_envia_a_versao_antiga_enquanto_a_nova_nao_fica_pronta() {
        let (_pasta, n, id, _) = pronto_para_enviar();
        validar(&n.banco.gravacao(id).unwrap()).unwrap();
        n.banco.enfileirar(id, Tipo::Render).unwrap();
        assert!(validar(&n.banco.gravacao(id).unwrap()).is_err());
    }

    #[tokio::test]
    async fn volta_do_login_ignora_o_que_nao_e_dela() {
        let ouvinte = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let endereco = ouvinte.local_addr().unwrap();
        let navegador = async {
            for caminho in ["/favicon.ico", "/?state=outro&code=x", "/?state=certo&code=4%2Fabc"] {
                let mut c = tokio::net::TcpStream::connect(endereco).await.unwrap();
                c.write_all(format!("GET {caminho} HTTP/1.1\r\n\r\n").as_bytes()).await.unwrap();
            }
        };
        let (codigo, ()) = tokio::join!(esperar_codigo(&ouvinte, "certo"), navegador);
        assert_eq!(codigo.unwrap(), "4/abc");
        let recusa = ler_retorno("GET /?error=access_denied&state=certo HTTP/1.1", "certo");
        assert!(recusa.unwrap().is_err());
    }
}
