//! Transcreve no próprio computador, em partes de uns 5 minutos. Cada parte
//! pronta é guardada: se o app fechar, continua dali.

use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    sync::{Arc, atomic::AtomicBool},
};

use serde::Deserialize;

use crate::{
    argumentos,
    banco::{Parte, Tipo, Trecho},
    erro::{Erro, Resultado},
    ffmpeg::Ferramentas,
    ia,
    nucleo::{Fim, Nucleo},
    sistema,
    volume::{AMOSTRAS_POR_SEGUNDO, Pausa, Volume},
};

const MODELO: &str = "ggml-large-v3-turbo-q5_0.bin";
const PARTE: f64 = 300.0;

pub fn executar(n: &Arc<Nucleo>, id: i64, parar: &AtomicBool) -> Resultado<Fim> {
    let audio = guardar_audio(n, id, parar)?;
    let volume = preparar(n, id, &audio)?;

    while let Some(parte) = n.banco.proxima_parte(id)? {
        // Entre uma parte e outra, dá a vez a quem espera um vídeo pronto.
        if n.banco.tem_na_fila(Tipo::Render)? {
            return Ok(Fim::CedeuAVez);
        }
        n.progresso(id, Tipo::Transcricao, n.banco.progresso_da_transcricao(id)?);
        let mut trechos = transcrever(&n.ferramentas, &audio, parte, parar)?;
        // No silêncio o Whisper às vezes inventa frases.
        trechos.retain(|t| volume.tem_fala(t.inicio, t.fim));
        n.banco.concluir_parte(id, parte.ordem, &trechos)?;
        // As pontas são transcritas primeiro; com elas já dá para cortar.
        let pontas = n.banco.proxima_parte(id)?.is_some_and(|p| p.ordem == 2);
        if pontas && !n.banco.gravacao(id)?.renderizada() {
            ia::pedir(n, id, ia::Pedido::Cortes);
        }
        n.mudou();
    }

    n.banco.gravar(id, "transcrita", true)?;
    // Sem o vídeo, o som é a única cópia da fala: ele só sai com o texto no disco.
    n.banco.juntar()?;
    fs::remove_file(audio)?;
    let g = n.banco.gravacao(id)?;
    let sem_corte = g.sugestao.is_none() || g.inicio.is_none() || g.fim.is_none();
    if sem_corte && !g.renderizada() {
        ia::pedir(n, id, ia::Pedido::Cortes);
    }
    if g.youtube_id.is_none() {
        ia::pedir(n, id, ia::Pedido::Titulo);
    }
    Ok(Fim::Concluida)
}

/// Onde o som espera até a transcrição terminar.
fn arquivo_de_audio(n: &Nucleo, id: i64) -> Resultado<PathBuf> {
    Ok(n.pasta_de("audio")?.join(format!("{id}.pcm")))
}

/// Para transcrever basta o som guardado ou, na falta dele, a gravação bruta.
pub fn conferir_som(n: &Nucleo, id: i64) -> Resultado<()> {
    if arquivo_de_audio(n, id)?.exists() || Path::new(&n.banco.gravacao(id)?.arquivo).exists() {
        return Ok(());
    }
    Err(Erro::aviso("A gravação bruta não está mais no computador, nem o som dela."))
}

/// Tira o som da gravação, se ainda não foi tirado. Com ele guardado, dá para
/// transcrever mesmo depois que o vídeo sai do computador.
pub fn guardar_audio(n: &Nucleo, id: i64, parar: &AtomicBool) -> Resultado<PathBuf> {
    conferir_som(n, id)?;
    let audio = arquivo_de_audio(n, id)?;
    if !audio.exists() {
        let parcial = audio.with_extension("parcial");
        // Com `async`, o som segue o relógio do vídeo, e os tempos do texto
        // valem para o player e para os cortes.
        let args = argumentos![
            "-i", n.banco.gravacao(id)?.arquivo, "-map", "0:a:0", "-ac", "1",
            "-af", "aresample=async=1:first_pts=0",
            "-ar", AMOSTRAS_POR_SEGUNDO.to_string(), "-f", "s16le", &parcial,
        ];
        n.ferramentas.ffmpeg(args, parar, |_| {})?;
        sistema::garantir_no_disco(&parcial)?;
        fs::rename(parcial, &audio)?;
    }
    Ok(audio)
}

pub fn arquivo_de_volume(n: &Nucleo, id: i64) -> Resultado<PathBuf> {
    Ok(n.pasta_de("volume")?.join(format!("{id}.bin")))
}

/// Mede o volume e planeja as partes, se ainda não foi feito.
fn preparar(n: &Nucleo, id: i64, audio: &Path) -> Resultado<Volume> {
    let medido = arquivo_de_volume(n, id)?;
    if !medido.exists() {
        fs::write(&medido, Volume::medir(File::open(audio)?)?.niveis)?;
        n.mudou();
    }
    let volume = Volume::novo(fs::read(medido)?);
    if volume.duracao() < 1.0 {
        return Err(Erro::aviso("Esta gravação não tem áudio para transcrever."));
    }
    let gravacao = n.banco.gravacao(id)?;
    if gravacao.duracao.is_none() {
        n.banco.gravar(id, "duracao", volume.duracao())?;
    }
    if !n.banco.tem_partes(id)? {
        n.banco.planejar_partes(id, &dividir(&volume))?;
    }
    Ok(volume)
}

/// Divide em partes, emendando nos silêncios. A primeira e a última vêm antes
/// das outras na ordem, porque é nelas que estão os cortes.
fn dividir(volume: &Volume) -> Vec<Parte> {
    let total = volume.duracao();
    let quantas = (total / PARTE).ceil().max(1.0) as u32;
    let emenda = |i: u32| match i {
        0 => 0.0,
        i if i == quantas => total,
        i => {
            let alvo = total * f64::from(i) / f64::from(quantas);
            let pausa = volume.pausa_perto(alvo, alvo - 15.0, alvo + 15.0);
            pausa.map_or(alvo, |p| f64::midpoint(p.inicio, p.fim))
        }
    };
    let ordem = |i: u32| match i {
        0 => 0,
        i if i == quantas - 1 => 1,
        i => i + 1,
    };
    (0..quantas).map(|i| Parte { ordem: ordem(i), inicio: emenda(i), fim: emenda(i + 1) }).collect()
}

fn transcrever(f: &Ferramentas, audio: &Path, parte: Parte, parar: &AtomicBool) -> Resultado<Vec<Trecho>> {
    let tentar = |placa_de_video: u8| {
        // Fila maior que a parte: o Whisper recebe tudo de uma vez e decide
        // sozinho onde emendar, sem cortar palavras.
        let filtro = format!(
            "asetnsamples=n=1600,whisper=model={MODELO}:language=pt:queue={}:use_gpu={placa_de_video}\
             :format=json:destination=-",
            2.0 * PARTE
        );
        let args = argumentos![
            "-f", "s16le", "-ar", AMOSTRAS_POR_SEGUNDO.to_string(), "-ac", "1",
            "-ss", parte.inicio.to_string(), "-t", (parte.fim - parte.inicio).to_string(),
            "-i", audio, "-af", filtro, "-f", "null", "-",
        ];
        let mut trechos = Vec::new();
        f.ffmpeg(args, parar, |linha| trechos.extend(ler_trecho(linha, parte.inicio)))?;
        Ok(trechos)
    };
    // Com driver de vídeo antigo a placa pode falhar; o processador dá conta.
    tentar(1).or_else(|e| if matches!(e, Erro::Cancelado) { Err(e) } else { tentar(0) })
}

fn ler_trecho(linha: &str, deslocamento: f64) -> Option<Trecho> {
    #[derive(Deserialize)]
    struct Linha {
        start: f64,
        end: f64,
        text: String,
    }
    let l: Linha = serde_json::from_str(linha).ok()?;
    let texto = l.text.trim().to_owned();
    let tempo = |ms: f64| deslocamento + ms / 1000.0;
    (!texto.is_empty()).then(|| Trecho { inicio: tempo(l.start), fim: tempo(l.end), texto })
}

/// O silêncio entre dois trechos vizinhos. O Whisper acerta quando uma frase
/// acaba, mas dá à seguinte esse mesmo tempo, mesmo que a fala só volte depois
/// da pausa. Por isso vale o silêncio que encosta nesse ponto.
fn pausa_entre(volume: &Volume, anterior: Option<&Trecho>, proximo: Option<&Trecho>) -> Option<Pausa> {
    let t = proximo.map(|t| t.inicio).or(anterior.map(|t| t.fim))?;
    let de = anterior.map_or(0.0, |a| a.inicio).max(t - 1.0);
    let ate = proximo.map_or(volume.duracao(), |p| p.fim).min(t + 1.2);
    volume.pausa_perto(t, de, ate)
}

/// Início do vídeo quando `trechos[i]` é a primeira frase que fica.
pub fn inicio_em(volume: &Volume, trechos: &[Trecho], i: usize) -> f64 {
    let anterior = i.checked_sub(1).map(|a| &trechos[a]);
    match pausa_entre(volume, anterior, Some(&trechos[i])) {
        Some(p) => (p.fim - 0.1).max(p.inicio),
        None => trechos[i].inicio,
    }
}

/// Fim do vídeo quando `trechos[i]` é a última frase que fica.
pub fn fim_em(volume: &Volume, trechos: &[Trecho], i: usize) -> f64 {
    match pausa_entre(volume, Some(&trechos[i]), trechos.get(i + 1)) {
        Some(p) => (p.inicio + 0.2).min(p.fim),
        None => trechos[i].fim,
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    use crate::{ffmpeg::testes::criar_video, volume::testes::com_fala};

    fn trecho(inicio: f64, fim: f64) -> Trecho {
        Trecho { inicio, fim, texto: "x".into() }
    }

    #[test]
    fn partes_cobrem_tudo_e_as_pontas_vem_primeiro() {
        let volume = com_fala(1250.0, &[(0.0, 252.0), (254.0, 1250.0)]);
        let mut partes = dividir(&volume);
        assert_eq!(partes.iter().map(|p| p.ordem).collect::<Vec<_>>(), [0, 2, 3, 4, 1]);
        assert_eq!(partes[0].fim, 253.0, "emenda no meio do silêncio");
        assert_eq!((partes[0].inicio, partes[4].fim), (0.0, 1250.0));
        assert!(partes.windows(2).all(|p| p[0].fim == p[1].inicio));

        partes = dividir(&com_fala(90.0, &[]));
        assert_eq!(partes, [Parte { ordem: 0, inicio: 0.0, fim: 90.0 }]);
    }

    #[test]
    fn som_que_comeca_depois_da_imagem_fica_no_tempo_do_video() {
        let pasta = tempfile::tempdir().unwrap();
        let n = Nucleo::de_teste(pasta.path());
        let video = pasta.path().join("2026-09-27 10-38-28.mkv");
        let args = argumentos![
            "-f", "lavfi", "-i", "color=size=320x180:rate=30:duration=4", "-itsoffset", "1.5",
            "-f", "lavfi", "-i", "sine=duration=2.5", "-c:v", "libx264", "-c:a", "aac", &video,
        ];
        let parar = AtomicBool::new(false);
        n.ferramentas.ffmpeg(args, &parar, |_| {}).unwrap();
        let id = n.banco.registrar(&video.to_string_lossy(), 1, "2026-09-27T10:38:28", "").unwrap();
        let audio = guardar_audio(&n, id, &parar).unwrap();
        let volume = preparar(&n, id, &audio).unwrap();
        assert!(!volume.tem_fala(0.0, 1.4) && volume.tem_fala(1.6, 1.8));
    }

    #[test]
    fn som_guardado_basta_depois_que_o_video_sai() {
        let pasta = tempfile::tempdir().unwrap();
        let n = Nucleo::de_teste(pasta.path());
        let video = pasta.path().join("2026-09-27 10-38-28.mkv");
        criar_video(&video, 12.0, "320x180");
        let id = n.banco.registrar(&video.to_string_lossy(), 1, "2026-09-27T10:38:28", "").unwrap();
        let parar = AtomicBool::new(false);
        let audio = guardar_audio(&n, id, &parar).unwrap();
        fs::remove_file(&video).unwrap();

        conferir_som(&n, id).unwrap();
        assert_eq!(guardar_audio(&n, id, &parar).unwrap(), audio);
        assert!((preparar(&n, id, &audio).unwrap().duracao() - 12.0).abs() < 0.1);
        assert!(n.banco.proxima_parte(id).unwrap().is_some());

        fs::remove_file(audio).unwrap();
        let erro = guardar_audio(&n, id, &parar).unwrap_err().to_string();
        assert!(erro.contains("nem o som dela"), "{erro}");
    }

    #[test]
    fn le_a_saida_do_whisper() {
        let linha = r#"{"start":42820,"end":47420,"text":" Vou convidar os irmãos.","language":"pt"}"#;
        let esperado = Trecho { inicio: 342.82, fim: 347.42, texto: "Vou convidar os irmãos.".into() };
        assert_eq!(ler_trecho(linha, 300.0), Some(esperado));
        assert_eq!(ler_trecho(r#"{"start":0,"end":100,"text":" "}"#, 0.0), None);
        assert_eq!(ler_trecho("[whisper] aviso", 0.0), None);
    }

    /// Volume e tempos medidos na gravação de 27/09/2026. Cortes feitos à mão
    /// pelo usuário: 45,98 s e 2373,81 s.
    #[test]
    fn cortes_caem_nas_pausas_como_na_edicao_manual() {
        let falas = [(0.0, 38.4), (41.1, 42.9), (43.3, 43.7), (45.4, 47.5), (47.8, 60.0)];
        let volume = com_fala(60.0, &falas);
        let trechos = [trecho(38.36, 42.82), trecho(42.82, 47.42), trecho(47.42, 50.62)];
        assert!((inicio_em(&volume, &trechos, 1) - 45.3).abs() < 0.01);

        let falas = [(0.0, 69.7), (71.3, 72.6), (73.3, 73.8), (76.5, 79.2), (80.1, 80.5)];
        let volume = com_fala(81.3, &falas);
        let trechos = [trecho(69.6, 72.6), trecho(72.6, 73.7), trecho(73.7, 77.2), trecho(77.2, 78.9)];
        assert!((fim_em(&volume, &trechos, 1) - 74.0).abs() < 0.01);
    }

    #[test]
    fn sem_pausa_vale_o_tempo_do_texto() {
        // A pausa dentro da segunda frase ("Irmãos... abram") não conta.
        let volume = com_fala(20.0, &[(0.0, 6.5), (8.0, 20.0)]);
        let trechos = [trecho(0.0, 5.0), trecho(5.0, 9.0)];
        assert_eq!(inicio_em(&volume, &trechos, 1), 5.0);
        assert_eq!(fim_em(&volume, &trechos, 0), 5.0);
    }
}
