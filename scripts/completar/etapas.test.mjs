import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { aplicar, preparar } from "./etapas.mjs";

vi.mock("./prosa.mjs", () => ({
  lerSegredo: (nome) => (nome === "google" ? '{"client_id":"id","client_secret":"segredo"}' : nome),
  guardarSegredo: () => {
    throw new Error("não era para entrar de novo");
  },
  lerAjustes: () => ({
    canal: "Igreja",
    modeloIa: "claude-opus-5-5",
    coresVisitantes: ["#000", "#fff"],
    pessoas: [],
  }),
}));
vi.mock("./thumbnails.mjs", () => ({
  desenhar: async (lista) =>
    new Map(lista.map(({ id, titulo }) => [id, Buffer.from(`imagem de ${titulo}`)])),
}));

const ANA = "2026-08-02 - Matutino - Ir. Ana Lima";
const BETO = "2026-08-05 - Oração - Ir. Beto Reis";
const DUVIDA = "2026-08-26 - Matutino - Ir. Ana Lima";

let pasta;
let canal;
/** Tudo o que mudou no canal, na ordem. */
let mudancas;
let perguntas;
let legendas;
/** Responde no lugar do YouTube, quando devolve alguma coisa. */
let atrapalhar;

beforeEach(() => {
  pasta = mkdtempSync(join(tmpdir(), "prosa-completar-"));
  canal = new Map(
    [
      ["ana", ANA],
      ["beto", BETO],
      ["duvida", DUVIDA],
      ["pronto", "A fé de Abel - Ir. Ana Lima"],
    ].map(([id, title]) => [
      id,
      {
        id,
        snippet: { title, description: "", categoryId: "29", tags: ["igreja"] },
        status: { privacyStatus: "private" },
        contentDetails: { hasCustomThumbnail: false },
      },
    ]),
  );
  [mudancas, perguntas, legendas] = [[], [], []];
  atrapalhar = () => undefined;
  vi.stubGlobal("fetch", internetDeMentira);
  vi.spyOn(console, "log").mockImplementation(() => {});
});

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
  rmSync(pasta, { recursive: true });
});

async function internetDeMentira(endereco, { method = "GET", body } = {}) {
  const { host, pathname, searchParams } = new URL(endereco);
  const campo = (nome) => searchParams.get(nome);
  const pedido = `${method.toUpperCase()} ${pathname}`;
  if (host === "oauth2.googleapis.com") return Response.json({ access_token: "acesso" });
  if (host === "api.anthropic.com") {
    perguntas.push(JSON.parse(body));
    const text = JSON.stringify({ titulos: [`Título ${perguntas.length}.`, "Outro título"] });
    return Response.json({
      type: "message",
      stop_reason: "end_turn",
      content: [{ type: "text", text }],
    });
  }
  if (host !== "www.googleapis.com") throw new Error(`endereço inesperado: ${endereco}`);
  const problema = atrapalhar(pedido, campo("videoId"));
  if (problema) return problema;
  switch (pedido) {
    case "GET /youtube/v3/channels":
      return Response.json({
        items: [{ contentDetails: { relatedPlaylists: { uploads: "envios" } } }],
      });
    case "GET /youtube/v3/playlistItems": {
      // Como no canal de verdade: com 50 por página, um vídeo se repete no lugar de outro.
      const segunda = campo("maxResults") === "50" ? ["ana", "duvida"] : ["beto", "duvida"];
      const ids = campo("pageToken") ? segunda : ["pronto", "ana"];
      const items = ids.map((videoId) => ({ contentDetails: { videoId } }));
      const seguinte = !campo("pageToken") && { nextPageToken: "2" };
      return Response.json({ items, pageInfo: { totalResults: canal.size }, ...seguinte });
    }
    case "GET /youtube/v3/videos":
      return Response.json({
        items: campo("id")
          .split(",")
          .flatMap((id) => canal.get(id) ?? []),
      });
    case "GET /youtube/v3/captions": {
      const legenda = (trackKind, language) => ({ language, trackKind, status: "serving" });
      const items = [legenda("standard", "en"), legenda("asr", "pt")];
      return Response.json({
        items: items.map((snippet) => ({ id: `${campo("videoId")}-${snippet.language}`, snippet })),
      });
    }
    case "POST /upload/youtube/v3/thumbnails/set":
      mudancas.push([campo("videoId"), "thumbnail", String(body)]);
      return Response.json({});
    case "PUT /youtube/v3/videos": {
      const { id, ...resto } = JSON.parse(body);
      mudancas.push([id, campo("part"), resto]);
      Object.assign(canal.get(id).snippet, resto.snippet);
      return Response.json({});
    }
  }
  if (!pedido.startsWith("GET /youtube/v3/captions/"))
    throw new Error(`pedido inesperado: ${pedido}`);
  legendas.push(pathname.split("/").at(-1));
  return new Response("1\n00:00:01,000 --> 00:00:03,000\nabram em Romanos\n");
}

const recusar = (status, reason) =>
  Response.json({ error: { message: "não deu", errors: [{ reason }] } }, { status });

const abrir = vi.fn();
const arquivo = (...partes) => join(pasta, ...partes);
const lista = () => JSON.parse(readFileSync(arquivo("videos.json"), "utf8"));
const editar = (id, campos) =>
  writeFileSync(
    arquivo("videos.json"),
    JSON.stringify(lista().map((v) => (v.id === id ? { ...v, ...campos } : v))),
  );

test("preparar deixa tudo na pasta e não muda nada no canal", async () => {
  await preparar({ pasta, abrir });
  expect(mudancas).toEqual([]);
  expect(
    lista().map(({ id, titulo, opcoes, pular }) => [id, titulo, opcoes.length, Boolean(pular)]),
  ).toEqual([
    ["ana", "Título 1", 2, false],
    ["beto", "Título 2", 2, false],
    ["duvida", "", 0, true],
  ]);
  expect(legendas.sort()).toEqual(["ana-pt", "beto-pt"]);
  expect(perguntas[0].messages[0].content).toBe(
    "Cada título pode ter até 85 caracteres.\n\nTranscrição:\nabram em Romanos",
  );
  expect(perguntas[0]).toMatchObject({ model: "claude-opus-5-5", fallbacks: "default" });
  expect(readFileSync(arquivo("thumbnails", "ana.png"), "utf8")).toBe("imagem de Título 1");
  expect(readFileSync(arquivo("previa.html"), "utf8")).toContain("Título 1 - Ir. Ana Lima");
  expect(abrir).toHaveBeenCalledWith(expect.stringMatching(/^file:.*previa\.html$/));
});

test("preparar de novo aproveita o que já foi feito e respeita o que foi escrito", async () => {
  await preparar({ pasta, abrir });
  editar("ana", { titulo: "Meu título" });
  editar("beto", { titulo: "" });
  editar("duvida", { data: "2026-08-30", pular: "" });
  await preparar({ pasta, abrir });
  expect(lista().map(({ titulo }) => titulo)).toEqual([
    "Meu título",
    expect.stringMatching(/Título [34]/),
    expect.stringMatching(/Título [34]/),
  ]);
  expect(legendas).toHaveLength(3);
  const outraVez = perguntas.find(({ messages }) => messages[0].content.includes("Já sugeridos"));
  expect(outraVez.messages[0].content).toContain("não repita: Título 2; Outro título");
});

test("o que já foi preparado fica, mesmo que a lista do YouTube o esconda", async () => {
  await preparar({ pasta, abrir });
  atrapalhar = (pedido) =>
    pedido === "GET /youtube/v3/playlistItems"
      ? Response.json({
          items: [{ contentDetails: { videoId: "ana" } }],
          pageInfo: { totalResults: 4 },
        })
      : undefined;
  await preparar({ pasta, abrir });
  expect(lista().map(({ id }) => id)).toEqual(["ana", "beto", "duvida"]);
  expect(console.log).toHaveBeenCalledWith(
    "Atenção: o YouTube só mostrou 1 dos 4 vídeos do canal.",
  );
});

test("vídeo sem legenda não atrapalha os outros", async () => {
  atrapalhar = (pedido, id) =>
    pedido === "GET /youtube/v3/captions" && id === "ana"
      ? Response.json({ items: [] })
      : undefined;
  await preparar({ pasta, abrir });
  expect(lista().map(({ titulo }) => titulo)).toEqual(["", "Título 1", ""]);
  expect(readFileSync(arquivo("previa.html"), "utf8")).toContain(
    "falta a legenda em português no YouTube (as que existem: nenhuma)",
  );
});

test("aplicar manda a thumbnail, o título e a descrição, e guarda o resto", async () => {
  await preparar({ pasta, abrir });
  // Com título, mas ainda à espera de uma decisão: não vai.
  editar("duvida", { titulo: "Um título" });
  await aplicar({ pasta, abrir });
  const idiomas = { defaultLanguage: "pt-BR", defaultAudioLanguage: "pt-BR" };
  const resto = { categoryId: "29", tags: ["igreja"], ...idiomas };
  expect(mudancas).toEqual([
    ["ana", "thumbnail", "imagem de Título 1"],
    [
      "ana",
      "snippet",
      {
        snippet: {
          title: "Título 1 - Ir. Ana Lima",
          description: "Culto matutino. 02 de agosto de 2026.",
          ...resto,
        },
      },
    ],
    ["beto", "thumbnail", "imagem de Título 2"],
    [
      "beto",
      "snippet",
      {
        snippet: {
          title: "Título 2 - Ir. Beto Reis",
          description: "Culto de oração. 05 de agosto de 2026.",
          ...resto,
        },
      },
    ],
  ]);
});

test("aplicar não mexe em vídeo publicado ou renomeado depois da prévia", async () => {
  await preparar({ pasta, abrir });
  canal.get("ana").status.privacyStatus = "public";
  canal.get("beto").snippet.title = "Título de outra pessoa";
  await aplicar({ pasta, abrir });
  expect(mudancas).toEqual([]);
});

test("aplicar não manda nada enquanto houver um campo errado", async () => {
  await expect(aplicar({ pasta, abrir })).rejects.toThrow("Rode antes");
  await preparar({ pasta, abrir });
  editar("beto", { titulo: "a".repeat(90) });
  await expect(aplicar({ pasta, abrir })).rejects.toThrow(BETO);
  writeFileSync(arquivo("videos.json"), "[{]");
  await expect(aplicar({ pasta, abrir })).rejects.toThrow("Corrija");
  await expect(preparar({ pasta, abrir })).rejects.toThrow("Corrija");
  expect(mudancas).toEqual([]);
});

test("quando a cota acaba, para, e a rodada seguinte continua de onde parou", async () => {
  await preparar({ pasta, abrir });
  atrapalhar = (pedido, id) =>
    pedido.startsWith("POST") && id === "beto"
      ? recusar(429, "uploadRateLimitExceeded")
      : undefined;
  await expect(aplicar({ pasta, abrir })).rejects.toThrow("não aceita mais thumbnails");
  expect(mudancas.map(([id]) => id)).toEqual(["ana", "ana"]);
  atrapalhar = () => undefined;
  await aplicar({ pasta, abrir });
  expect(mudancas.map(([id]) => id)).toEqual(["ana", "ana", "beto", "beto"]);
  // O que já tinha ido não é problema.
  expect(console.log).not.toHaveBeenCalledWith(expect.stringContaining("Problema"));
});

test("se a cota acaba ao preparar, a prévia sai com o que ficou pronto", async () => {
  atrapalhar = (pedido, id) =>
    pedido === "GET /youtube/v3/captions" && id === "beto"
      ? recusar(403, "quotaExceeded")
      : undefined;
  await expect(preparar({ pasta, abrir })).rejects.toThrow("cota");
  expect(lista().map(({ titulo }) => titulo)).toEqual(["Título 1", "", ""]);
  expect(existsSync(arquivo("thumbnails", "ana.png"))).toBe(true);
});
