// Desenha as thumbnails com o código da tela do Prosa (src/thumbnail/desenho.ts),
// que precisa de um navegador: usa o Edge do Windows, sem abrir janela.
import { spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { mkdtemp, rm } from "node:fs/promises";
import { createServer } from "node:http";
import { once } from "node:events";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { text } from "node:stream/consumers";
import { fileURLToPath } from "node:url";
import { build } from "vite";
import { Parada } from "./regras.mjs";

const PAGINA = `<!doctype html><script type="module">
const mandar = (para, body) => fetch(para, { method: "POST", body });
try {
  const { gerar } = await import("/desenho.js");
  for (const { id, ...conteudo } of await (await fetch("/lista")).json()) {
    await mandar("/" + id, await gerar(conteudo));
  }
  await mandar("/fim");
} catch (erro) {
  await mandar("/erro", String(erro));
}
</script>`;

/** Recebe `{ id, titulo, sequencia, cores }` de cada vídeo e devolve os PNGs, por id. */
export async function desenhar(lista) {
  const edgeExe = caminhoDoEdge();
  const paginas = {
    "/": ["text/html", PAGINA],
    "/desenho.js": ["text/javascript", await empacotar()],
    "/lista": ["application/json", JSON.stringify(lista)],
  };
  const imagens = new Map();
  const { promise: terminou, resolve, reject } = Promise.withResolvers();
  const servidor = createServer(async (pedido, resposta) => {
    if (pedido.method === "POST") {
      const corpo = await text(pedido);
      resposta.end();
      if (pedido.url === "/fim") resolve();
      else if (pedido.url === "/erro") reject(new Parada(`A thumbnail não saiu: ${corpo}`));
      else imagens.set(pedido.url.slice(1), Buffer.from(corpo.split(",")[1], "base64"));
    } else if (paginas[pedido.url]) {
      const [tipo, conteudo] = paginas[pedido.url];
      resposta.setHeader("Content-Type", `${tipo}; charset=utf-8`);
      resposta.end(conteudo);
    } else {
      resposta.writeHead(404).end();
    }
  }).listen(0, "127.0.0.1");
  await once(servidor, "listening");

  // Com um perfil só dele, o Edge não se mistura com o que está aberto.
  const perfil = await mkdtemp(join(tmpdir(), "prosa-edge-"));
  const endereco = `http://127.0.0.1:${servidor.address().port}/`;
  const opcoes = [
    "--headless",
    `--user-data-dir=${perfil}`,
    "--no-first-run",
    "--disable-extensions",
  ];
  const edge = spawn(edgeExe, [...opcoes, endereco], { stdio: "ignore" });
  edge.on("error", reject);
  edge.on("exit", () => reject(new Parada("O Edge fechou antes de desenhar as thumbnails.")));
  const demorou = setTimeout(reject, 120_000, new Parada("O Edge não terminou as thumbnails."));
  try {
    await terminou;
    return imagens;
  } finally {
    clearTimeout(demorou);
    edge.kill();
    servidor.close();
    servidor.closeAllConnections();
    // O Edge ainda segura alguns arquivos por um instante depois de fechar.
    await rm(perfil, { recursive: true, force: true, maxRetries: 10 }).catch(() => {});
  }
}

/** O código da tela em um arquivo só, com a fonte e as imagens dentro. */
async function empacotar() {
  const [{ output }] = await build({
    configFile: false,
    publicDir: false,
    logLevel: "error",
    build: {
      write: false,
      lib: {
        entry: fileURLToPath(new URL("../../src/thumbnail/desenho.ts", import.meta.url)),
        formats: ["es"],
      },
    },
  });
  return output[0].code;
}

function caminhoDoEdge() {
  const caminho = [process.env["ProgramFiles(x86)"], process.env.ProgramFiles]
    .filter(Boolean)
    .map((pasta) => join(pasta, "Microsoft", "Edge", "Application", "msedge.exe"))
    .find(existsSync);
  if (!caminho) throw new Parada("Não achei o Microsoft Edge, que desenha as thumbnails.");
  return caminho;
}
