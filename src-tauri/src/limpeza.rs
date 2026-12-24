//! Tira do computador os vídeos que já cumpriram o seu papel: a gravação bruta,
//! quando o vídeo final fica pronto, e o final, quando chega ao YouTube. O que
//! se sabe da gravação, a começar pela transcrição, continua no banco.

use std::{fs, io::ErrorKind, sync::Mutex};

use crate::{erro::Resultado, nucleo::Nucleo};

/// As duas filas e a lista pedem a limpeza. Uma de cada vez: com uma lista
/// velha na mão, a segunda poderia apagar um vídeo novo com o mesmo nome.
static LIMPANDO: Mutex<()> = Mutex::new(());

/// Apaga as sobras, sem passar pela lixeira. A que estiver aberta em outro
/// programa continua na tabela e sai em uma das próximas vezes.
pub fn apagar_sobras(n: &Nucleo) -> Resultado<()> {
    let _vez = LIMPANDO.lock().unwrap_or_else(|e| e.into_inner());
    let sobras = n.banco.sobras()?;
    if sobras.is_empty() {
        return Ok(());
    }
    // O vídeo não volta: antes de ele sair, o que se sabe dele tem de estar no
    // disco, e não só na memória do Windows.
    n.banco.juntar()?;
    for sobra in sobras {
        match fs::remove_file(&sobra.arquivo) {
            Err(e) if e.kind() != ErrorKind::NotFound => {}
            _ => n.banco.esquecer_sobra(&sobra.arquivo)?,
        }
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use std::{fs::OpenOptions, os::windows::fs::OpenOptionsExt, path::PathBuf, sync::Arc};

    use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;

    use super::*;
    use crate::banco::Trecho;

    /// Uma gravação transcrita e renderizada, com os dois vídeos na pasta.
    fn renderizada() -> (tempfile::TempDir, Arc<Nucleo>, i64, [PathBuf; 2]) {
        let pasta = tempfile::tempdir().unwrap();
        let n = Nucleo::de_teste(pasta.path());
        let videos = ["2026-09-27 10-38-28.mkv", "final.mp4"].map(|v| pasta.path().join(v));
        videos.iter().for_each(|v| fs::write(v, "vídeo").unwrap());
        let bruto = videos[0].to_string_lossy();
        let id = n.banco.registrar(&bruto, 6, "2026-09-27T10:38:28", "Matutino").unwrap();
        let trecho = Trecho { inicio: 1.0, fim: 2.0, texto: "Amém".into() };
        n.banco.concluir_parte(id, 0, &[trecho]).unwrap();
        n.banco.gravar(id, "transcrita", true).unwrap();
        n.banco.concluir_render(id, &videos[1].to_string_lossy(), None).unwrap();
        (pasta, n, id, videos)
    }

    #[test]
    fn cada_video_sai_na_sua_hora_e_a_transcricao_fica() {
        let (_pasta, n, id, [bruto, pronto]) = renderizada();
        apagar_sobras(&n).unwrap();
        assert!(!bruto.exists() && pronto.exists());

        n.banco.concluir_video(id, "abc123").unwrap();
        apagar_sobras(&n).unwrap();
        assert!(!pronto.exists() && n.banco.sobras().unwrap().is_empty());
        let g = n.banco.gravacao(id).unwrap();
        assert_eq!((g.youtube_id.as_deref(), g.arquivo_final, g.transcrita), (Some("abc123"), None, true));
        assert_eq!(n.banco.trechos(id).unwrap()[0].texto, "Amém");
    }

    #[test]
    fn video_aberto_em_outro_programa_sai_quando_ele_fechar() {
        let (_pasta, n, _, [bruto, pronto]) = renderizada();
        let assistindo = OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(&bruto).unwrap();
        apagar_sobras(&n).unwrap();
        assert!(bruto.exists() && n.banco.sobras().unwrap().len() == 1);

        drop(assistindo);
        apagar_sobras(&n).unwrap();
        assert!(!bruto.exists() && pronto.exists() && n.banco.sobras().unwrap().is_empty());
    }

    #[test]
    fn copia_devolvida_a_pasta_nao_e_apagada() {
        let (_pasta, n, _, [bruto, _]) = renderizada();
        // Apagada à mão antes do aplicativo: não falta mais nada.
        fs::remove_file(&bruto).unwrap();
        apagar_sobras(&n).unwrap();
        fs::write(&bruto, "de volta").unwrap();
        apagar_sobras(&n).unwrap();
        assert!(bruto.exists());
    }
}
