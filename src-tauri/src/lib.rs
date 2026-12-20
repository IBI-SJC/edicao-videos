mod banco;
mod comandos;
mod erro;
mod ffmpeg;
mod fila;
mod gravacoes;
mod ia;
mod nomes;
mod nucleo;
mod render;
mod segredos;
mod sistema;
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

pub fn run() {
    tauri::Builder::default()
        // Abrir o app de novo só traz para a frente a janela que já existe.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if let Some(janela) = app.get_webview_window("main") {
                let _ = janela.unminimize();
                let _ = janela.set_focus();
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let avisar = |e: &Erro| sistema::avisar(&format!("Não consegui abrir o aplicativo.\n\n{e}"));
            Ok(preparar(app).inspect_err(avisar)?)
        })
        .invoke_handler(tauri::generate_handler![
            comandos::abrir_endereco,
            comandos::abrir_no_studio,
            comandos::ajustes,
            comandos::apagar_final,
            comandos::cancelar,
            comandos::conectar_youtube,
            comandos::cortar_na_frase,
            comandos::desconectar_youtube,
            comandos::enviar,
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
    // A variável permite testar sem tocar nos dados de verdade.
    let dados = match std::env::var_os("EDITOR_PREGACOES_DADOS") {
        Some(pasta) => PathBuf::from(pasta),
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
