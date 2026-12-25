// Dá título, thumbnail e descrição aos vídeos que foram para o canal sem passar
// pelo Prosa: os privados que ainda têm o nome do arquivo no lugar do título.
//
//   npm run completar            prepara tudo na pasta completar e abre a prévia
//   npm run completar aplicar    atualiza o canal com o que está na prévia
import { spawn } from "node:child_process";
import { fileURLToPath } from "node:url";
import { aplicar, preparar } from "./completar/etapas.mjs";
import { Parada } from "./completar/regras.mjs";

const pasta = fileURLToPath(new URL("../completar", import.meta.url));
const abrir = (endereco) =>
  spawn("rundll32", ["url.dll,FileProtocolHandler", endereco], { stdio: "ignore" });

const [etapa = "preparar"] = process.argv.slice(2);
try {
  const fazer = { preparar, aplicar }[etapa];
  if (!fazer) throw new Parada("Use: npm run completar, ou: npm run completar aplicar");
  await fazer({ pasta, abrir });
} catch (erro) {
  console.error(erro instanceof Parada ? `\n${erro.message}` : erro);
  process.exitCode = 1;
}
