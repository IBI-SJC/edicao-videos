// Baixa para src-tauri/vendor tudo o que o instalador leva junto: o ffmpeg (que
// já traz o Whisper) e o modelo de voz. Versões e somas fixas; o que já está lá
// e confere não é baixado de novo.
import { createHash } from "node:crypto";
import { createReadStream, createWriteStream } from "node:fs";
import { mkdir, readdir, rename, rm, stat } from "node:fs/promises";
import { execFileSync } from "node:child_process";
import { dirname, join } from "node:path";
import { Readable } from "node:stream";
import { pipeline } from "node:stream/promises";
import { fileURLToPath } from "node:url";

const vendor = join(dirname(fileURLToPath(import.meta.url)), "..", "src-tauri", "vendor");

const FFMPEG = {
  nome: "ffmpeg 9.1 (100 MB)",
  url: "https://github.com/GyanD/codexffmpeg/releases/download/9.1/ffmpeg-9.1-full_build-shared.zip",
  sha256: "d010a19b78d5eae62dca8d4c7f195acd56dae8ed6fb85f72821edd9437da2898",
};
const MODELO = {
  nome: "modelo de voz Whisper large-v3-turbo (574 MB)",
  url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin",
  sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
};

const existe = (p) => stat(p).then(() => true, () => false);

async function soma(arquivo) {
  const h = createHash("sha256");
  await pipeline(createReadStream(arquivo), h);
  return h.digest("hex");
}

async function baixar({ nome, url, sha256 }, destino) {
  if ((await existe(destino)) && (await soma(destino)) === sha256) return;
  console.log(`Baixando ${nome}…`);
  const r = await fetch(url);
  if (!r.ok) throw new Error(`${url} respondeu ${r.status}`);
  const parcial = `${destino}.parcial`;
  await pipeline(Readable.fromWeb(r.body), createWriteStream(parcial));
  const obtida = await soma(parcial);
  if (obtida !== sha256) {
    await rm(parcial);
    throw new Error(`${nome}: a soma de verificação não confere (${obtida})`);
  }
  await rename(parcial, destino);
}

async function ffmpeg() {
  const pasta = join(vendor, "ffmpeg");
  if (await existe(join(pasta, "ffmpeg.exe"))) return;
  const zip = join(vendor, "ffmpeg.zip");
  const tmp = join(vendor, "ffmpeg.tmp");
  await baixar(FFMPEG, zip);
  await rm(tmp, { recursive: true, force: true });
  await mkdir(tmp);
  // O tar do Windows 10+ lê .zip; o do Git Bash, não.
  execFileSync(join(process.env.SystemRoot, "System32", "tar.exe"), ["-xf", zip, "-C", tmp]);
  const [raiz] = await readdir(tmp);
  const bin = join(tmp, raiz, "bin");
  await rm(join(bin, "ffplay.exe"), { force: true });
  await rename(join(tmp, raiz, "LICENSE"), join(bin, "LICENSE.txt"));
  await rename(bin, pasta);
  await rm(tmp, { recursive: true });
  await rm(zip);
}

await mkdir(join(vendor, "modelos"), { recursive: true });
await ffmpeg();
await baixar(MODELO, join(vendor, "modelos", "ggml-large-v3-turbo-q5_0.bin"));
console.log("Dependências prontas em src-tauri/vendor.");
