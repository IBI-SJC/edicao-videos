import type { Cores } from "../api";
import oswald from "./oswald.woff2";
import papelPng from "./papel.png";
import riscoPng from "./risco.png";

export interface Conteudo {
  titulo: string;
  /** Vazia quando a mensagem é avulsa. */
  sequencia: string;
  cores: Cores;
}

const LARGURA = 1280;
const ALTURA = 720;
/** Quanto do degradê cobre a textura de papel. */
const OPACIDADE = 0.65;
/** Uma linha maior que isto passa a palavra para a de baixo. */
const MAIOR_LINHA = 1250;

/**
 * Um bloco de texto, medido nas thumbnails que a igreja fazia no Canva. Os
 * espaços são proporcionais ao tamanho da letra; o centro é em pixels.
 */
interface Bloco {
  /** O número que aparece no Canva. */
  tamanho: number;
  entreLetras: number;
  entreLinhas: number;
  /** Altura do meio do bloco. */
  centro: number;
  /** Com mais linhas que isto, a letra diminui. */
  linhas: number;
}

const AVULSA: Bloco = { tamanho: 97, entreLetras: -0.0545, entreLinhas: 1, centro: 360, linhas: 3 };
const SEQUENCIA: Bloco = { tamanho: 60, entreLetras: -0.053, entreLinhas: 1, centro: 213, linhas: 1 };
const NA_SEQUENCIA: Bloco = { tamanho: 80, entreLetras: -0.058, entreLinhas: 1.1, centro: 437.5, linhas: 2 };
/** Do meio da linha até o pé das letras. */
const PE = 0.452;

/** A thumbnail pronta, em PNG, como endereço `data:`. */
export async function gerar(conteudo: Conteudo): Promise<string> {
  const tela = document.createElement("canvas");
  await desenhar(tela, conteudo);
  return tela.toDataURL("image/png");
}

export async function desenhar(tela: HTMLCanvasElement, { titulo, sequencia, cores }: Conteudo) {
  const [papel, risco] = await carregar();
  tela.width = LARGURA;
  tela.height = ALTURA;
  const c = tela.getContext("2d")!;

  c.drawImage(papel, 0, 0);
  const degrade = c.createLinearGradient(0, 0, LARGURA, 0);
  cores.forEach((cor, i) => degrade.addColorStop(i, cor));
  c.fillStyle = degrade;
  c.globalAlpha = OPACIDADE;
  c.fillRect(0, 0, LARGURA, ALTURA);
  c.globalAlpha = 1;
  c.drawImage(risco, 0, 0);

  c.fillStyle = "#fff";
  c.textAlign = "center";
  c.textRendering = "geometricPrecision";
  // O Canva não aproxima pares de letras como "AV".
  c.fontKerning = "none";
  if (sequencia) escrever(c, sequencia, SEQUENCIA);
  escrever(c, titulo.toLocaleUpperCase("pt-BR"), sequencia ? NA_SEQUENCIA : AVULSA);
}

/** Escreve o bloco no centro. A letra só diminui quando o texto não cabe. */
function escrever(c: CanvasRenderingContext2D, texto: string, bloco: Bloco) {
  for (let escala = 1; ; escala -= 0.04) {
    // O Canva conta o tamanho em pontos: 3 pontos são 4 pixels.
    const letra = ((bloco.tamanho * 4) / 3) * escala;
    const entreLetras = bloco.entreLetras * letra;
    c.font = `400 ${letra}px Oswald`;
    c.letterSpacing = `${entreLetras}px`;
    const cabe = (linha: string) => c.measureText(linha).width <= MAIOR_LINHA;
    const linhas = quebrar(texto, cabe);
    if (escala > 0.2 && (linhas.length > bloco.linhas || !linhas.every(cabe))) continue;

    linhas.forEach((linha, i) => {
      const meio = bloco.centro + (i - (linhas.length - 1) / 2) * bloco.entreLinhas * letra;
      // A largura conta também o espaço depois da última letra: tira metade.
      c.fillText(linha, LARGURA / 2 + entreLetras / 2, Math.round(meio + PE * letra));
    });
    return;
  }
}

/** Enche cada linha até a palavra seguinte não caber, como o Canva. */
export function quebrar(texto: string, cabe: (linha: string) => boolean): string[] {
  return texto.split("\n").flatMap((paragrafo) => {
    const linhas: string[] = [];
    for (const palavra of paragrafo.split(/\s+/).filter(Boolean)) {
      const junto = `${linhas.at(-1)} ${palavra}`;
      if (linhas.length > 0 && cabe(junto)) linhas[linhas.length - 1] = junto;
      else linhas.push(palavra);
    }
    return linhas;
  });
}

let carregados: Promise<HTMLImageElement[]> | undefined;

/** A fonte e as duas imagens, carregadas uma vez só. */
function carregar() {
  carregados ??= (async () => {
    const fonte = new FontFace("Oswald", `url("${oswald}")`, { weight: "200 700" });
    document.fonts.add(await fonte.load());
    return Promise.all(
      [papelPng, riscoPng].map(async (endereco) => {
        const imagem = new Image();
        imagem.src = endereco;
        await imagem.decode();
        return imagem;
      }),
    );
  })();
  return carregados;
}
