//! O que a tela pode pedir.

use std::{collections::HashSet, fs, path::Path, sync::Arc};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State, WebviewWindow, ipc::Response};
use tauri_plugin_dialog::DialogExt;

use crate::{
    banco::{Cadastro, Config, Gravacao, Pessoa, Tipo, Trecho},
    erro::{Erro, Resultado},
    fila, gravacoes,
    ia::{self, Pedido},
    limpeza, nomes,
    nucleo::Nucleo,
    render,
    segredos::{self, Segredo},
    sistema, thumbnail, transcricao,
    volume::Volume,
    youtube,
};

type N<'a> = State<'a, Arc<Nucleo>>;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NaTela {
    #[serde(flatten)]
    gravacao: Gravacao,
    /// A gravação bruta está na pasta e ainda pode ser usada.
    bruto: bool,
    /// Vídeos que já deviam ter sido apagados, mas estão abertos em outro programa.
    presos: Vec<String>,
    /// O OBS ainda está escrevendo no arquivo.
    gravando: bool,
    /// Pedidos à IA sem resposta ainda.
    pensando: Vec<Pedido>,
}

/// As gravações, da mais nova para a mais antiga.
#[tauri::command(async)]
pub fn listar_gravacoes(app: AppHandle, n: N) -> Resultado<Vec<NaTela>> {
    let _ = limpeza::apagar_sobras(&n);
    let lista = listar(&n)?;
    // A tela só pode tocar os vídeos desta pasta e os finais feitos pelo app.
    let tocaveis = app.asset_protocol_scope();
    tocaveis.allow_directory(n.banco.config()?.pasta_gravacoes, false)?;
    for arquivo in lista.iter().filter_map(|g| g.gravacao.arquivo_final.as_ref()) {
        tocaveis.allow_file(arquivo)?;
    }
    Ok(lista)
}

/// Junta o que está na pasta com o que já saiu dela, mas deixou no banco a
/// transcrição ou o vídeo final.
fn listar(n: &Nucleo) -> Resultado<Vec<NaTela>> {
    let pasta = n.banco.config()?.pasta_gravacoes;
    let achadas = gravacoes::procurar(Path::new(&pasta))
        .map_err(|_| Erro::aviso(format!("Não consegui abrir a pasta {pasta}. Confira em Ajustes.")))?;
    let mut na_pasta = HashSet::new();
    for a in achadas {
        let quando = a.gravada_em.format("%Y-%m-%dT%H:%M:%S").to_string();
        let arquivo = a.arquivo.to_string_lossy();
        na_pasta.insert(n.banco.registrar(&arquivo, a.tamanho, &quando, nomes::culto(a.gravada_em))?);
    }
    let sobras = n.banco.sobras()?;
    let mut lista = Vec::with_capacity(na_pasta.len());
    for id in n.banco.gravacoes()? {
        let mut gravacao = n.gravacao(id)?;
        let vale_guardar = gravacao.transcrita || gravacao.renderizada();
        // As que continuam em outra pasta voltam quando ela for escolhida.
        if !na_pasta.contains(&id) && (!vale_guardar || Path::new(&gravacao.arquivo).exists()) {
            continue;
        }
        // O vídeo final pode ter sido apagado ou movido pelo Windows.
        gravacao.arquivo_final.take_if(|f| !Path::new(f).exists());
        let arquivo = Path::new(&gravacao.arquivo);
        let presos = || sobras.iter().filter(|s| s.gravacao == id).map(|s| Path::new(&s.arquivo));
        let bruto = na_pasta.contains(&id) && !presos().any(|preso| preso == arquivo);
        lista.push(NaTela {
            bruto,
            presos: presos().filter_map(|a| Some(a.file_name()?.to_string_lossy().into())).collect(),
            gravando: bruto && gravacao.duracao.is_none() && sistema::em_gravacao(arquivo),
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
    Sequencia,
    TextoThumb,
    Descricao,
}

/// Roda na thread principal, e não em paralelo como os outros comandos: cada
/// tecla digitada chega aqui, e a ordem importa. Devolve a descrição quando ela
/// muda junto com o culto.
#[tauri::command]
pub fn preencher(n: N, id: i64, campo: Campo, valor: String) -> Resultado<Option<String>> {
    let mut descricao = None;
    match campo {
        Campo::Culto => descricao = n.banco.mudar_culto(id, &valor)?,
        Campo::Pregador => n.banco.gravar(id, "pregador", valor)?,
        Campo::Titulo => n.banco.gravar(id, "titulo", valor)?,
        Campo::Sequencia => n.banco.gravar(id, "sequencia", valor)?,
        // Não vai junto com o vídeo: o que já subiu dele continua valendo.
        Campo::TextoThumb => return n.banco.gravar(id, "texto_thumb", valor).map(|()| None),
        Campo::Descricao => n.banco.gravar(id, "descricao", valor)?,
    }
    // Um envio interrompido levaria os dados antigos: recomeça com os novos.
    n.banco.gravar(id, "envio_url", None::<String>)?;
    Ok(descricao)
}

#[tauri::command(async)]
pub fn transcrever(n: N, id: i64) -> Resultado<()> {
    transcricao::conferir_som(&n, id)?;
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

fn exigir_canal() -> Resultado<()> {
    let conectado = segredos::ler(Segredo::Youtube)?.map(|_| ());
    conectado.ok_or_else(|| Erro::aviso("Conecte o canal do YouTube em Ajustes."))
}

/// Põe na fila o envio do vídeo e da thumbnail. `publicar_em` vazio mantém o
/// vídeo privado.
#[tauri::command(async)]
pub fn enviar(n: N, id: i64, publicar_em: Option<String>, imagem: String) -> Resultado<()> {
    exigir_canal()?;
    if n.banco.gravacao(id)?.publicar_em != publicar_em {
        n.banco.gravar(id, "publicar_em", publicar_em)?;
        n.banco.gravar(id, "envio_url", None::<String>)?;
    }
    youtube::validar(&n.banco.gravacao(id)?)?;
    thumbnail::guardar(&n, id, &imagem)?;
    fila::enfileirar(&n, id, Tipo::Envio)
}

/// Põe ou troca a thumbnail do vídeo que já está no YouTube.
#[tauri::command(async)]
pub fn enviar_thumbnail(n: N, id: i64, imagem: String) -> Resultado<()> {
    exigir_canal()?;
    let g = n.banco.gravacao(id)?;
    // Sem vídeo enviado, a fila mandaria o vídeo, e isso ninguém confirmou.
    if g.youtube_id.is_none() || g.fazendo(Tipo::Render) {
        return Err(Erro::aviso("A thumbnail vai junto com a nova versão do vídeo."));
    }
    thumbnail::guardar(&n, id, &imagem)?;
    fila::enfileirar(&n, id, Tipo::Envio)
}

/// Salva a thumbnail onde a pessoa escolher, com o nome do vídeo final.
#[tauri::command(async)]
pub fn salvar_thumbnail(janela: WebviewWindow, n: N, id: i64, imagem: String) -> Resultado<()> {
    let g = n.banco.gravacao(id)?;
    let data = g.gravada_em.parse().map_err(|_| Erro::aviso("Data inválida."))?;
    let escolhido = janela
        .dialog()
        .file()
        .set_parent(&janela)
        .set_directory(n.banco.config()?.pasta_finais)
        .set_file_name(nomes::arquivo_final(data, &g.culto, &g.pregador) + ".png")
        .add_filter("Imagem PNG", &["png"])
        .blocking_save_file();
    if let Some(arquivo) = escolhido.and_then(|a| a.into_path().ok()) {
        fs::write(arquivo, thumbnail::ler(&imagem)?)?;
    }
    Ok(())
}

#[tauri::command(async)]
pub fn cancelar(n: N, id: i64, tipo: Tipo) -> Resultado<()> {
    fila::cancelar(&n, id, tipo)
}

/// Apaga do computador os vídeos de uma gravação que já está no YouTube, como
/// as que foram enviadas antes de o aplicativo fazer isso sozinho.
#[tauri::command(async)]
pub fn apagar_videos(n: N, id: i64) -> Resultado<()> {
    let g = n.banco.gravacao(id)?;
    if g.youtube_id.is_none() || g.fazendo(Tipo::Render) {
        return Err(Erro::aviso("Os vídeos só podem ser apagados depois do envio ao YouTube."));
    }
    if !g.transcrita && Path::new(&g.arquivo).exists() {
        return Err(Erro::aviso("Transcreva a gravação antes de apagar os vídeos, para não perder o texto."));
    }
    n.banco.dispensar_videos(id)?;
    limpeza::apagar_sobras(&n)?;
    n.mudou();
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

#[cfg(test)]
mod testes {
    use super::*;

    fn com_gravacoes(nomes: &[&str]) -> (tempfile::TempDir, Arc<Nucleo>) {
        let pasta = tempfile::tempdir().unwrap();
        nomes.iter().for_each(|nome| fs::write(pasta.path().join(nome), "x").unwrap());
        let n = Nucleo::de_teste(pasta.path());
        let pasta_gravacoes = pasta.path().to_string_lossy().into();
        n.banco.salvar_config(&Config { pasta_gravacoes, ..Config::default() }).unwrap();
        (pasta, n)
    }

    /// O dia de cada gravação da lista e se a bruta está lá.
    fn dias(lista: &[NaTela]) -> Vec<(&str, bool)> {
        lista.iter().map(|g| (&g.gravacao.gravada_em[8..10], g.bruto)).collect()
    }

    #[test]
    fn gravacao_transcrita_continua_na_lista_sem_o_video() {
        let videos = ["2026-09-20 18-31-13.mkv", "2026-09-23 19-41-39.mkv", "2026-09-27 10-38-28.mkv"];
        let (pasta, n) = com_gravacoes(&videos);
        let antes = listar(&n).unwrap();
        assert_eq!(dias(&antes), [("27", true), ("23", true), ("20", true)]);

        // A de quarta foi apagada à mão, sem transcrever: não há o que guardar.
        n.banco.gravar(antes[2].gravacao.id, "transcrita", true).unwrap();
        videos[..2].iter().for_each(|v| fs::remove_file(pasta.path().join(v)).unwrap());
        assert_eq!(dias(&listar(&n).unwrap()), [("27", true), ("20", false)]);
    }

    #[test]
    fn renderizada_continua_na_lista_e_a_de_outra_pasta_nao_aparece() {
        let (pasta, n) = com_gravacoes(&["2026-09-20 18-31-13.mkv", "2026-09-27 10-38-28.mkv"]);
        let id = listar(&n).unwrap()[0].gravacao.id;
        let pronto = pasta.path().join("Youtube").join("final.mp4");
        fs::create_dir(pronto.parent().unwrap()).unwrap();
        fs::write(&pronto, "x").unwrap();
        n.banco.concluir_render(id, &pronto.to_string_lossy(), None).unwrap();

        // Aberta em outro programa, ela ainda está na pasta, mas não serve mais.
        let lista = listar(&n).unwrap();
        assert_eq!(dias(&lista), [("27", false), ("20", true)]);
        assert_eq!(lista[0].presos, ["2026-09-27 10-38-28.mkv"]);
        limpeza::apagar_sobras(&n).unwrap();
        let lista = listar(&n).unwrap();
        assert!(lista[0].presos.is_empty() && lista[0].gravacao.arquivo_final.is_some());

        let outra = tempfile::tempdir().unwrap();
        let pasta_gravacoes = outra.path().to_string_lossy().into();
        n.banco.salvar_config(&Config { pasta_gravacoes, ..Config::default() }).unwrap();
        assert_eq!(dias(&listar(&n).unwrap()), [("27", false)]);
    }
}
