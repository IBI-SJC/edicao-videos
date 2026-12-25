// As regras de nome do Prosa, iguais às de src-tauri/src/nomes.rs e ia.rs, e a
// escolha dos vídeos do canal que ainda não passaram por elas.

/** Limite do YouTube, contando a sequência e o pregador. */
const LIMITE_TITULO = 100;
/** Os cultos com dia certo (0 é domingo). Os outros, como o de Natal, caem em qualquer um. */
const DIA_DO_CULTO = { matutino: 0, evangelístico: 0, oração: 3 };

const formato = (partes) => new Intl.DateTimeFormat("pt-BR", { ...partes, timeZone: "UTC" });
const POR_EXTENSO = formato({ day: "2-digit", month: "long", year: "numeric" });
const NUMEROS = formato({ day: "2-digit", month: "2-digit", year: "numeric" });
const SEMANA = formato({ weekday: "long" });

/** Problema que vale para todos os vídeos: não adianta seguir para o próximo. */
export class Parada extends Error {}

/** O JavaScript lê 30 de fevereiro como 2 de março: confere se a data volta igual. */
const dataExiste = (data) =>
  /^\d{4}-\d\d-\d\d$/.test(data) &&
  !Number.isNaN(Date.parse(data)) &&
  new Date(data).toISOString().startsWith(data);

/** O nome que o arquivo tinha: `2026-08-02 - Matutino - Ir. Daniel Moura`. */
export function lerNome(nome) {
  const [, data, culto, pregador] =
    /^(\d{4}-\d\d-\d\d) - (.+?) - ((?:Ir|Pr)\. .+)$/.exec(nome) ?? [];
  return dataExiste(data) ? { data, culto, pregador } : null;
}

/** `Culto de oração. 09 de dezembro de 2026.` */
export function descricao(data, culto) {
  const dia = POR_EXTENSO.format(new Date(data));
  // Quem escreve "Culto de Natal" não quer "Culto Culto de Natal".
  const nome = culto.trim().replace(/^culto\s+/i, "");
  if (!nome) return dia;
  const minusculo = nome.toLowerCase();
  if (minusculo === "oração") return `Culto de oração. ${dia}.`;
  return `Culto ${minusculo in DIA_DO_CULTO ? minusculo : nome}. ${dia}.`;
}

/** `O objetivo da fé - Distorções da Fé - Ir. Gabriel Augusto` */
export const tituloCompleto = ({ titulo, sequencia, pregador }) =>
  [titulo, sequencia, pregador]
    .map((parte) => parte.trim())
    .filter(Boolean)
    .join(" - ");

/** Quantos caracteres sobram para a parte editável do título. */
export const espacoDoTitulo = ({ sequencia, pregador }) =>
  LIMITE_TITULO - [...` - ${tituloCompleto({ titulo: "", sequencia, pregador })}`].length;

/** O que falta corrigir em videos.json para o vídeo poder ir ao canal. */
export function problema(video) {
  if (!dataExiste(video.data)) return `a data "${video.data}" não existe; escreva como 2026-12-27`;
  if (!/^(Ir|Pr)\. \S/.test(video.pregador))
    return 'o pregador precisa de "Ir." ou "Pr." na frente';
  if (!video.titulo.trim()) return "falta o título";
  if (/[<>]/.test(tituloCompleto(video))) return "o YouTube não aceita os sinais < e > no título";
  const sobra = espacoDoTitulo(video);
  if ([...video.titulo.trim()].length > sobra) {
    return `o título pode ter até ${sobra} caracteres, para caber o que vem depois dele`;
  }
  return null;
}

export const limparTitulos = (titulos, limite) =>
  titulos
    .map((titulo) => titulo.trim().replace(/\.+$/, "").replace(/[<>]/g, ""))
    .filter((titulo) => titulo && [...titulo].length <= limite);

export const coresDe = (pregador, { pessoas, coresVisitantes }) =>
  pessoas.find((pessoa) => pregador.endsWith(`. ${pessoa.nome}`))?.cores ?? coresVisitantes;

const TEMPO = /^\d+:\d\d(:\d\d)?[.,]\d+(,| -->)/;
const SINAIS = {
  "&amp;": "&",
  "&lt;": "<",
  "&gt;": ">",
  "&quot;": '"',
  "&#39;": "'",
  "&nbsp;": " ",
};

/** Só as falas de uma legenda SRT, VTT ou SBV, uma por linha. */
export function falas(legenda) {
  const linhas = legenda.split(/\r?\n/).map((linha) => linha.trim());
  const texto = linhas
    // Os números da SRT vêm logo antes do tempo; os que o pregador fala, não.
    .filter((linha, i) => !TEMPO.test(linha) && !(/^\d+$/.test(linha) && TEMPO.test(linhas[i + 1])))
    .filter((linha) => !/^(WEBVTT|Kind:|Language:)/.test(linha))
    .map((linha) =>
      linha
        .replace(/<[^>]*>/g, "")
        .replace(/&#?\w+;/g, (s) => SINAIS[s] ?? s)
        .trim(),
    )
    .filter(Boolean);
  // Na automática, uma linha às vezes sobe e aparece de novo na legenda seguinte.
  return texto.filter((linha, i) => linha !== texto[i - 1]).join("\n");
}

const temNomeDeArquivo = (video) => /^\d{4}-\d\d-\d\d/.test(video.snippet.title);

/**
 * Os vídeos privados que ainda têm o nome do arquivo no lugar do título. Em
 * `pular` vai o motivo de um deles ficar de fora até alguém decidir.
 */
export function semTitulo(videos) {
  const comTitulo = videos.filter((video) => !temNomeDeArquivo(video));
  return videos
    .filter((video) => video.status.privacyStatus === "private" && temNomeDeArquivo(video))
    .map((video) => {
      const original = video.snippet.title;
      const nome = lerNome(original) ?? { data: "", culto: "", pregador: "" };
      const pular = motivoParaPular(video, nome, comTitulo);
      return { id: video.id, original, pular, titulo: "", opcoes: [], sequencia: "", ...nome };
    })
    .sort((a, b) => a.original.localeCompare(b.original));
}

function motivoParaPular(video, { data, culto, pregador }, comTitulo) {
  if (!data) return "Não entendi o nome do arquivo: preencha a data, o culto e o pregador.";
  const mesmaMensagem = comTitulo.find(
    ({ snippet }) =>
      snippet.title.endsWith(`- ${pregador}`) &&
      simples(snippet.description).startsWith(simples(descricao(data, culto))),
  );
  if (mesmaMensagem) {
    const { id, snippet } = mesmaMensagem;
    return `Já está no canal como "${snippet.title}": https://youtu.be/${id}`;
  }
  if (video.contentDetails.hasCustomThumbnail) return "Já tem uma thumbnail própria.";
  const dia = new Date(data);
  if ((DIA_DO_CULTO[culto.toLowerCase()] ?? dia.getUTCDay()) !== dia.getUTCDay()) {
    return `Confira a data: ${NUMEROS.format(dia)} caiu em ${SEMANA.format(dia)}, e o culto é ${culto}.`;
  }
  return "";
}

/** As descrições antigas variam nas maiúsculas, nos pontos e no zero do dia. */
const simples = (texto) =>
  (
    texto
      .toLowerCase()
      .replace(/\b0(?=\d)/g, "")
      .match(/[\p{L}\d]+/gu) ?? []
  ).join(" ");
