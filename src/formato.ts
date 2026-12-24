import type { Gravacao } from "./api";

/** 46 → "00:46"; 4096 → "1:08:16". */
export function relogio(segundos: number): string {
  const total = Math.max(0, Math.round(segundos));
  const dois = (n: number) => String(n).padStart(2, "0");
  const [h, m, s] = [Math.floor(total / 3600), Math.floor(total / 60) % 60, total % 60];
  return h ? `${h}:${dois(m)}:${dois(s)}` : `${dois(m)}:${dois(s)}`;
}

/** 2353 → "39 min". */
export function duracao(segundos: number): string {
  const minutos = Math.round(segundos / 60);
  if (minutos < 60) return `${minutos} min`;
  return `${Math.floor(minutos / 60)} h ${minutos % 60} min`;
}

/** Como vai para o YouTube: "O objetivo da fé - Distorções da Fé - Ir. Gabriel Augusto". */
export const tituloCompleto = (g: Pick<Gravacao, "titulo" | "sequencia" | "pregador">) =>
  [g.titulo, g.sequencia, g.pregador].map((parte) => parte.trim()).filter(Boolean).join(" - ");

const DIA = new Intl.DateTimeFormat("pt-BR", { weekday: "short", day: "numeric", month: "short" });
const HORA = new Intl.DateTimeFormat("pt-BR", { hour: "2-digit", minute: "2-digit" });

/** "dom., 27 de set." */
export const dia = (data: string | Date) => DIA.format(new Date(data));
export const hora = (data: string | Date) => HORA.format(new Date(data));

/** Data local no formato dos campos de data e hora: "2026-12-27" e "19:00". */
export function camposDeData(data: Date): { data: string; hora: string } {
  const local = new Date(data.getTime() - data.getTimezoneOffset() * 60_000).toISOString();
  return { data: local.slice(0, 10), hora: local.slice(11, 16) };
}
