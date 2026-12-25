import { createHash } from "node:crypto";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { guardarSegredo, lerSegredo } from "./prosa.mjs";
import { conectar } from "./youtube.mjs";

vi.mock("./prosa.mjs", () => ({ lerSegredo: vi.fn(), guardarSegredo: vi.fn() }));

const ESCOPO = "https://www.googleapis.com/auth/youtube.force-ssl";
const deVerdade = globalThis.fetch;
/** O que foi pedido ao Google para trocar por um acesso. */
let trocas;
let canal;
let login;

beforeEach(() => {
  trocas = [];
  canal = "Igreja";
  login = { access_token: "acesso", refresh_token: "permissão", scope: ESCOPO };
  vi.mocked(lerSegredo).mockImplementation((nome) =>
    nome === "google" ? '{"client_id":"id","client_secret":"s"}' : null,
  );
  vi.mocked(guardarSegredo).mockClear();
  vi.spyOn(console, "log").mockImplementation(() => {});
  vi.stubGlobal("fetch", async (endereco, opcoes) => {
    if (!endereco.includes("oauth2"))
      return Response.json({ items: [{ snippet: { title: canal } }] });
    const troca = Object.fromEntries(opcoes.body);
    trocas.push(troca);
    return troca.refresh_token === "vencida"
      ? Response.json({ error: "invalid_grant" }, { status: 400 })
      : Response.json(login);
  });
});

afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

/** Faz o papel do navegador: volta do Google com estes campos. */
const navegador = (campos) => async (endereco) => {
  const pedido = new URL(endereco).searchParams;
  navegador.pedido = pedido;
  const voltar = (volta) =>
    deVerdade(`${pedido.get("redirect_uri")}/?${new URLSearchParams(volta)}`);
  expect((await voltar({ code: "falso", state: "outro" })).status).toBe(404);
  await voltar({ state: pedido.get("state"), ...campos });
};

test("o primeiro login pede só a permissão de edição e a guarda", async () => {
  await conectar({ canal: "Igreja", abrir: navegador({ code: "código" }) });
  const { pedido } = navegador;
  expect(pedido.get("scope")).toBe(ESCOPO);
  expect(trocas).toEqual([
    expect.objectContaining({ grant_type: "authorization_code", code: "código" }),
  ]);
  const desafio = createHash("sha256").update(trocas[0].code_verifier).digest("base64url");
  expect(pedido.get("code_challenge")).toBe(desafio);
  expect(vi.mocked(guardarSegredo).mock.calls).toEqual([["youtube-edicao", "permissão"]]);
});

test("com a permissão guardada, não abre o navegador; vencida, abre de novo", async () => {
  const abrir = vi.fn(navegador({ code: "código" }));
  const guardada = (valor) =>
    vi
      .mocked(lerSegredo)
      .mockImplementation((nome) => (nome === "google" ? '{"client_id":"id"}' : valor));
  guardada("boa");
  await conectar({ canal: "Igreja", abrir });
  expect(abrir).not.toHaveBeenCalled();
  guardada("vencida");
  await conectar({ canal: "Igreja", abrir });
  expect(abrir).toHaveBeenCalledOnce();
});

test.each([
  ["acesso negado", { error: "access_denied" }, {}, "não foi liberado"],
  ["permissão desmarcada", { code: "c" }, { scope: "" }, "não liberou a edição"],
  ["outro canal", { code: "c" }, { canal: "Meu canal" }, "Você entrou em Meu canal"],
])("%s não guarda nada", async (_, volta, resposta, mensagem) => {
  canal = resposta.canal ?? canal;
  login = { ...login, ...resposta };
  await expect(conectar({ canal: "Igreja", abrir: navegador(volta) })).rejects.toThrow(mensagem);
  expect(guardarSegredo).not.toHaveBeenCalled();
});
