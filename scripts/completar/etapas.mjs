// As duas etapas do script: preparar, que só lê o canal, e aplicar, que o muda.
import { existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { sugerirTitulos } from "./claude.mjs";
import { pagina } from "./previa.mjs";
import { lerAjustes } from "./prosa.mjs";
import {
  Parada,
  coresDe,
  descricao,
  falas,
  problema,
  semTitulo,
  tituloCompleto,
} from "./regras.mjs";
import { desenhar } from "./thumbnails.mjs";
import { conectar } from "./youtube.mjs";

/** Busca os vídeos sem título e deixa títulos, thumbnails e a prévia na pasta. */
export async function preparar({ pasta, abrir }) {
  const guardados = new Map(lerLista(pasta).map((video) => [video.id, video]));
  const ajustes = lerAjustes();
  const youtube = await conectar({ canal: ajustes.canal, abrir });
  console.log("Procurando no canal os vídeos privados sem título…");
  // O que alguém já mudou em videos.json continua valendo.
  const noCanal = await youtube.videos(guardados.keys());
  const videos = semTitulo(noCanal).map((video) => guardados.get(video.id) ?? video);
  if (!videos.length) return console.log("Nenhum: está tudo com título.");
  mkdirSync(join(pasta, "transcricoes"), { recursive: true });
  mkdirSync(join(pasta, "thumbnails"), { recursive: true });
  guardarLista(pasta, videos);

  const faltam = videos.filter((video) => !video.pular && !video.titulo.trim());
  console.log(`Achei ${videos.length}. Falta sugerir o título de ${faltam.length}.`);
  const { problemas, parada } = await cadaUm(faltam, 3, async (video) => {
    const transcricao = await transcrever(youtube, pasta, video.id);
    const titulos = await sugerirTitulos(video, transcricao, ajustes);
    video.titulo = titulos[0];
    video.opcoes = [...titulos, ...video.opcoes];
    guardarLista(pasta, videos);
    console.log(`  ${video.original} → ${video.titulo}`);
  });

  const prontos = videos.filter((video) => !video.pular && video.titulo.trim());
  for (const [id, png] of await thumbnails(prontos, ajustes)) {
    writeFileSync(join(pasta, "thumbnails", `${id}.png`), png);
  }
  const previa = join(pasta, "previa.html");
  writeFileSync(previa, pagina(videos, problemas));
  if (prontos.length) abrir(pathToFileURL(previa).href);
  avisar(videos, problemas);
  for (const { original, pular } of videos) {
    if (pular) console.log(`De fora: ${original}\n  ${pular}`);
  }
  console.log(`\n${prontos.length} vídeos prontos. A prévia está em ${previa}`);
  if (parada) throw parada;
  console.log("O canal ainda não mudou. Para atualizá-lo, rode: npm run completar aplicar");
}

/** Manda para o canal o que está em videos.json. */
export async function aplicar({ pasta, abrir }) {
  const videos = lerLista(pasta).filter((video) => !video.pular && video.titulo.trim());
  if (!videos.length) throw new Parada("Nada para enviar. Rode antes: npm run completar");
  const errados = videos.filter(problema).map((video) => `  ${video.original}: ${problema(video)}`);
  if (errados.length) {
    throw new Parada(["Corrija em completar\\videos.json:", ...errados].join("\n"));
  }

  const ajustes = lerAjustes();
  const youtube = await conectar({ canal: ajustes.canal, abrir });
  const imagens = await thumbnails(videos, ajustes);
  let enviados = 0;
  const { problemas, parada } = await cadaUm(videos, 1, async (video) => {
    const titulo = tituloCompleto(video);
    const noCanal = await youtube.video(video.id);
    // Já foi em uma rodada anterior, que parou no meio.
    if (noCanal?.snippet.title === titulo) return;
    if (noCanal?.snippet.title !== video.original || noCanal.status.privacyStatus !== "private") {
      throw new Error("alguém mudou este vídeo no canal depois da prévia; não mexi nele");
    }
    // O título vai por último: enquanto ele não muda, o vídeo continua na lista.
    await youtube.porThumbnail(video.id, imagens.get(video.id));
    await youtube.atualizar(noCanal, titulo, descricao(video.data, video.culto));
    enviados++;
    console.log(`  ${titulo}`);
  });
  avisar(videos, problemas);
  console.log(`\n${enviados} vídeos atualizados. Todos continuam privados.`);
  if (parada) throw parada;
}

/** A transcrição do YouTube, baixada uma vez só: cada legenda gasta cota da API. */
async function transcrever(youtube, pasta, id) {
  const arquivo = join(pasta, "transcricoes", `${id}.txt`);
  if (!existsSync(arquivo)) {
    const texto = falas(await youtube.legenda(id));
    if (!texto) throw new Error("a legenda do YouTube está vazia");
    writeFileSync(arquivo, texto);
  }
  return readFileSync(arquivo, "utf8");
}

/** As imagens prontas, por id. */
function thumbnails(videos, ajustes) {
  if (!videos.length) return new Map();
  const conteudo = ({ id, titulo, sequencia, pregador }) => ({
    id,
    titulo: titulo.trim(),
    sequencia: sequencia.trim(),
    cores: coresDe(pregador, ajustes),
  });
  return desenhar(videos.map(conteudo));
}

/** Faz a tarefa com alguns vídeos de cada vez. Um problema só não atrapalha os outros. */
async function cadaUm(videos, deCadaVez, tarefa) {
  const fila = [...videos];
  const problemas = new Map();
  let parada;
  const seguir = async () => {
    while (fila.length && !parada) {
      const video = fila.shift();
      try {
        await tarefa(video);
      } catch (erro) {
        if (erro instanceof Parada) parada ??= erro;
        else problemas.set(video.id, erro.message);
      }
    }
  };
  await Promise.all(Array.from({ length: deCadaVez }, seguir));
  return { problemas, parada };
}

function avisar(videos, problemas) {
  for (const { id, original } of videos) {
    if (problemas.has(id)) console.log(`Problema em ${original}:\n  ${problemas.get(id)}`);
  }
}

function lerLista(pasta) {
  const arquivo = join(pasta, "videos.json");
  if (!existsSync(arquivo)) return [];
  try {
    return JSON.parse(readFileSync(arquivo, "utf8"));
  } catch (erro) {
    throw new Parada(`Corrija ${arquivo}: ${erro.message}`);
  }
}

/** Troca o arquivo de uma vez: fechar o terminal no meio não estraga o que já foi feito. */
function guardarLista(pasta, videos) {
  const arquivo = join(pasta, "videos.json");
  writeFileSync(`${arquivo}.parcial`, `${JSON.stringify(videos, null, 2)}\n`);
  renameSync(`${arquivo}.parcial`, arquivo);
}
