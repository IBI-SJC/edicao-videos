import type { Gravacao, Tipo } from "./api";

export type Cor = "neutra" | "andamento" | "atencao" | "pronta" | "erro";
export interface Selo {
  texto: string;
  cor: Cor;
}

const FAZENDO: Record<Tipo, string> = {
  transcricao: "Transcrevendo",
  render: "Renderizando",
  envio: "Enviando",
};
const SEMANA = 7 * 24 * 60 * 60 * 1000;

export const tarefa = (g: Gravacao, tipo: Tipo) => g.tarefas.find((t) => t.tipo === tipo);

export const porcento = (valor: number) => `${Math.floor(valor * 100)}%`;

/** O selo da lista: o que falta fazer, ou o que o app está fazendo agora. */
export function selo(g: Gravacao, agora = new Date()): Selo | null {
  if (g.gravando) return { texto: "Gravando", cor: "neutra" };
  const falhas = g.tarefas.filter((t) => t.estado === "falhou");
  // Com o vídeo já no YouTube, o que falhou no envio foi só a thumbnail.
  if (falhas.some((t) => t.tipo !== "envio" || !g.youtubeId)) return { texto: "Falhou", cor: "erro" };
  if (falhas.length > 0) return { texto: "Falta a thumbnail", cor: "atencao" };

  const revisar = g.inicio !== null || g.fim !== null || g.transcrita;
  // Com os cortes sugeridos já dá para trabalhar, mesmo que falte transcrever o meio.
  const ativa = g.tarefas.find((t) => t.tipo !== "transcricao" || !revisar);
  if (ativa?.estado === "rodando") {
    // O envio só continua depois do vídeo para mandar a thumbnail.
    if (ativa.tipo === "envio" && g.youtubeId) return { texto: "Enviando thumbnail", cor: "andamento" };
    return { texto: `${FAZENDO[ativa.tipo]} ${porcento(ativa.progresso)}`, cor: "andamento" };
  }
  if (ativa) return { texto: "Na fila", cor: "andamento" };

  if (g.youtubeId) {
    if (!g.publicarEm) return { texto: "Enviada", cor: "pronta" };
    const agendada = new Date(g.publicarEm) > agora;
    return { texto: agendada ? "Agendada" : "Publicada", cor: "pronta" };
  }
  if (g.arquivoFinal) return { texto: "Pronta para enviar", cor: "atencao" };
  if (!g.bruto) return g.transcrita ? { texto: "Só a transcrição", cor: "neutra" } : null;
  if (revisar) return { texto: "Revisar cortes", cor: "atencao" };
  if (agora.getTime() - new Date(g.gravadaEm).getTime() < SEMANA) {
    return { texto: "Nova", cor: "neutra" };
  }
  return null;
}

export type Passo = "transcricao" | "cortes" | "titulo" | "envio";
export type EstadoDoPasso = "feito" | "andando" | "aberto";

export function passos(g: Gravacao): Record<Passo, EstadoDoPasso> {
  const estado = (feito: boolean, tipo?: Tipo): EstadoDoPasso => {
    const t = tipo && tarefa(g, tipo);
    if (t && t.estado !== "falhou") return "andando";
    return feito ? "feito" : "aberto";
  };
  return {
    transcricao: estado(g.transcrita, "transcricao"),
    cortes: estado(g.arquivoFinal !== null || g.youtubeId !== null, "render"),
    titulo: estado(g.titulo.trim() !== ""),
    envio: estado(g.youtubeId !== null, "envio"),
  };
}
