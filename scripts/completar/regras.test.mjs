import { expect, test } from "vitest";
import * as regras from "./regras.mjs";

const {
  descricao,
  espacoDoTitulo,
  falas,
  lerNome,
  limparTitulos,
  problema,
  semTitulo,
  tituloCompleto,
} = regras;

test("o nome do arquivo traz a data, o culto e o pregador", () => {
  expect(lerNome("2026-08-12 - Oração - Ir. José Bezerra")).toEqual({
    data: "2026-08-12",
    culto: "Oração",
    pregador: "Ir. José Bezerra",
  });
  expect(lerNome("2026-12-25 - Culto de Natal - Pr. A - B")?.pregador).toBe("Pr. A - B");
  for (const nome of [
    "2026-02-30 - Matutino - Ir. A",
    "2026-09-27 10-38-28",
    "2026-09-27 - Matutino",
    "",
  ]) {
    expect(lerNome(nome)).toBeNull();
  }
});

// Os mesmos casos de src-tauri/src/nomes.rs.
test.each([
  ["2026-09-27", "Matutino", "Culto matutino. 27 de setembro de 2026."],
  ["2026-09-20", "Evangelístico", "Culto evangelístico. 20 de setembro de 2026."],
  ["2026-12-09", " oração ", "Culto de oração. 09 de dezembro de 2026."],
  ["2026-12-25", "Culto de Natal", "Culto de Natal. 25 de dezembro de 2026."],
  ["2026-03-14", "Santa Ceia", "Culto Santa Ceia. 14 de março de 2026."],
  ["2026-08-08", "", "08 de agosto de 2026"],
])("descrição de %s, %s", (data, culto, esperada) => {
  expect(descricao(data, culto)).toBe(esperada);
});

test("o título termina com o pregador e nunca passa do limite do YouTube", () => {
  const video = {
    titulo: " Renovando as forças ",
    sequencia: " ",
    pregador: "Ir. Victor Ferro",
    data: "2026-09-20",
  };
  expect(tituloCompleto(video)).toBe("Renovando as forças - Ir. Victor Ferro");
  for (const sequencia of ["", "Carta aos Filipenses"]) {
    const cheio = {
      ...video,
      sequencia,
      titulo: "ã".repeat(espacoDoTitulo({ ...video, sequencia })),
    };
    expect(tituloCompleto(cheio)).toHaveLength(100);
    expect(problema(cheio)).toBeNull();
    expect(problema({ ...cheio, titulo: `${cheio.titulo}a` })).toMatch("caracteres");
  }
  for (const errado of [
    { titulo: " " },
    { titulo: "A <fé>" },
    { pregador: "Victor" },
    { data: "2026-02-30" },
  ]) {
    expect(problema({ ...video, ...errado })).toBeTruthy();
  }
});

test("título sugerido perde o ponto final e só fica se couber", () => {
  expect(limparTitulos([" Forças renovadas. ", "a".repeat(78), "", "Fé <viva>"], 77)).toEqual([
    "Forças renovadas",
    "Fé viva",
  ]);
});

test.each([
  [
    "SRT",
    "1\r\n00:00:01,000 --> 00:00:03,000\r\nAbram em Romanos\r\n\r\n2\r\n00:00:03,000 --> 00:00:05,000\r\n12\r\n",
  ],
  ["SBV", "0:00:01.000,0:00:03.000\nAbram em Romanos\n\n0:00:03.000,0:00:05.000\n12\n"],
  [
    "VTT",
    "WEBVTT\nKind: captions\nLanguage: pt\n\n00:00:01.000 --> 00:00:03.000 align:start\nAbram<00:00:02.000><c> em</c> Romanos\n\n" +
      "00:00:03.000 --> 00:00:05.000\nAbram em Romanos\n12\n",
  ],
])("legenda em %s vira só as falas", (_, legenda) => {
  expect(falas(legenda)).toBe("Abram em Romanos\n12");
});

test("legenda troca os códigos pelos sinais", () => {
  expect(falas("0:00:01.000,0:00:03.000\nfé &amp; obras &gt;&gt; amém")).toBe("fé & obras >> amém");
});

const video = (id, title, { description = "", privacyStatus = "private", thumb = false } = {}) => ({
  id,
  snippet: { title, description },
  status: { privacyStatus },
  contentDetails: { hasCustomThumbnail: thumb },
});

test("só entra vídeo privado com o nome do arquivo, e o duvidoso espera uma decisão", () => {
  const lista = semTitulo([
    video("publico", "2026-08-02 - Matutino - Ir. Ana Lima", { privacyStatus: "public" }),
    video("pronto", "A fé de Abel - Ir. Ana Lima", {
      description: "Culto Matutino. 2 de agosto de 2026",
    }),
    video("data", "2026-08-26 - Matutino - Ir. Ana Lima"),
    video("repetido", "2026-08-02 - Matutino - Ir. Ana Lima"),
    video("outro", "2026-08-02 - Matutino - Ir. Beto Reis"),
    video("natal", "2026-12-25 - Natal - Ir. Ana Lima"),
    video("thumb", "2026-08-05 - Oração - Ir. Ana Lima", { thumb: true }),
    video("nome", "2026-08-09 18-31-13"),
  ]);
  expect(lista.map(({ id, pular }) => [id, pular])).toEqual([
    ["repetido", 'Já está no canal como "A fé de Abel - Ir. Ana Lima": https://youtu.be/pronto'],
    ["outro", ""],
    ["thumb", "Já tem uma thumbnail própria."],
    ["nome", "Não entendi o nome do arquivo: preencha a data, o culto e o pregador."],
    ["data", "Confira a data: 26/08/2026 caiu em quarta-feira, e o culto é Matutino."],
    ["natal", ""],
  ]);
});
