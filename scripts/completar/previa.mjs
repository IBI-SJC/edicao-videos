// A página para conferir títulos e thumbnails antes de o canal mudar.
import { descricao, problema, tituloCompleto } from "./regras.mjs";

const html = (texto) => texto.replace(/[&<>"]/g, (sinal) => `&#${sinal.charCodeAt(0)};`);

const link = ({ id, original }) =>
  `<a href="https://studio.youtube.com/video/${id}/edit" target="_blank">${html(original)}</a>`;

const INCLUIR = `<p>Para incluir um deles, corrija o que for preciso em <code>completar\\videos.json</code>, apague
o texto de <code>pular</code> e rode <code>npm run completar</code> de novo.</p>`;

/** `problemas` traz, por id, o que impediu de preparar cada vídeo. */
export function pagina(videos, problemas) {
  const prontos = videos.filter((video) => !video.pular && video.titulo.trim());
  const faltam = videos.filter((video) => !video.pular && !video.titulo.trim());
  const fora = videos.filter((video) => video.pular);
  return `<!doctype html>
<html lang="pt-BR">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width">
<title>Prévia dos vídeos do canal</title>
<style>
  :root { color-scheme: light dark; }
  body { font: 16px/1.45 system-ui; max-width: 1200px; margin: 2rem auto; padding: 0 1rem; }
  code { background: #8882; padding: .1em .3em; border-radius: 4px; }
  main { display: grid; gap: 1.75rem 1.25rem; margin-top: 1.5rem;
    grid-template-columns: repeat(auto-fill, minmax(340px, 1fr)); }
  img { width: 100%; aspect-ratio: 16/9; border-radius: 10px; display: block; }
  h3 { font-size: 1.05rem; margin: .6rem 0 .2rem; }
  p { margin: .2rem 0; }
  small { opacity: .75; }
  .problema { color: #d33; font-weight: 600; }
  li { margin: .5rem 0; }
</style>
<h1>${prontos.length} vídeos prontos</h1>
<p>O canal ainda não mudou. Para trocar algo, edite <code>completar\\videos.json</code> e rode
<code>npm run completar</code> de novo. Para atualizar o canal, rode <code>npm run completar aplicar</code>.</p>
<main>${prontos.map(cartao).join("")}</main>
${secao("Ainda sem título", faltam, (video) => problemas.get(video.id) ?? "não chegou a vez dele")}
${secao("Ficam de fora até você decidir", fora, (video) => video.pular)}
${fora.length ? INCLUIR : ""}
</html>
`;
}

function cartao(video) {
  const errado = problema(video);
  const texto = errado ?? descricao(video.data, video.culto);
  const outras = video.opcoes.filter((opcao) => opcao !== video.titulo);
  // O endereço muda a cada prévia, para o navegador não mostrar a imagem antiga.
  return `
<article>
  <img src="thumbnails/${video.id}.png?${Date.now()}" alt="">
  <h3>${html(tituloCompleto(video))}</h3>
  <p${errado ? ' class="problema"' : ""}>${html(texto)}</p>
  ${outras.length ? `<p><small>Outras sugestões: ${html(outras.join(" · "))}</small></p>` : ""}
  <p><small>${link(video)}</small></p>
</article>`;
}

function secao(nome, videos, motivo) {
  if (!videos.length) return "";
  const comLink = (texto) =>
    html(texto).replace(/https:\S+/, '<a href="$&" target="_blank">$&</a>');
  const itens = videos.map((video) => `<li>${link(video)}<br>${comLink(motivo(video))}</li>`);
  return `<h2>${nome}</h2>\n<ul>${itens.join("")}</ul>`;
}
