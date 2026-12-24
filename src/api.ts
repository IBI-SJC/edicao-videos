import { invoke } from "@tauri-apps/api/core";

export type Tipo = "transcricao" | "render" | "envio";
export type Pedido = "cortes" | "titulo";
export type Ponta = "inicio" | "fim";
export type Campo = "culto" | "pregador" | "titulo" | "sequencia" | "textoThumb" | "descricao";
export type Cadastro = "pregadores" | "visitantes";
/** O degradê da thumbnail, da esquerda para a direita: "#rrggbb". */
export type Cores = [string, string];

export interface Tarefa {
  tipo: Tipo;
  estado: "fila" | "rodando" | "falhou";
  erro: string | null;
  /** De 0 a 1. */
  progresso: number;
}

export interface Ponto {
  tempo: number;
  confianca: "alta" | "media" | "baixa";
  motivo: string;
}

export interface Gravacao {
  id: number;
  arquivo: string;
  gravadaEm: string;
  duracao: number | null;
  culto: string;
  /** Como vai no título: "Ir. Victor Ferro". */
  pregador: string;
  transcrita: boolean;
  sugestao: Record<Ponta, Ponto | null> | null;
  avisoIa: string | null;
  inicio: number | null;
  fim: number | null;
  titulo: string;
  opcoes: string[];
  /** Nome da sequência de mensagens; vazio quando ela é avulsa. */
  sequencia: string;
  /** Vazio usa o próprio título. */
  textoThumb: string;
  descricao: string;
  arquivoFinal: string | null;
  publicarEm: string | null;
  youtubeId: string | null;
  /** O vídeo que está no YouTube já recebeu uma thumbnail deste aplicativo. */
  thumbEnviada: boolean;
  tarefas: Tarefa[];
  /** A gravação bruta está na pasta e ainda pode ser usada. */
  bruto: boolean;
  /** Vídeos que já deviam ter sido apagados, mas estão abertos em outro programa. */
  presos: string[];
  gravando: boolean;
  pensando: Pedido[];
}

export interface Trecho {
  inicio: number;
  fim: number;
  texto: string;
}

export interface Pessoa {
  id: number | null;
  titulo: "Ir" | "Pr";
  nome: string;
  /** `null` usa as cores dos visitantes. */
  cores: Cores | null;
}

export interface Config {
  pastaGravacoes: string;
  pastaFinais: string;
  vinhetaAbertura: string;
  vinhetaFechamento: string;
  transicao: number;
  modeloIa: string;
  promptCortes: string | null;
  promptTitulo: string | null;
  coresVisitantes: Cores;
  canal: string | null;
}

export interface DadosDeAjustes {
  config: Config;
  promptCortesPadrao: string;
  promptTituloPadrao: string;
  temChaveClaude: boolean;
  temCredencialGoogle: boolean;
  pregadores: Pessoa[];
  visitantes: Pessoa[];
}

export interface Progresso {
  gravacao: number;
  tipo: Tipo;
  valor: number;
}

export const api = {
  listar: () => invoke<Gravacao[]>("listar_gravacoes"),
  medirDuracao: (id: number) => invoke<number | null>("medir_duracao", { id }),
  trechos: (id: number) => invoke<Trecho[]>("trechos", { id }),
  volume: async (id: number) => new Uint8Array(await invoke<ArrayBuffer>("volume", { id })),
  cortarNaFrase: (id: number, ponta: Ponta, frase: number) =>
    invoke<number>("cortar_na_frase", { id, ponta, frase }),
  moverCorte: (id: number, ponta: Ponta, tempo: number) =>
    invoke<number>("mover_corte", { id, ponta, tempo }),
  /** Devolve a descrição quando ela muda junto com o culto. */
  preencher: (id: number, campo: Campo, valor: string) =>
    invoke<string | null>("preencher", { id, campo, valor }),
  transcrever: (id: number) => invoke<void>("transcrever", { id }),
  sugerir: (id: number, pedido: Pedido) => invoke<void>("sugerir", { id, pedido }),
  renderizar: (id: number) => invoke<void>("renderizar", { id }),
  /** A imagem é a thumbnail, em PNG, como endereço `data:`. */
  enviar: (id: number, publicarEm: string | null, imagem: string) =>
    invoke<void>("enviar", { id, publicarEm, imagem }),
  enviarThumbnail: (id: number, imagem: string) => invoke<void>("enviar_thumbnail", { id, imagem }),
  salvarThumbnail: (id: number, imagem: string) => invoke<void>("salvar_thumbnail", { id, imagem }),
  cancelar: (id: number, tipo: Tipo) => invoke<void>("cancelar", { id, tipo }),
  apagarVideos: (id: number) => invoke<void>("apagar_videos", { id }),
  mostrarFinal: (id: number) => invoke<void>("mostrar_final", { id }),
  abrirNoStudio: (id: number) => invoke<void>("abrir_no_studio", { id }),
  abrirEndereco: (url: string) => invoke<void>("abrir_endereco", { url }),
  ajustes: () => invoke<DadosDeAjustes>("ajustes"),
  salvarConfig: (config: Config) => invoke<void>("salvar_config", { config }),
  salvarPessoa: (cadastro: Cadastro, pessoa: Pessoa) =>
    invoke<void>("salvar_pessoa", { cadastro, pessoa }),
  removerPessoa: (cadastro: Cadastro, id: number) =>
    invoke<void>("remover_pessoa", { cadastro, id }),
  salvarChaveClaude: (chave: string) => invoke<void>("salvar_chave_claude", { chave }),
  importarCredencialGoogle: (arquivo: string) =>
    invoke<void>("importar_credencial_google", { arquivo }),
  conectarYoutube: () => invoke<void>("conectar_youtube"),
  desconectarYoutube: () => invoke<void>("desconectar_youtube"),
};
