mod banco;
mod comandos;
mod erro;
mod ffmpeg;
mod fila;
mod gravacoes;
mod ia;
mod limpeza;
mod nomes;
mod nucleo;
mod render;
mod segredos;
mod sistema;
mod thumbnail;
mod transcricao;
mod volume;
mod youtube;

use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use tauri::{App, Emitter, Manager, RunEvent};

use crate::{
    banco::Banco,
    erro::{Erro, Resultado},
    ffmpeg::Ferramentas,
    nucleo::{Evento, Nucleo},
};

/// Outra pasta de dados, para testar sem tocar nos dados de verdade.
const DADOS_DE_TESTE: &str = "PROSA_DADOS";

pub fn run() {
    let mut app = tauri::Builder::default();
    // Abrir o app de novo só traz para a frente a janela que já existe. Com
    // outra pasta de dados não há banco em disputa, e o teste abre ao lado.
    if std::env::var_os(DADOS_DE_TESTE).is_none() {
        app = app.plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(janela) = app.get_webview_window("main") {
                let _ = janela.unminimize();
                let _ = janela.set_focus();
            }
        }));
    }
    app.plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let avisar = |e: &Erro| sistema::avisar(&format!("Não consegui abrir o aplicativo.\n\n{e}"));
            Ok(preparar(app).inspect_err(avisar)?)
        })
        .invoke_handler(tauri::generate_handler![
            comandos::abrir_endereco,
            comandos::abrir_no_studio,
            comandos::ajustes,
            comandos::apagar_videos,
            comandos::cancelar,
            comandos::conectar_youtube,
            comandos::cortar_na_frase,
            comandos::desconectar_youtube,
            comandos::enviar,
            comandos::enviar_thumbnail,
            comandos::importar_credencial_google,
            comandos::listar_gravacoes,
            comandos::medir_duracao,
            comandos::mostrar_final,
            comandos::mover_corte,
            comandos::preencher,
            comandos::remover_pessoa,
            comandos::renderizar,
            comandos::salvar_chave_claude,
            comandos::salvar_config,
            comandos::salvar_pessoa,
            comandos::salvar_thumbnail,
            comandos::sugerir,
            comandos::transcrever,
            comandos::trechos,
            comandos::volume,
        ])
        .build(tauri::generate_context!())
        .expect("erro ao abrir o aplicativo")
        .run(|app, evento| {
            if let (RunEvent::Exit, Some(n)) = (evento, app.try_state::<Arc<Nucleo>>()) {
                let _ = n.banco.juntar();
            }
        });
}

fn preparar(app: &mut App) -> Resultado<()> {
    let dados = match std::env::var_os(DADOS_DE_TESTE) {
        Some(pasta) => PathBuf::from(pasta),
        // A pasta tem o nome do `identifier`, que é de antes de o app se chamar
        // Prosa. Se ele mudar, o app abre vazio, sem as transcrições.
        None => app.path().app_local_data_dir()?,
    };
    fs::create_dir_all(&dados)?;
    let banco = Banco::abrir(&dados.join("banco.sqlite"))?;
    completar_config(&banco, &app.path().video_dir()?)?;

    let ferramentas = if cfg!(debug_assertions) {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor")
    } else {
        app.path().resource_dir()?
    };
    let janela = app.handle().clone();
    let avisar = move |evento| {
        let _ = match evento {
            Evento::Mudou => janela.emit("mudou", ()),
            Evento::Progresso(progresso) => janela.emit("progresso", progresso),
        };
    };
    let nucleo = Arc::new(Nucleo::novo(banco, dados, Ferramentas(ferramentas), avisar));
    fila::iniciar(&nucleo);
    app.manage(nucleo);

    if let Some(janela) = app.get_webview_window("main")
        && let (Ok(alca), Ok(escala)) = (janela.hwnd(), janela.scale_factor())
    {
        sistema::ajustar_icone(alca.0, escala);
    }
    Ok(())
}

/// Preenche o que ainda não foi escolhido com as pastas habituais da igreja.
fn completar_config(banco: &Banco, videos: &Path) -> Resultado<()> {
    let mut config = banco.config()?;
    let texto = |p: PathBuf| p.to_string_lossy().into_owned();
    let vinheta = |nome| gravacoes::vinheta(&videos.join("Edição"), nome).map(texto);
    for (campo, padrao) in [
        (&mut config.pasta_gravacoes, Some(texto(videos.to_owned()))),
        (&mut config.pasta_finais, Some(texto(videos.join("Youtube")))),
        (&mut config.vinheta_abertura, vinheta("VINHETA ABERTURA")),
        (&mut config.vinheta_fechamento, vinheta("VINHETA FECHAMENTO")),
    ] {
        if campo.is_empty() {
            *campo = padrao.unwrap_or_default();
        }
    }
    banco.salvar_config(&config)
}
