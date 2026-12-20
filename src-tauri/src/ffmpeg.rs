//! Chama o ffmpeg e o ffprobe que acompanham o app.

use std::{
    ffi::OsString,
    io::{BufRead, BufReader, Read},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{RecvTimeoutError, channel},
    },
    thread,
    time::Duration,
};

use serde::Deserialize;
use windows_sys::Win32::System::Threading::{BELOW_NORMAL_PRIORITY_CLASS, CREATE_NO_WINDOW};

use crate::{
    erro::{Erro, Resultado},
    sistema,
};

/// Pasta com `ffmpeg/` e `modelos/`: a do programa instalado, ou
/// `src-tauri/vendor` durante o desenvolvimento.
#[derive(Clone)]
pub struct Ferramentas(pub PathBuf);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Midia {
    /// `None` quando a gravação foi interrompida e o arquivo não traz a duração.
    pub duracao: Option<f64>,
    pub tem_video: bool,
    pub tem_audio: bool,
    /// Se o arquivo diz em que padrão de cor a imagem está.
    pub informa_cores: bool,
}

impl Ferramentas {
    /// O modelo de voz é aberto pelo nome, a partir desta pasta: o filtro do
    /// ffmpeg usa `:` como separador e não aceita `C:\` sem escape.
    pub fn modelos(&self) -> PathBuf {
        self.0.join("modelos")
    }

    /// Roda o ffmpeg e entrega cada linha que ele escreve na saída padrão.
    pub fn ffmpeg(
        &self,
        argumentos: impl IntoIterator<Item = OsString>,
        parar: &AtomicBool,
        ao_ler: impl FnMut(&str),
    ) -> Resultado<()> {
        let mut comando = Command::new(self.0.join("ffmpeg/ffmpeg.exe"));
        comando.args(["-hide_banner", "-nostdin", "-y", "-v", "error"]).args(argumentos);
        rodar(comando.current_dir(self.modelos()), parar, ao_ler)
    }

    pub fn sondar(&self, arquivo: &Path) -> Resultado<Midia> {
        #[derive(Deserialize)]
        struct Resposta {
            #[serde(default)]
            streams: Vec<Faixa>,
            #[serde(default)]
            format: Formato,
        }
        #[derive(Deserialize)]
        struct Faixa {
            codec_type: String,
            duration: Option<String>,
            color_space: Option<String>,
        }
        #[derive(Default, Deserialize)]
        struct Formato {
            duration: Option<String>,
        }

        let mut comando = Command::new(self.0.join("ffmpeg/ffprobe.exe"));
        comando
            .args(["-v", "error", "-of", "json"])
            .args(["-show_entries", "format=duration:stream=codec_type,duration,color_space"])
            .arg(arquivo);
        let mut json = String::new();
        rodar(&mut comando, &AtomicBool::new(false), |linha| json.push_str(linha))?;
        let r: Resposta = serde_json::from_str(&json)?;
        let faixa = |tipo| r.streams.iter().find(|f| f.codec_type == tipo);
        // O crossfade depende de onde a imagem acaba; o som pode ir além dela.
        let imagem = faixa("video").and_then(|f| f.duration.clone());
        Ok(Midia {
            duracao: imagem.or(r.format.duration).and_then(|d| d.parse().ok()),
            tem_video: faixa("video").is_some(),
            tem_audio: faixa("audio").is_some(),
            informa_cores: faixa("video").is_some_and(|f| f.color_space.is_some()),
        })
    }
}

/// Roda sem abrir janela e em prioridade baixa, para não travar o computador.
fn rodar(comando: &mut Command, parar: &AtomicBool, mut ao_ler: impl FnMut(&str)) -> Resultado<()> {
    let mut filho = comando
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS)
        .spawn()
        .map_err(|e| {
            let programa = comando.get_program().to_string_lossy();
            Erro::aviso(format!("Não consegui abrir {programa}: {e}. Reinstale o aplicativo."))
        })?;
    sistema::amarrar_ao_app(&filho);

    let mut stderr = filho.stderr.take().expect("stderr foi pedido");
    let erros = thread::spawn(move || {
        let mut tudo = Vec::new();
        let _ = stderr.read_to_end(&mut tudo);
        String::from_utf8_lossy(&tudo).into_owned()
    });
    let stdout = BufReader::new(filho.stdout.take().expect("stdout foi pedido"));
    let (envia, recebe) = channel();
    thread::spawn(move || {
        for linha in stdout.split(b'\n').map_while(Result::ok) {
            if envia.send(linha).is_err() {
                break;
            }
        }
    });

    loop {
        if parar.load(Relaxed) {
            filho.kill()?;
            filho.wait()?;
            return Err(Erro::Cancelado);
        }
        match recebe.recv_timeout(Duration::from_millis(200)) {
            Ok(linha) => ao_ler(String::from_utf8_lossy(&linha).trim_end()),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }

    if filho.wait()?.success() {
        return Ok(());
    }
    let erros = erros.join().unwrap_or_default();
    let linhas: Vec<_> = erros.lines().filter(|l| !l.trim().is_empty()).collect();
    let fim = linhas[linhas.len().saturating_sub(3)..].join("\n");
    Err(Erro::aviso(format!("O ffmpeg parou com erro:\n{fim}")))
}

/// Monta argumentos misturando textos e caminhos.
#[macro_export]
macro_rules! argumentos {
    ($($a:expr),* $(,)?) => {
        [$(::std::ffi::OsString::from($a)),*]
    };
}

#[cfg(test)]
pub mod testes {
    use std::time::Instant;

    use super::*;

    pub fn ferramentas() -> Ferramentas {
        Ferramentas(Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor"))
    }

    /// Cria um vídeo curto com barras de teste e um tom.
    pub fn criar_video(destino: &Path, segundos: f64, tamanho: &str) {
        let imagem = format!("testsrc=size={tamanho}:rate=30:duration={segundos}");
        let som = format!("sine=frequency=440:sample_rate=48000:duration={segundos}");
        criar_video_com(destino, &imagem, &som);
    }

    /// Cria um vídeo com a imagem e o som descritos em filtros do ffmpeg.
    pub fn criar_video_com(destino: &Path, imagem: &str, som: &str) {
        let args = argumentos![
            "-f", "lavfi", "-i", imagem, "-f", "lavfi", "-i", som, "-c:v", "libx264",
            "-preset", "ultrafast", "-pix_fmt", "yuv420p", "-c:a", "aac", destino,
        ];
        ferramentas().ffmpeg(args, &AtomicBool::new(false), |_| {}).unwrap();
    }

    #[test]
    fn sonda_duracao_e_faixas() {
        let pasta = tempfile::tempdir().unwrap();
        let video = pasta.path().join("gravação.mkv");
        criar_video(&video, 2.0, "320x180");
        let midia = ferramentas().sondar(&video).unwrap();
        assert!((midia.duracao.unwrap() - 2.0).abs() < 0.1, "{midia:?}");
        assert!(midia.tem_video && midia.tem_audio);
    }

    #[test]
    fn erro_do_ffmpeg_chega_com_a_explicacao() {
        let erro = ferramentas().sondar(Path::new("nao-existe.mkv")).unwrap_err().to_string();
        assert!(erro.contains("No such file"), "{erro}");
    }

    #[test]
    fn cancelar_interrompe_na_hora() {
        let parar = AtomicBool::new(false);
        let inicio = Instant::now();
        let args = argumentos!["-re", "-f", "lavfi", "-i", "anullsrc", "-t", "30", "-f", "null", "-"];
        thread::scope(|s| {
            s.spawn(|| {
                thread::sleep(Duration::from_millis(300));
                parar.store(true, Relaxed);
            });
            let erro = ferramentas().ffmpeg(args, &parar, |_| {}).unwrap_err();
            assert!(matches!(erro, Erro::Cancelado));
        });
        assert!(inicio.elapsed() < Duration::from_secs(5));
    }
}
