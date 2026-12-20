import { expect, test } from "vitest";
import type { Gravacao, Tarefa } from "./api";
import { camposDeData, duracao, relogio } from "./formato";
import { passos, selo } from "./situacao";

const agora = new Date("2026-09-28T12:00:00");

function gravacao(campos: Partial<Gravacao> = {}): Gravacao {
  return {
    id: 1, arquivo: "a.mkv", gravadaEm: "2026-09-27T10:38:28", duracao: 2381, culto: "Matutino",
    pregador: "", transcrita: false, sugestao: null, avisoIa: null, inicio: null, fim: null,
    titulo: "", opcoes: [], descricao: "", arquivoFinal: null, publicarEm: null, youtubeId: null,
    tarefas: [], gravando: false, pensando: [], ...campos,
  };
}

const fazendo = (tipo: Tarefa["tipo"], estado: Tarefa["estado"] = "rodando", progresso = 0.629) =>
  ({ tarefas: [{ tipo, estado, progresso, erro: null }] });

test.each<[string | undefined, Partial<Gravacao>]>([
  ["Nova", {}],
  [undefined, { gravadaEm: "2026-09-01T10:00:00" }],
  ["Gravando", { gravando: true }],
  ["Transcrevendo 62%", fazendo("transcricao")],
  ["Revisar cortes", { ...fazendo("transcricao"), inicio: 46, fim: 2373 }],
  ["Na fila", { ...fazendo("render", "fila"), inicio: 46, fim: 2373 }],
  ["Renderizando 62%", { ...fazendo("render"), transcrita: true }],
  ["Falhou", { ...fazendo("render", "falhou"), transcrita: true }],
  ["Pronta para enviar", { arquivoFinal: "f.mp4", transcrita: true }],
  ["Enviando 62%", { ...fazendo("envio"), arquivoFinal: "f.mp4" }],
  ["Enviada", { youtubeId: "x" }],
  ["Agendada", { youtubeId: "x", publicarEm: "2026-09-30T22:00:00Z" }],
  ["Publicada", { youtubeId: "x", publicarEm: "2026-09-27T22:00:00Z" }],
])("selo %s", (texto, campos) => {
  expect(selo(gravacao(campos), agora)?.texto).toBe(texto);
});

test("passos acompanham o trabalho", () => {
  expect(passos(gravacao(fazendo("transcricao")))).toEqual({
    transcricao: "andando", cortes: "aberto", titulo: "aberto", envio: "aberto",
  });
  expect(passos(gravacao({ transcrita: true, titulo: "Fé", ...fazendo("render") }))).toEqual({
    transcricao: "feito", cortes: "andando", titulo: "feito", envio: "aberto",
  });
  expect(passos(gravacao(fazendo("envio", "falhou"))).envio).toBe("aberto");
});

test("tempos aparecem como no player", () => {
  expect([0, 45.98, 2373.81, 4096.3].map(relogio)).toEqual(["00:00", "00:46", "39:34", "1:08:16"]);
  expect([2353, 4097].map(duracao)).toEqual(["39 min", "1 h 8 min"]);
});

test("campos de data usam o horário local", () => {
  expect(camposDeData(new Date(2026, 11, 27, 19, 5))).toEqual({ data: "2026-12-27", hora: "19:05" });
});
