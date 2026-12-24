//! Monta o vídeo final: vinheta de abertura, mensagem e vinheta de fechamento,
//! com crossfade entre elas.

use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    sync::{OnceLock, atomic::AtomicBool},
    thread,
};

use chrono::NaiveDateTime;

use crate::{
    argumentos,
    banco::{Banco, Config, Gravacao, Tipo},
    erro::{Erro, Resultado},
    ffmpeg::{Ferramentas, Midia},
    nomes,
    nucleo::{Fim, Nucleo},
    sistema, transcricao,
};

/// Um trecho menor que isto só pode ser corte errado.
const MENOR_MENSAGEM: f64 = 10.0;
/// Quadros por segundo do vídeo final.
const QUADROS: f64 = 30.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Codificador {
    Intel,
    Nvidia,
    Amd,
    Processador,
}

impl Codificador {
    fn opcoes(self) -> &'static [&'static str] {
        match self {
            Self::Intel => &["h264_qsv", "-preset", "medium", "-global_quality", "22"],
            Self::Nvidia => &["h264_nvenc", "-preset", "p5", "-rc", "vbr", "-cq", "22", "-b:v", "0"],
            Self::Amd => &["h264_amf", "-quality", "quality", "-rc", "cqp", "-qp_i", "22", "-qp_p", "22"],
            Self::Processador => &["libx264", "-preset", "veryfast", "-crf", "20"],
        }
    }

    /// O primeiro que funciona de verdade neste computador.
    fn escolher(f: &Ferramentas) -> Self {
        static ESCOLHIDO: OnceLock<Codificador> = OnceLock::new();
        *ESCOLHIDO.get_or_init(|| {
            let funciona = |c: &Self| {
                let mut args = argumentos![
                    "-f", "lavfi", "-i", "color=black:s=1920x1080:r=30:d=0.3", "-pix_fmt", "nv12", "-c:v",
                ]
                .to_vec();
                args.extend(c.opcoes().iter().map(OsString::from));
                args.extend(argumentos!["-f", "null", "-"]);
                f.ffmpeg(args, &AtomicBool::new(false), |_| {}).is_ok()
            };
            let placas = [Self::Intel, Self::Nvidia, Self::Amd];
            placas.into_iter().find(funciona).unwrap_or(Self::Processador)
        })
    }
}

/// O que entra no vídeo final. O início é o instante em que o crossfade da
/// abertura termina, e o fim, aquele em que o do fechamento começa.
#[derive(Debug)]
pub struct Plano {
    abertura: PathBuf,
    gravacao: PathBuf,
    fechamento: PathBuf,
    duracao_abertura: f64,
    duracao_fechamento: f64,
    /// Padrão de cor de cada parte, na ordem em que entram.
    cores: [&'static str; 3],
    /// Trecho usado da gravação, já com a sobra dos crossfades.
    de: f64,
    ate: f64,
    transicao: f64,
}

impl Plano {
    /// Confere tudo o que a renderização precisa, para avisar antes de começar.
    pub fn novo(f: &Ferramentas, g: &Gravacao, config: &Config) -> Resultado<Self> {
        let (Some(inicio), Some(fim)) = (g.inicio, g.fim) else {
            return Err(Erro::aviso("Escolha o início e o fim do vídeo."));
        };
        if fim - inicio < MENOR_MENSAGEM {
            return Err(Erro::aviso("O fim precisa vir depois do início. Confira os cortes."));
        }
        if g.culto.trim().is_empty() || g.pregador.is_empty() {
            return Err(Erro::aviso("Escolha o culto e o pregador: eles vão no nome do arquivo."));
        }
        if g.fazendo(Tipo::Envio) {
            return Err(Erro::aviso(
                "Este vídeo está sendo enviado ao YouTube. Cancele o envio antes de renderizar de novo.",
            ));
        }
        if !Path::new(&g.arquivo).exists() {
            return Err(Erro::aviso("A gravação bruta não está mais no computador."));
        }
        // Ela é apagada no fim, e levaria junto o que ainda falta gravar.
        if sistema::em_gravacao(Path::new(&g.arquivo)) {
            return Err(Erro::aviso("Esta gravação ainda está sendo feita. Espere ela terminar."));
        }
        // Todos ao mesmo tempo: a pessoa está esperando o botão responder.
        let arquivos = [&config.vinheta_abertura, &g.arquivo, &config.vinheta_fechamento];
        let midias = thread::scope(|s| {
            let sondagens = arquivos.map(|a| s.spawn(|| f.sondar(Path::new(a)).ok()));
            sondagens.map(|s| s.join().ok().flatten())
        });
        let vinheta = |i: usize, qual: &str| {
            let midia = midias[i].filter(|m| m.tem_video && m.tem_audio);
            let duracao = midia.and_then(|m| m.duracao).filter(|d| *d > 2.0 * config.transicao);
            duracao.map(em_quadros).ok_or_else(|| {
                Erro::aviso(format!(
                    "Não consegui usar a vinheta de {qual} ({}). Escolha um vídeo com som em Ajustes.",
                    arquivos[i]
                ))
            })
        };
        let de = (inicio - config.transicao).max(0.0);
        let ate = (fim + config.transicao).min(g.duracao.unwrap_or(f64::MAX));
        Ok(Self {
            duracao_abertura: vinheta(0, "abertura")?,
            duracao_fechamento: vinheta(2, "fechamento")?,
            cores: midias.map(cores),
            abertura: (&config.vinheta_abertura).into(),
            gravacao: (&g.arquivo).into(),
            fechamento: (&config.vinheta_fechamento).into(),
            de,
            ate: de + em_quadros(ate - de),
            transicao: config.transicao,
        })
    }

    fn duracao_final(&self) -> f64 {
        self.duracao_abertura + (self.ate - self.de) + self.duracao_fechamento - 2.0 * self.transicao
    }

    /// Conta com a mesma taxa de bits da gravação bruta, que sempre sobra.
    fn espaco_necessario(&self, tamanho_bruto: u64, duracao_bruta: f64) -> u64 {
        (tamanho_bruto as f64 / duracao_bruta * self.duracao_final()) as u64
    }

    fn argumentos(&self, codificador: Codificador, destino: &Path) -> Vec<OsString> {
        let t = self.transicao;
        let mensagem = self.ate - self.de;
        let fim_abertura = self.duracao_abertura - t;
        let fim_mensagem = fim_abertura + mensagem - t;
        let [video0, video1, video2] = self.cores.map(|cores| {
            format!(
                "fps={QUADROS}:start_time=0,scale=1920:1080:force_original_aspect_ratio=decrease\
                 :flags=bicubic:in_color_matrix={cores}:out_color_matrix=bt709:out_range=tv,\
                 pad=1920:1080:(ow-iw)/2:(oh-ih)/2,format=yuv420p,setsar=1,settb=AVTB,\
                 setparams=color_primaries=bt709:color_trc=bt709"
            )
        });
        // O acrossfade emenda o som sem olhar o relógio: se o de uma parte for
        // mais curto que a imagem, tudo o que vem depois sai fora de sincronia.
        let audio = |duracao: f64| {
            format!(
                "aresample=48000:async=1:first_pts=0,aformat=sample_fmts=fltp:channel_layouts=stereo,\
                 apad=whole_dur={duracao},atrim=end={duracao}"
            )
        };
        let (audio0, audio1) = (audio(self.duracao_abertura), audio(mensagem));
        let audio2 = audio(self.duracao_fechamento);
        // No áudio, a curva `exp` da mensagem abafa o que foi dito logo antes
        // do início e logo depois do fim.
        let filtro = format!(
            "[0:v]{video0}[v0];[1:v]{video1}[v1];[2:v]{video2}[v2];\
             [v0][v1]xfade=duration={t}:offset={fim_abertura}[vx];\
             [vx][v2]xfade=duration={t}:offset={fim_mensagem}[v];\
             [0:a]{audio0}[a0];[1:a]{audio1}[a1];[2:a]{audio2}[a2];\
             [a0][a1]acrossfade=d={t}:c1=tri:c2=exp[ax];\
             [ax][a2]acrossfade=d={t}:c1=exp:c2=tri[a]"
        );
        let mut args = argumentos![
            "-i", &self.abertura,
            "-ss", self.de.to_string(), "-t", mensagem.to_string(), "-i", &self.gravacao,
            "-i", &self.fechamento,
            "-filter_complex", filtro, "-map", "[v]", "-map", "[a]", "-c:v",
        ]
        .to_vec();
        args.extend(codificador.opcoes().iter().map(OsString::from));
        args.extend(argumentos![
            "-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart",
            "-progress", "pipe:1", "-f", "mp4", destino,
        ]);
        args
    }
}

/// Quando o arquivo não informa o padrão de cor, o ffmpeg supõe o de vídeos
/// antigos e muda os tons. Os tocadores e o YouTube supõem bt709.
fn cores(midia: Option<Midia>) -> &'static str {
    if midia.is_some_and(|m| m.informa_cores) { "auto" } else { "bt709" }
}

/// Arredonda para baixo até um quadro inteiro, onde som e imagem se emendam juntos.
fn em_quadros(t: f64) -> f64 {
    (t * QUADROS + 1e-6).floor() / QUADROS
}

pub fn executar(n: &Nucleo, id: i64, parar: &AtomicBool) -> Resultado<Fim> {
    let g = n.banco.gravacao(id)?;
    let config = n.banco.config()?;
    let plano = Plano::novo(&n.ferramentas, &g, &config)?;
    let pasta = PathBuf::from(&config.pasta_finais);
    fs::create_dir_all(&pasta)?;
    if !g.transcrita {
        // A gravação bruta sai do computador no fim. O som fica, para transcrever.
        transcricao::guardar_audio(n, id, parar)?;
    }
    conferir_espaco(&plano, &g, &pasta)?;

    let mut destino = escolher_nome(&n.banco, &pasta, &g)?;
    let parcial = destino.with_extension("parcial");
    let total = plano.duracao_final();
    let args = plano.argumentos(Codificador::escolher(&n.ferramentas), &parcial);
    let resultado = n.ferramentas.ffmpeg(args, parar, |linha| {
        if let Some(Ok(us)) = linha.strip_prefix("out_time_us=").map(str::parse::<f64>) {
            n.progresso(id, Tipo::Render, (us / 1e6 / total).clamp(0.0, 1.0));
        }
    });
    // Daqui a pouco este é o único vídeo da mensagem.
    let conferido = resultado.and_then(|()| {
        let pronto = n.ferramentas.sondar(&parcial)?;
        if !pronto.tem_video || !pronto.tem_audio {
            return Err(Erro::aviso("O vídeo final saiu sem imagem ou sem som. Tente renderizar de novo."));
        }
        match pronto.duracao {
            Some(d) if (d - total).abs() < 1.0 => Ok(sistema::garantir_no_disco(&parcial)?),
            d => Err(Erro::aviso(format!(
                "O vídeo final saiu com {:.0} s em vez de {total:.0} s. Tente renderizar de novo.",
                d.unwrap_or_default()
            ))),
        }
    });
    if let Err(e) = conferido {
        let _ = fs::remove_file(&parcial);
        return Err(e);
    }
    let anterior = g.arquivo_final.clone();
    if fs::rename(&parcial, &destino).is_err() {
        // A versão anterior deve estar aberta em outro programa.
        destino = escolher_nome(&n.banco, &pasta, &Gravacao { arquivo_final: None, ..g })?;
        fs::rename(&parcial, &destino)?;
    }
    let anterior = anterior.filter(|a| !mesmo_arquivo(Path::new(a), &destino));
    n.banco.concluir_render(id, &destino.to_string_lossy(), anterior.as_deref())?;
    Ok(Fim::Concluida)
}

/// O mesmo arquivo pode estar escrito de dois jeitos, com maiúsculas trocadas.
fn mesmo_arquivo(a: &Path, b: &Path) -> bool {
    a == b || fs::canonicalize(a).is_ok_and(|a| fs::canonicalize(b).is_ok_and(|b| a == b))
}

fn conferir_espaco(plano: &Plano, g: &Gravacao, pasta: &Path) -> Resultado<()> {
    let bruto = fs::metadata(&g.arquivo)?.len();
    let precisa = plano.espaco_necessario(bruto, g.duracao.unwrap_or(plano.ate));
    let livre = sistema::espaco_livre(pasta)?;
    if livre < precisa {
        let gb = |bytes: u64| bytes as f64 / 1e9;
        return Err(Erro::aviso(format!(
            "Falta espaço no disco: o vídeo pode precisar de {:.1} GB e há {:.1} GB livres.",
            gb(precisa),
            gb(livre)
        )));
    }
    Ok(())
}

/// Nome no padrão da pasta. Não passa por cima do vídeo de outra gravação,
/// mas substitui o desta, quando ela é renderizada de novo.
fn escolher_nome(banco: &Banco, pasta: &Path, g: &Gravacao) -> Resultado<PathBuf> {
    let data: NaiveDateTime = g.gravada_em.parse().map_err(|_| Erro::aviso("Data inválida."))?;
    let nome = nomes::arquivo_final(data, &g.culto, &g.pregador);
    let anterior = g.arquivo_final.as_deref().map(Path::new);
    let numerados = (2..).map(|i| format!("{nome} ({i}).mp4"));
    for nome in std::iter::once(format!("{nome}.mp4")).chain(numerados) {
        let caminho = pasta.join(nome);
        let livre = !caminho.exists() && !banco.ocupado(&caminho.to_string_lossy(), g.id)?;
        if livre || Some(caminho.as_path()) == anterior {
            return Ok(caminho);
        }
    }
    unreachable!("sempre há um número livre")
}

#[cfg(test)]
pub mod testes {
    use std::{fs::OpenOptions, os::windows::fs::OpenOptionsExt, sync::Arc};

    use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;

    use super::*;
    use crate::{
        ffmpeg::testes::{criar_video, criar_video_com, ferramentas},
        limpeza,
        volume::Volume,
    };

    /// Uma gravação de 20 s com tudo escolhido, e os finais em `Youtube`.
    pub fn pronta_para_renderizar(pasta: &Path) -> (Arc<Nucleo>, i64) {
        let n = Nucleo::de_teste(pasta);
        let video = |nome: &str, segundos| {
            criar_video(&pasta.join(nome), segundos, "320x180");
            pasta.join(nome).to_string_lossy().into_owned()
        };
        let config = Config {
            pasta_gravacoes: pasta.to_string_lossy().into(),
            pasta_finais: pasta.join("Youtube").to_string_lossy().into(),
            vinheta_abertura: video("abertura.mp4", 3.0),
            vinheta_fechamento: video("fechamento.mp4", 4.0),
            ..Config::default()
        };
        n.banco.salvar_config(&config).unwrap();
        let bruto = video("2026-09-27 10-38-28.mkv", 20.0);
        let id = n.banco.registrar(&bruto, 1, "2026-09-27T10:38:28", "Matutino").unwrap();
        n.banco.gravar(id, "pregador", "Ir. Victor Ferro").unwrap();
        for (coluna, valor) in [("duracao", 20.0), ("inicio", 4.0), ("fim", 15.0)] {
            n.banco.gravar(id, coluna, valor).unwrap();
        }
        (n, id)
    }

    fn plano() -> Plano {
        Plano {
            abertura: "a.mp4".into(),
            gravacao: "g.mkv".into(),
            fechamento: "f.mp4".into(),
            duracao_abertura: 8.42,
            duracao_fechamento: 17.33,
            cores: ["bt709", "auto", "bt709"],
            de: 44.5,
            ate: 2374.5,
            transicao: 1.0,
        }
    }

    #[test]
    fn crossfades_caem_no_lugar_certo() {
        let args = plano().argumentos(Codificador::Processador, Path::new("s.mp4"));
        let filtro = args.iter().map(|a| a.to_string_lossy()).find(|a| a.contains("xfade")).unwrap();
        assert!(filtro.contains("duration=1:offset=7.42[vx]"), "{filtro}");
        assert!(filtro.contains("duration=1:offset=2336.42[v]"), "{filtro}");
        assert!((plano().duracao_final() - 2353.75).abs() < 0.001);
    }

    #[test]
    fn nao_passa_por_cima_do_video_de_outra_gravacao() {
        let pasta = tempfile::tempdir().unwrap();
        let banco = Banco::de_teste();
        let id = banco.gravacao_de_teste();
        banco.gravar(id, "pregador", "Ir. Victor Ferro").unwrap();
        let nome = |g: &Gravacao| {
            escolher_nome(&banco, pasta.path(), g).unwrap().file_name().unwrap().to_owned()
        };
        let mut g = banco.gravacao(id).unwrap();
        assert_eq!(nome(&g), "2026-09-27 - Matutino - Ir. Victor Ferro.mp4");

        let existente = pasta.path().join("2026-09-27 - Matutino - Ir. Victor Ferro.mp4");
        fs::write(&existente, "x").unwrap();
        assert_eq!(nome(&g), "2026-09-27 - Matutino - Ir. Victor Ferro (2).mp4");
        g.arquivo_final = Some(existente.to_string_lossy().into());
        assert_eq!(nome(&g), "2026-09-27 - Matutino - Ir. Victor Ferro.mp4");

        // Livre na pasta, mas ainda é o nome de um vídeo que vai ser apagado.
        banco.gravar(id, "arquivo_final", existente.to_string_lossy()).unwrap();
        banco.concluir_video(id, "abc123").unwrap();
        fs::remove_file(existente).unwrap();
        let g = banco.gravacao(id).unwrap();
        assert_eq!(nome(&g), "2026-09-27 - Matutino - Ir. Victor Ferro (2).mp4");
    }

    #[test]
    fn so_o_video_conferido_dispensa_a_gravacao_bruta() {
        let pasta = tempfile::tempdir().unwrap();
        let (n, id) = pronta_para_renderizar(pasta.path());
        let bruto = pasta.path().join("2026-09-27 10-38-28.mkv");
        n.banco.gravar(id, "transcrita", true).unwrap();
        let cancelar = executar(&n, id, &AtomicBool::new(true));
        assert!(matches!(cancelar, Err(Erro::Cancelado)));
        limpeza::apagar_sobras(&n).unwrap();
        assert!(bruto.exists() && n.banco.gravacao(id).unwrap().arquivo_final.is_none());

        // O OBS ainda grava: apagar no fim levaria o que falta.
        let gravando = OpenOptions::new().append(true).open(&bruto).unwrap();
        let erro = executar(&n, id, &AtomicBool::new(false)).err().unwrap().to_string();
        assert!(erro.contains("ainda está sendo feita"), "{erro}");
        drop(gravando);

        executar(&n, id, &AtomicBool::new(false)).unwrap();
        limpeza::apagar_sobras(&n).unwrap();
        assert!(!bruto.exists());
        let g = n.banco.gravacao(id).unwrap();
        assert!(ferramentas().sondar(Path::new(&g.arquivo_final.unwrap())).unwrap().tem_audio);
        let erro = executar(&n, id, &AtomicBool::new(false)).err().unwrap().to_string();
        assert!(erro.contains("não está mais no computador"), "{erro}");
    }

    #[test]
    fn renderiza_e_recusa_o_que_nao_da_para_renderizar() {
        let pasta = tempfile::tempdir().unwrap();
        let video = |nome: &str, segundos, tamanho| {
            let caminho = pasta.path().join(nome);
            criar_video(&caminho, segundos, tamanho);
            caminho.to_string_lossy().into_owned()
        };
        let n = Nucleo::de_teste(pasta.path());
        let gravacao = video("2026-09-27 10-38-28.mkv", 20.0, "320x240");
        let id = n.banco.registrar(&gravacao, 1, "2026-09-27T10:38:28", "Matutino").unwrap();
        n.banco.gravar(id, "transcrita", true).unwrap();
        let mut config = Config {
            pasta_finais: pasta.path().join("Youtube").to_string_lossy().into(),
            vinheta_abertura: video("abertura.mp4", 3.0, "640x360"),
            ..Config::default()
        };
        n.banco.salvar_config(&config).unwrap();
        let rodar = || executar(&n, id, &AtomicBool::new(false)).map(|_| ());
        let conferir = |esperado: &str| {
            let erro = rodar().unwrap_err().to_string();
            assert!(erro.contains(esperado), "{erro}");
        };
        conferir("início e o fim");
        for (coluna, valor) in [("duracao", 20.0), ("inicio", 4.0), ("fim", 5.0)] {
            n.banco.gravar(id, coluna, valor).unwrap();
        }
        conferir("depois do início");
        n.banco.gravar(id, "fim", 15.0).unwrap();
        conferir("pregador");
        n.banco.gravar(id, "pregador", "Ir. Victor Ferro").unwrap();
        conferir("vinheta de fechamento");

        config.vinheta_fechamento = video("fechamento.mp4", 4.0, "640x360");
        n.banco.salvar_config(&config).unwrap();
        rodar().unwrap();
        let pronto = n.banco.gravacao(id).unwrap().arquivo_final.unwrap();
        assert!(pronto.ends_with(r"Youtube\2026-09-27 - Matutino - Ir. Victor Ferro.mp4"));
        // 3 de abertura + 13 de mensagem + 4 de fechamento - 2 de crossfade.
        let duracao = ferramentas().sondar(Path::new(&pronto)).unwrap().duracao.unwrap();
        assert!((duracao - 18.0).abs() < 0.2, "{duracao}");
        assert_eq!(fs::read_dir(pasta.path().join("Youtube")).unwrap().count(), 1);

        n.banco.enfileirar(id, Tipo::Envio).unwrap();
        conferir("Cancele o envio");
        let envio = n.banco.pegar_tarefa(&[Tipo::Envio]).unwrap().unwrap();
        n.banco.falhar_tarefa(envio.id, "o aviso é da versão antiga").unwrap();

        // Um player com o vídeo aberto não deixa trocar o arquivo.
        let assistindo = OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(&pronto);
        rodar().unwrap();
        let outro = n.banco.gravacao(id).unwrap().arquivo_final.unwrap();
        assert!(outro.ends_with(r"Youtube\2026-09-27 - Matutino - Ir. Victor Ferro (2).mp4"), "{outro}");
        assert!(n.banco.gravacao(id).unwrap().tarefas.is_empty());
        let quantos = || fs::read_dir(pasta.path().join("Youtube")).unwrap().count();
        limpeza::apagar_sobras(&n).unwrap();
        assert_eq!(quantos(), 2);
        // Fechado o player, a versão antiga também sai.
        drop(assistindo.unwrap());
        limpeza::apagar_sobras(&n).unwrap();
        assert!(quantos() == 1 && Path::new(&outro).exists());
    }

    #[test]
    fn som_e_imagem_continuam_juntos_e_as_cores_nao_mudam() {
        let pasta = tempfile::tempdir().unwrap();
        let arquivo = |nome: &str| pasta.path().join(nome);
        // Como as vinhetas da igreja: o som acaba antes da imagem, e o arquivo
        // não informa o padrão de cor.
        let tom = "sine=frequency=440:sample_rate=48000";
        let verde = "color=0x00FF00:size=320x180:rate=30:duration=3.11";
        criar_video_com(&arquivo("a.mp4"), verde, &format!("{tom}:duration=2.7"));
        assert!(!ferramentas().sondar(&arquivo("a.mp4")).unwrap().informa_cores);
        criar_video(&arquivo("f.mp4"), 3.0, "320x180");
        // Aos 8 s da gravação, um clarão e um tom no mesmo instante.
        criar_video_com(
            &arquivo("g.mkv"),
            "color=black:size=320x180:rate=60:duration=14,drawbox=color=white:t=fill:enable='gte(t,8)'",
            &format!("{tom}:duration=14,volume=0:enable='lt(t,8)'"),
        );
        let n = Nucleo::de_teste(pasta.path());
        let g = arquivo("g.mkv").to_string_lossy().into_owned();
        let id = n.banco.registrar(&g, 1, "2026-09-27T10:38:28", "Matutino").unwrap();
        n.banco.gravar(id, "pregador", "Ir. Victor Ferro").unwrap();
        for (coluna, valor) in [("duracao", 14.0), ("inicio", 2.23), ("fim", 12.7)] {
            n.banco.gravar(id, coluna, valor).unwrap();
        }
        let texto = |nome: &str| arquivo(nome).to_string_lossy().into_owned();
        let config = Config {
            pasta_finais: texto("prontos"),
            vinheta_abertura: texto("a.mp4"),
            vinheta_fechamento: texto("f.mp4"),
            ..Config::default()
        };
        n.banco.salvar_config(&config).unwrap();
        executar(&n, id, &AtomicBool::new(false)).unwrap();

        let pronto = n.banco.gravacao(id).unwrap().arquivo_final.unwrap();
        // O brilho no centro de cada quadro, sem conversão, e o volume do som.
        let medir = |video: PathBuf| {
            let args = argumentos![
                "-i", video,
                "-map", "0:v", "-vf", "crop=2:2,extractplanes=y", "-f", "rawvideo", arquivo("imagem"),
                "-map", "0:a", "-ac", "1", "-ar", "16000", "-f", "s16le", arquivo("som"),
            ];
            n.ferramentas.ffmpeg(args, &AtomicBool::new(false), |_| {}).unwrap();
            let som = Volume::medir(fs::File::open(arquivo("som")).unwrap()).unwrap();
            (fs::read(arquivo("imagem")).unwrap().into_iter().step_by(4).collect::<Vec<_>>(), som)
        };
        let (vinheta, _) = medir(arquivo("a.mp4"));
        let (imagem, som) = medir(pronto.into());
        assert!(vinheta[30].abs_diff(imagem[30]) <= 2, "{} virou {}", vinheta[30], imagem[30]);

        let clarao = imagem.iter().skip(150).position(|&brilho| brilho > 128);
        let tom = som.niveis.iter().skip(500).position(|&nivel| nivel > 50);
        let (clarao, tom) = (5.0 + clarao.unwrap() as f64 / 30.0, 5.0 + tom.unwrap() as f64 / 100.0);
        // A abertura dura 3,1 s em quadros inteiros e some por completo no início.
        assert!((clarao - (3.1 + 8.0 - 2.23)).abs() < 0.03, "clarão aos {clarao} s");
        assert!((tom - clarao).abs() < 0.03, "clarão aos {clarao} s, tom aos {tom} s");
    }
}
