//! Volume da gravação a cada 10 ms. Serve para desenhar a onda, dividir a
//! transcrição em silêncios e encaixar os cortes nas pausas da fala.

use std::io::{self, BufReader, Read};

/// Taxa do áudio extraído: mono, 16 bits, a que o Whisper usa.
pub const AMOSTRAS_POR_SEGUNDO: usize = 16_000;
const JANELA: usize = AMOSTRAS_POR_SEGUNDO / 100;
/// Som mais baixo que isto (-60 dBFS) mal se ouve: não é fala, nem num vídeo mudo.
const INAUDIVEL: u8 = 30;

pub struct Volume {
    /// Decibéis acima do silêncio digital, de 0 a 90.
    pub niveis: Vec<u8>,
    /// Abaixo deste nível não há fala.
    limiar: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pausa {
    pub inicio: f64,
    pub fim: f64,
}

impl Pausa {
    fn duracao(&self) -> f64 {
        self.fim - self.inicio
    }

    fn distancia(&self, t: f64) -> f64 {
        (self.inicio - t).max(t - self.fim).max(0.0)
    }
}

impl Volume {
    pub fn novo(niveis: Vec<u8>) -> Self {
        let mut ordenados = niveis.clone();
        ordenados.sort_unstable();
        let percentil = |p: usize| ordenados.get(ordenados.len() * p / 100).copied().unwrap_or(0);
        let (fundo, fala) = (percentil(10), percentil(90));
        // Com redução de ruído o fundo é zero, e a metade do caminho ficaria
        // baixa demais: respiração e estalos contariam como fala.
        let limiar = fundo.midpoint(fala).max(fala.saturating_sub(25)).max(INAUDIVEL);
        Self { niveis, limiar }
    }

    /// Mede um áudio mono de 16 bits, sem cabeçalho.
    pub fn medir(audio: impl Read) -> io::Result<Self> {
        let mut audio = BufReader::with_capacity(1 << 20, audio);
        let mut niveis = Vec::new();
        let mut janela = [0; JANELA * 2];
        loop {
            match audio.read_exact(&mut janela) {
                Ok(()) => {}
                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(Self::novo(niveis)),
                Err(e) => return Err(e),
            }
            let energia: f64 = janela
                .chunks_exact(2)
                .map(|b| f64::from(i16::from_le_bytes([b[0], b[1]])).powi(2))
                .sum();
            niveis.push((10.0 * (energia / JANELA as f64 + 1.0).log10()).round() as u8);
        }
    }

    pub fn duracao(&self) -> f64 {
        self.niveis.len() as f64 / 100.0
    }

    pub fn tem_fala(&self, de: f64, ate: f64) -> bool {
        self.niveis[self.indice(de)..self.indice(ate)].iter().any(|&n| n >= self.limiar)
    }

    fn indice(&self, t: f64) -> usize {
        ((t.max(0.0) * 100.0).round() as usize).min(self.niveis.len())
    }

    /// Silêncios de pelo menos um quarto de segundo.
    fn pausas(&self, de: f64, ate: f64) -> Vec<Pausa> {
        let mut pausas: Vec<(usize, usize)> = Vec::new();
        for i in self.indice(de)..self.indice(ate) {
            if self.niveis[i] < self.limiar {
                match pausas.last_mut() {
                    // Um estalo curto não interrompe a pausa.
                    Some((_, fim)) if i - *fim <= 8 => *fim = i + 1,
                    _ => pausas.push((i, i + 1)),
                }
            }
        }
        pausas.retain(|(inicio, fim)| fim - inicio >= 25);
        let segundos = |i| i as f64 / 100.0;
        pausas.into_iter().map(|(a, b)| Pausa { inicio: segundos(a), fim: segundos(b) }).collect()
    }

    /// A melhor pausa entre dois instantes: longa e perto de `t`.
    pub fn pausa_perto(&self, t: f64, de: f64, ate: f64) -> Option<Pausa> {
        let nota = |p: &Pausa| p.duracao().min(3.0) - 0.3 * p.distancia(t);
        // Procura com folga para não devolver uma pausa pela metade.
        self.pausas(de - 10.0, ate + 10.0)
            .into_iter()
            .filter(|p| p.fim > de && p.inicio < ate)
            .max_by(|a, b| nota(a).total_cmp(&nota(b)))
    }
}

#[cfg(test)]
pub mod testes {
    use super::*;

    /// Monta um volume com fala (65) nos intervalos dados e silêncio no resto.
    pub fn com_fala(duracao: f64, falas: &[(f64, f64)]) -> Volume {
        let fala = |i: usize| falas.iter().any(|&(a, b)| (a..b).contains(&(i as f64 / 100.0)));
        Volume::novo((0..(duracao * 100.0) as usize).map(|i| if fala(i) { 65 } else { 5 }).collect())
    }

    #[test]
    fn mede_silencio_e_volume_maximo() {
        let mut audio = vec![0u8; JANELA * 2];
        audio.extend((0..JANELA).flat_map(|_| i16::MAX.to_le_bytes()));
        audio.push(1); // sobra menor que uma janela
        assert_eq!(Volume::medir(&audio[..]).unwrap().niveis, [0, 90]);
    }

    #[test]
    fn prefere_a_pausa_longa_perto_do_ponto() {
        let volume = com_fala(20.0, &[(0.0, 5.0), (5.3, 7.0), (9.0, 14.0), (18.0, 20.0)]);
        let pausa = volume.pausa_perto(6.5, 4.0, 10.0).unwrap();
        assert_eq!(pausa, Pausa { inicio: 7.0, fim: 9.0 });
        assert!(volume.pausa_perto(2.0, 1.0, 4.0).is_none());
        assert!(volume.tem_fala(5.0, 5.4) && !volume.tem_fala(5.05, 5.25));
    }

    #[test]
    fn gravacao_muda_nao_tem_fala() {
        assert!(!Volume::novo(vec![0; 1000]).tem_fala(0.0, 10.0));
        assert!(!Volume::novo(vec![12; 1000]).tem_fala(0.0, 10.0));
    }

    #[test]
    fn estalo_curto_nao_divide_a_pausa() {
        let volume = com_fala(20.0, &[(0.0, 5.0), (6.0, 6.05), (7.0, 20.0)]);
        let pausa = volume.pausa_perto(5.5, 4.0, 8.0).unwrap();
        assert_eq!(pausa, Pausa { inicio: 5.0, fim: 7.0 });
    }

    #[test]
    fn acha_pausa_mesmo_com_ruido_de_fundo() {
        let niveis = (0..1000).map(|i| if (400..500).contains(&i) { 44 } else { 66 }).collect();
        let pausa = Volume::novo(niveis).pausa_perto(4.2, 3.0, 6.0).unwrap();
        assert_eq!(pausa, Pausa { inicio: 4.0, fim: 5.0 });
    }
}
