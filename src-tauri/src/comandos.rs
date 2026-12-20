//! O que a tela pode pedir.

use std::{fs, path::Path, sync::Arc};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State, ipc::Response};

use crate::{
    banco::{Cadastro, Config, Gravacao, Pessoa, Tipo, Trecho},
    erro::{Erro, Resultado},
    fila, gravacoes,
    ia::{self, Pedido},
    nomes,
    nucleo::Nucleo,
    render,
    segredos::{self, Segredo},
    sistema, transcricao,
    volume::Volume,
    youtube,
};

type N<'a> = State<'a, Arc<Nucleo>>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NaTela {
    #[serde(flatten)]
    gravacao: Gravacao,
    /// O OBS ainda está escrevendo no arquivo.
    gravando: bool,
    /// Pedidos à IA sem resposta ainda.
    pensando: Vec<Pedido>,
}

/// As gravações da pasta, da mais nova para a mais antiga.
#[tauri::command(async)]
pub fn listar_gravacoes(app: AppHandle, n: N) -> Resultado<Vec<NaTela>> {
    let pasta = n.banco.config()?.pasta_gravacoes;
    // A tela só pode tocar os vídeos desta pasta e os finais feitos pelo app.
    let tocaveis = app.asset_protocol_scope();
    tocaveis.allow_directory(&pasta, false)?;
    let achadas = gravacoes::procurar(Path::new(&pasta))
        .map_err(|_| Erro::aviso(format!("Não consegui abrir a pasta {pasta}. Confira em Ajustes.")))?;
    let mut lista = Vec::with_capacity(achadas.len());
    for a in achadas {
        let quando = a.gravada_em.format("%Y-%m-%dT%H:%M:%S").to_string();
        let arquivo = a.arquivo.to_string_lossy();
        let id = n.banco.registrar(&arquivo, a.tamanho, &quando, nomes::culto(a.gravada_em))?;
        let mut gravacao = n.gravacao(id)?;
        // O vídeo final pode ter sido apagado ou movido pelo Windows.
        gravacao.arquivo_final.take_if(|f| !Path::new(f).exists());
        if let Some(arquivo) = &gravacao.arquivo_final {
            tocaveis.allow_file(arquivo)?;
        }
        lista.push(NaTela {
            gravando: gravacao.duracao.is_none() && sistema::em_gravacao(&a.arquivo),
            pensando: n.pensando().iter().filter(|(g, _)| *g == id).map(|(_, p)| *p).collect(),
            gravacao,
        });
    }
    Ok(lista)
}

/// Mede a duração das gravações novas; são muitas na primeira vez.
#[tauri::command(async)]
pub fn medir_duracao(n: N, id: i64) -> Resultado<Option<f64>> {
    let gravacao = n.banco.gravacao(id)?;
    let duracao = n.ferramentas.sondar(Path::new(&gravacao.arquivo))?.duracao;
    n.banco.gravar(id, "duracao", duracao)?;
    Ok(duracao)
}

#[tauri::command(async)]
pub fn trechos(n: N, id: i64) -> Resultado<Vec<Trecho>> {
    n.banco.trechos(id)
}

/// Um byte por 10 ms, de 0 a 90 dB; vazio enquanto o áudio não foi extraído.
#[tauri::command(async)]
pub fn volume(n: N, id: i64) -> Resultado<Response> {
    Ok(Response::new(fs::read(transcricao::arquivo_de_volume(&n, id)?).unwrap_or_default()))
}

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Ponta {
    Inicio,
    Fim,
}

/// Leva o corte para a pausa antes da frase (início) ou depois dela (fim).
#[tauri::command(async)]
pub fn cortar_na_frase(n: N, id: i64, ponta: Ponta, frase: usize) -> Resultado<f64> {
    let volume = Volume::novo(fs::read(transcricao::arquivo_de_volume(&n, id)?)?);
    let trechos = n.banco.trechos(id)?;
    if frase >= trechos.len() {
        return Err(Erro::aviso("Esta frase não está mais na transcrição."));
    }
    let tempo = match ponta {
        Ponta::Inicio => transcricao::inicio_em(&volume, &trechos, frase),
        Ponta::Fim => transcricao::fim_em(&volume, &trechos, frase),
    };
    mover_corte(n, id, ponta, tempo)
}

/// Muda o corte e devolve onde ele ficou.
#[tauri::command(async)]
pub fn mover_corte(n: N, id: i64, ponta: Ponta, tempo: f64) -> Resultado<f64> {
    let coluna = if ponta == Ponta::Inicio { "inicio" } else { "fim" };
    let duracao = n.banco.gravacao(id)?.duracao.unwrap_or(f64::MAX);
    let tempo = tempo.clamp(0.0, duracao);
    n.banco.gravar(id, coluna, tempo)?;
    n.mudou();
    Ok(tempo)
}

/// Campos que a pessoa escreve ou escolhe na tela.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Campo {
    Culto,
    Pregador,
    Titulo,
    Descricao,
}

/// Roda na thread principal, e não em paralelo como os outros comandos: cada
/// tecla digitada chega aqui, e a ordem importa.
#[tauri::command]
pub fn preencher(n: N, id: i64, campo: Campo, valor: String) -> Resultado<()> {
    let coluna = match campo {
        Campo::Culto => "culto",
        Campo::Pregador => "pregador",
        Campo::Titulo => "titulo",
        Campo::Descricao => "descricao",
    };
    n.banco.gravar(id, coluna, valor)?;
    // Um envio interrompido levaria os dados antigos: recomeça com os novos.
    n.banco.gravar(id, "envio_url", None::<String>)
}

#[tauri::command(async)]
pub fn transcrever(n: N, id: i64) -> Resultado<()> {
    fila::enfileirar(&n, id, Tipo::Transcricao)
}

#[tauri::command(async)]
pub fn sugerir(n: N, id: i64, pedido: Pedido) -> Resultado<()> {
    if segredos::ler(Segredo::Claude)?.is_none() {
        return Err(Erro::aviso("Cadastre a chave do Claude em Ajustes para receber sugestões."));
    }
    ia::pedir(&n, id, pedido);
    Ok(())
}

/// Aprova os cortes e põe a renderização na fila.
#[tauri::command(async)]
pub fn renderizar(n: N, id: i64) -> Resultado<()> {
    render::Plano::novo(&n.ferramentas, &n.banco.gravacao(id)?, &n.banco.config()?)?;
    fila::enfileirar(&n, id, Tipo::Render)
}

/// Põe o envio na fila. `publicar_em` vazio mantém o vídeo privado.
#[tauri::command(async)]
pub fn enviar(n: N, id: i64, publicar_em: Option<String>) -> Resultado<()> {
    if segredos::ler(Segredo::Youtube)?.is_none() {
        return Err(Erro::aviso("Conecte o canal do YouTube em Ajustes."));
    }
    if n.banco.gravacao(id)?.publicar_em != publicar_em {
        n.banco.gravar(id, "publicar_em", publicar_em)?;
        n.banco.gravar(id, "envio_url", None::<String>)?;
    }
    youtube::validar(&n.banco.gravacao(id)?)?;
    fila::enfileirar(&n, id, Tipo::Envio)
}

#[tauri::command(async)]
pub fn cancelar(n: N, id: i64, tipo: Tipo) -> Resultado<()> {
    fila::cancelar(&n, id, tipo)
}

/// Apaga o vídeo final para liberar espaço. A gravação bruta nunca é apagada.
#[tauri::command(async)]
pub fn apagar_final(n: N, id: i64) -> Resultado<()> {
    if let Some(arquivo) = n.banco.gravacao(id)?.arquivo_final {
        if Path::new(&arquivo).exists() {
            fs::remove_file(arquivo)?;
        }
        n.banco.gravar(id, "arquivo_final", None::<String>)?;
        n.mudou();
    }
    Ok(())
}

#[tauri::command(async)]
pub fn mostrar_final(n: N, id: i64) -> Resultado<()> {
    let arquivo = n.banco.gravacao(id)?.arquivo_final.unwrap_or_default();
    tauri_plugin_opener::reveal_item_in_dir(arquivo)
        .map_err(|_| Erro::aviso("O vídeo final não está mais na pasta."))
}

#[tauri::command(async)]
pub fn abrir_no_studio(n: N, id: i64) -> Resultado<()> {
    let video = n.banco.gravacao(id)?.youtube_id.unwrap_or_default();
    abrir_endereco(format!("https://studio.youtube.com/video/{video}/edit"))
}

#[tauri::command(async)]
pub fn abrir_endereco(url: String) -> Resultado<()> {
    if !url.starts_with("https://") {
        return Err(Erro::aviso("Endereço inválido."));
    }
    tauri_plugin_opener::open_url(url, None::<&str>)
        .map_err(|e| Erro::aviso(format!("Não consegui abrir o navegador: {e}")))
}

// ---- ajustes ----

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Ajustes {
    config: Config,
    prompt_cortes_padrao: &'static str,
    prompt_titulo_padrao: &'static str,
    tem_chave_claude: bool,
    tem_credencial_google: bool,
    pregadores: Vec<Pessoa>,
    visitantes: Vec<Pessoa>,
}

#[tauri::command(async)]
pub fn ajustes(n: N) -> Resultado<Ajustes> {
    Ok(Ajustes {
        config: n.banco.config()?,
        prompt_cortes_padrao: ia::PROMPT_CORTES,
        prompt_titulo_padrao: ia::PROMPT_TITULO,
        tem_chave_claude: segredos::ler(Segredo::Claude)?.is_some(),
        tem_credencial_google: segredos::ler(Segredo::Google)?.is_some(),
        pregadores: n.banco.pessoas(Cadastro::Pregadores)?,
        visitantes: n.banco.pessoas(Cadastro::Visitantes)?,
    })
}

#[tauri::command(async)]
pub fn salvar_config(n: N, mut config: Config) -> Resultado<()> {
    // O canal só muda ao conectar ou desconectar.
    config.canal = n.banco.config()?.canal;
    n.banco.salvar_config(&config)?;
    n.mudou();
    Ok(())
}

#[tauri::command(async)]
pub fn salvar_pessoa(n: N, cadastro: Cadastro, pessoa: Pessoa) -> Resultado<()> {
    n.banco.salvar_pessoa(cadastro, &pessoa)
}

#[tauri::command(async)]
pub fn remover_pessoa(n: N, cadastro: Cadastro, id: i64) -> Resultado<()> {
    n.banco.remover_pessoa(cadastro, id)
}

/// Guarda a chave do Claude, ou apaga quando vem vazia.
#[tauri::command(async)]
pub fn salvar_chave_claude(chave: String) -> Resultado<()> {
    match chave.trim() {
        "" => segredos::apagar(Segredo::Claude),
        chave => segredos::guardar(Segredo::Claude, chave),
    }
}

#[tauri::command(async)]
pub fn importar_credencial_google(arquivo: String) -> Resultado<()> {
    youtube::importar_credencial(&fs::read_to_string(arquivo)?)
}

#[tauri::command]
pub async fn conectar_youtube(app: AppHandle, n: N<'_>) -> Resultado<()> {
    youtube::conectar(&n).await?;
    // Traz o app de volta para a frente do navegador.
    if let Some(janela) = app.get_webview_window("main") {
        janela.set_focus()?;
    }
    Ok(())
}

#[tauri::command(async)]
pub fn desconectar_youtube(n: N) -> Resultado<()> {
    youtube::desconectar(&n)
}
