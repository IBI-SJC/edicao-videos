//! Encontra as gravações brutas do OBS e as vinhetas no disco.

use std::{
    fs::{self, DirEntry},
    path::{Path, PathBuf},
};

use chrono::{DateTime, Local, NaiveDateTime};

use crate::{erro::Resultado, nomes};

const VIDEOS: [&str; 6] = ["mkv", "mp4", "mov", "flv", "ts", "m4v"];

#[derive(Debug, PartialEq)]
pub struct Achada {
    pub arquivo: PathBuf,
    pub tamanho: u64,
    pub gravada_em: NaiveDateTime,
}

/// Vídeos soltos na pasta, sem olhar as subpastas (lá ficam vinhetas e finais).
pub fn procurar(pasta: &Path) -> Resultado<Vec<Achada>> {
    let mut achadas = Vec::new();
    for item in fs::read_dir(pasta)? {
        let item = item?;
        let dados = item.metadata()?;
        if dados.is_file() && e_video(&item) {
            let nome = item.file_name();
            let gravada_em = nomes::data_do_nome(&nome.to_string_lossy());
            achadas.push(Achada {
                arquivo: item.path(),
                tamanho: dados.len(),
                gravada_em: match gravada_em {
                    Some(data) => data,
                    None => DateTime::<Local>::from(dados.modified()?).naive_local(),
                },
            });
        }
    }
    achadas.sort_by(|a, b| b.gravada_em.cmp(&a.gravada_em));
    Ok(achadas)
}

/// Procura, sem diferenciar maiúsculas, um vídeo cujo nome comece assim.
pub fn vinheta(pasta: &Path, nome: &str) -> Option<PathBuf> {
    let itens = fs::read_dir(pasta).ok()?.filter_map(Result::ok).filter(e_video);
    let mut achadas: Vec<_> = itens
        .filter(|i| i.file_name().to_string_lossy().to_uppercase().starts_with(nome))
        .map(|i| i.path())
        .collect();
    achadas.sort();
    achadas.into_iter().next()
}

fn e_video(item: &DirEntry) -> bool {
    let caminho = item.path();
    let extensao = caminho.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    VIDEOS.contains(&extensao.as_str())
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn lista_so_videos_da_pasta_do_mais_novo_ao_mais_antigo() {
        let pasta = tempfile::tempdir().unwrap();
        let criar = |nome: &str| fs::write(pasta.path().join(nome), "x").unwrap();
        fs::create_dir(pasta.path().join("Youtube")).unwrap();
        criar("2026-09-20 18-31-13.mkv");
        criar("2026-09-27 10-38-28.MKV");
        criar("notas.txt");
        criar("Youtube/2026-09-20 - Evangelístico - Ir. A.mp4");

        let achadas = procurar(pasta.path()).unwrap();
        let nomes: Vec<_> = achadas.iter().map(|a| a.arquivo.file_name().unwrap()).collect();
        assert_eq!(nomes, ["2026-09-27 10-38-28.MKV", "2026-09-20 18-31-13.mkv"]);
        assert_eq!(achadas[0].gravada_em.to_string(), "2026-09-27 10:38:28");
    }

    #[test]
    fn acha_a_vinheta_pelo_comeco_do_nome() {
        let pasta = tempfile::tempdir().unwrap();
        fs::write(pasta.path().join("Vinheta Abertura.mp4"), "x").unwrap();
        fs::write(pasta.path().join("VINHETA ABERTURA.txt"), "x").unwrap();
        let achada = vinheta(pasta.path(), "VINHETA ABERTURA").unwrap();
        assert_eq!(achada.file_name().unwrap(), "Vinheta Abertura.mp4");
        assert_eq!(vinheta(pasta.path(), "VINHETA FECHAMENTO"), None);
        assert_eq!(vinheta(Path::new("nao-existe"), "VINHETA"), None);
    }
}
