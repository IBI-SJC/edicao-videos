import { type FormEvent, type ReactNode, useRef, useState } from "react";
import { ask, open } from "@tauri-apps/plugin-dialog";
import { Check, LoaderCircle, Pencil, Plus, Trash2, X } from "lucide-react";
import { api, type Cadastro, type Config, type Cores, type DadosDeAjustes, type Pessoa } from "../api";
import { useTentar } from "../avisos";
import { comTitulo, emOrdem, VAZIA } from "../componentes/Pregador";
import { Thumbnail } from "../componentes/Thumbnail";

const MODELOS = [
  ["claude-opus-5-5", "Claude Opus 5.5 (recomendado)"],
  ["claude-sonnet-5-5", "Claude Sonnet 5.5 (metade do custo)"],
  ["claude-haiku-5-5", "Claude Haiku 5.5 (o mais barato)"],
];
const PAGINA_DE_CHAVES = "https://platform.claude.com/keys/api-keys";
const PAGINA_DE_CREDITOS = "https://platform.claude.com/spending/billing";
const MODO_PESSOAL = "https://console.cloud.google.com/auth/overview/personal";
const API_DO_YOUTUBE = "https://console.cloud.google.com/apis/library/youtube.googleapis.com";
const VIDEOS = [{ name: "Vídeos", extensions: ["mp4", "mov", "mkv"] }];
/** Cores oferecidas a quem entra no cadastro: as primeiras que ninguém usa. */
const PARES: Cores[] = [
  ["#e0566b", "#b03a63"],
  ["#dd9a2b", "#b5701e"],
  ["#2f8f9d", "#2b5c8a"],
  ["#ee7fb4", "#cf5a9a"],
  ["#a9764f", "#7d5540"],
  ["#5b7fd6", "#2f4fa3"],
];

interface Props {
  dados: DadosDeAjustes;
  recarregar: () => Promise<unknown>;
}

export function TelaAjustes({ dados, recarregar }: Props) {
  const tentar = useTentar();
  const { config } = dados;

  const agir = async (acao: () => Promise<unknown>) => {
    const certo = await tentar(acao);
    await recarregar();
    return certo;
  };
  const salvar = (campos: Partial<Config>) => agir(() => api.salvarConfig({ ...config, ...campos }));

  return (
    <main className="ajustes">
      <h2>Ajustes</h2>

      <Secao
        titulo="Irmãos e pastores"
        dica="Aparecem na escolha do pregador e no fim do título. Cada um tem as suas cores na thumbnail."
      >
        <Pessoas cadastro="pregadores" pessoas={dados.pregadores} agir={agir} />
      </Secao>
      <Secao titulo="Visitantes" dica="Registro à parte, para quem prega de vez em quando.">
        <Pessoas cadastro="visitantes" pessoas={dados.visitantes} agir={agir} />
        <CoresDosVisitantes
          salvas={config.coresVisitantes}
          salvar={(coresVisitantes) => salvar({ coresVisitantes })}
        />
      </Secao>

      <Secao
        titulo="Prompt dos cortes"
        dica={'Como a IA decide onde a mensagem começa e termina. Para testar uma mudança, abra uma gravação já transcrita e clique em "Sugerir de novo".'}
      >
        <Prompt
          salvo={config.promptCortes}
          padrao={dados.promptCortesPadrao}
          salvar={(promptCortes) => salvar({ promptCortes })}
        />
      </Secao>
      <Secao
        titulo="Prompt do título"
        dica="Como a IA escreve a primeira parte do título. A sequência e o pregador entram sozinhos."
      >
        <Prompt
          salvo={config.promptTitulo}
          padrao={dados.promptTituloPadrao}
          salvar={(promptTitulo) => salvar({ promptTitulo })}
        />
      </Secao>

      <Secao titulo="Claude" dica="Só o texto da transcrição é enviado. Sem a chave, os cortes e o título são manuais.">
        <ChaveClaude tem={dados.temChaveClaude} agir={agir} />
        <label>
          Modelo
          <select value={config.modeloIa} onChange={(e) => salvar({ modeloIa: e.target.value })}>
            {MODELOS.map(([id, nome]) => <option key={id} value={id}>{nome}</option>)}
          </select>
        </label>
      </Secao>

      <Secao titulo="YouTube" dica="Os vídeos sempre sobem como privados.">
        <Youtube canal={config.canal} temCredencial={dados.temCredencialGoogle} agir={agir} />
      </Secao>

      <Secao
        titulo="Pastas e vinhetas"
        dica="A gravação bruta é apagada quando o vídeo fica pronto, e o vídeo pronto, depois do envio ao YouTube. As transcrições continuam guardadas."
      >
        <Caminho rotulo="Gravações do OBS" valor={config.pastaGravacoes} pasta
          escolher={(pastaGravacoes) => salvar({ pastaGravacoes })} />
        <Caminho rotulo="Vídeos prontos" valor={config.pastaFinais} pasta
          escolher={(pastaFinais) => salvar({ pastaFinais })} />
        <Caminho rotulo="Vinheta de abertura" valor={config.vinhetaAbertura}
          escolher={(vinhetaAbertura) => salvar({ vinhetaAbertura })} />
        <Caminho rotulo="Vinheta de fechamento" valor={config.vinhetaFechamento}
          escolher={(vinhetaFechamento) => salvar({ vinhetaFechamento })} />
        <label>
          Crossfade com as vinhetas
          <select
            value={config.transicao}
            onChange={(e) => salvar({ transicao: Number(e.target.value) })}
          >
            {[0.5, 1, 1.5, 2].map((s) => (
              <option key={s} value={s}>{s.toLocaleString("pt-BR")} s</option>
            ))}
          </select>
        </label>
      </Secao>
    </main>
  );
}

function Secao({ titulo, dica, children }: { titulo: string; dica?: string; children: ReactNode }) {
  return (
    <section>
      <div>
        <h3>{titulo}</h3>
        {dica && <p className="dica">{dica}</p>}
      </div>
      <div className="campos">{children}</div>
    </section>
  );
}

type Agir = (acao: () => Promise<unknown>) => Promise<boolean>;

function Pessoas({ cadastro, pessoas, agir }: { cadastro: Cadastro; pessoas: Pessoa[]; agir: Agir }) {
  const [edicao, setEdicao] = useState<Pessoa | null>(null);
  const livres = PARES.find(([cor]) => !pessoas.some((p) => p.cores?.[0] === cor)) ?? PARES[0];
  const editar = (p: Pessoa) =>
    setEdicao(cadastro === "pregadores" ? { ...p, cores: p.cores ?? livres } : p);

  async function salvar(evento: FormEvent) {
    evento.preventDefault();
    if (edicao && (await agir(() => api.salvarPessoa(cadastro, edicao)))) setEdicao(null);
  }
  async function remover(p: Pessoa) {
    const certeza = await ask(
      `${comTitulo(p)} deixa de aparecer na escolha do pregador. As gravações já preenchidas não mudam.`,
      { title: "Remover do cadastro?", okLabel: "Remover", cancelLabel: "Cancelar" },
    );
    if (certeza) await agir(() => api.removerPessoa(cadastro, p.id!));
  }

  const formulario = edicao && (
    <form className="linha" onSubmit={salvar}>
      <select
        aria-label="Tratamento"
        value={edicao.titulo}
        onChange={(e) => setEdicao({ ...edicao, titulo: e.target.value as Pessoa["titulo"] })}
      >
        <option value="Ir">Ir.</option>
        <option value="Pr">Pr.</option>
      </select>
      <input
        aria-label="Nome"
        placeholder="Nome e sobrenome"
        required
        autoFocus
        value={edicao.nome}
        onChange={(e) => setEdicao({ ...edicao, nome: e.target.value })}
      />
      <button className="icone" aria-label="Salvar"><Check /></button>
      <button type="button" className="icone" aria-label="Cancelar" onClick={() => setEdicao(null)}><X /></button>
      {edicao.cores && (
        <EscolherCores cores={edicao.cores} mudar={(cores) => setEdicao({ ...edicao, cores })} />
      )}
    </form>
  );
  return (
    <>
      <ul className="pessoas">
        {emOrdem(pessoas).map((p) => (
          <li key={p.id}>
            {edicao?.id === p.id ? formulario : (
              <>
                {p.cores && <i className="amostra" style={{ background: degrade(p.cores) }} />}
                <span>{comTitulo(p)}</span>
                <button className="icone" aria-label={`Editar ${p.nome}`} onClick={() => editar(p)}><Pencil /></button>
                <button className="icone" aria-label={`Remover ${p.nome}`} onClick={() => remover(p)}><Trash2 /></button>
              </>
            )}
          </li>
        ))}
      </ul>
      {edicao?.id === null ? formulario : (
        <button className="texto" onClick={() => editar(VAZIA)}><Plus /> Cadastrar</button>
      )}
    </>
  );
}

const degrade = ([esquerda, direita]: Cores) => `linear-gradient(to right, ${esquerda}, ${direita})`;

/** As duas cores do fundo, ao lado de como a thumbnail fica com elas. */
function EscolherCores({ cores, mudar }: { cores: Cores; mudar: (cores: Cores) => void }) {
  return (
    <div className="cores">
      <Thumbnail titulo="Título da mensagem" sequencia="" cores={cores} />
      {["Cor da esquerda", "Cor da direita"].map((rotulo, i) => (
        <label key={rotulo}>
          {rotulo}
          <input
            type="color"
            value={cores[i]}
            onChange={(e) => mudar(cores.with(i, e.target.value) as Cores)}
          />
        </label>
      ))}
    </div>
  );
}

function CoresDosVisitantes({ salvas, salvar }: { salvas: Cores; salvar: (cores: Cores) => unknown }) {
  const [cores, setCores] = useState(salvas);
  return (
    <div>
      <p className="dica">Cores da thumbnail, as mesmas para todos os visitantes.</p>
      <EscolherCores cores={cores} mudar={setCores} />
      {String(cores) !== String(salvas) && (
        <button className="principal" onClick={() => salvar(cores)}>Salvar cores</button>
      )}
    </div>
  );
}

/** Texto longo com botão de salvar, que só aparece quando algo mudou. */
function Texto(props: { rotulo: string; salvo: string; salvar: (texto: string) => unknown; linhas?: number; children?: ReactNode }) {
  const [texto, setTexto] = useState(props.salvo);
  const [visto, setVisto] = useState(props.salvo);
  if (visto !== props.salvo) {
    setVisto(props.salvo);
    setTexto(props.salvo);
  }
  return (
    <label>
      {props.rotulo}
      <textarea rows={props.linhas ?? 3} value={texto} onChange={(e) => setTexto(e.target.value)} />
      <span className="linha">
        {texto !== props.salvo && (
          <button className="principal" onClick={() => props.salvar(texto)}>Salvar</button>
        )}
        {props.children}
      </span>
    </label>
  );
}

function Prompt(props: { salvo: string | null; padrao: string; salvar: (prompt: string | null) => unknown }) {
  const { salvo, padrao, salvar } = props;
  return (
    <Texto
      rotulo="Instruções"
      linhas={12}
      salvo={salvo ?? padrao}
      // Igual ao padrão é o mesmo que não ter mudado nada.
      salvar={(texto) => salvar(texto.trim() === padrao.trim() || !texto.trim() ? null : texto)}
    >
      {salvo !== null && <button className="texto" onClick={() => salvar(null)}>Restaurar padrão</button>}
    </Texto>
  );
}

/** Passo a passo, fechado até alguém precisar dele. */
function Guia({ titulo, children }: { titulo: string; children: ReactNode }) {
  return (
    <details className="guia">
      <summary>{titulo}</summary>
      <ol>{children}</ol>
    </details>
  );
}

function Link({ para, children }: { para: string; children: ReactNode }) {
  const tentar = useTentar();
  return (
    <button type="button" className="texto" onClick={() => tentar(() => api.abrirEndereco(para))}>
      {children}
    </button>
  );
}

function ChaveClaude({ tem, agir }: { tem: boolean; agir: Agir }) {
  const [chave, setChave] = useState("");
  if (tem) {
    return (
      <div className="linha">
        <span className="selo pronta">Chave cadastrada</span>
        <button className="texto" onClick={() => agir(() => api.salvarChaveClaude(""))}>Remover</button>
      </div>
    );
  }
  return (
    <>
      <Guia titulo="Como criar a chave">
        <li>Abra a <Link para={PAGINA_DE_CHAVES}>página de chaves</Link> e entre, ou crie a conta.</li>
        <li>
          Clique em "Create key". Em "Linked account", escolha o seu nome; em "Scope", um workspace, e
          não "Organization".
        </li>
        <li>Copie a chave, que só aparece uma vez, e cole aqui embaixo.</li>
        <li>
          Coloque créditos em <Link para={PAGINA_DE_CREDITOS}>Billing</Link>. Cada pregação custa alguns
          centavos de dólar. Quem assina o Claude Max, Ultra ou Team pode usar os créditos mensais do
          plano: resgate em claude.ai, em "Settings" e depois "Billing".
        </li>
      </Guia>
      <form
        onSubmit={async (e) => {
          e.preventDefault();
          if (await agir(() => api.salvarChaveClaude(chave))) setChave("");
        }}
      >
        <label>
          Chave da API
          <span className="linha">
            <input
              type="password"
              placeholder="sk-ant-…"
              autoComplete="off"
              required
              value={chave}
              onChange={(e) => setChave(e.target.value)}
            />
            <button className="principal">Salvar</button>
          </span>
        </label>
      </form>
    </>
  );
}

function Youtube({ canal, temCredencial, agir }: { canal: string | null; temCredencial: boolean; agir: Agir }) {
  const [esperando, setEsperando] = useState(false);
  const tentativa = useRef(0);

  async function importar() {
    const arquivo = await open({ filters: [{ name: "Credencial do Google", extensions: ["json"] }] });
    if (arquivo) await agir(() => api.importarCredencialGoogle(arquivo));
  }
  async function conectar() {
    const esta = ++tentativa.current;
    setEsperando(true);
    await agir(() =>
      api.conectarYoutube().catch((erro) => {
        if (esta === tentativa.current) throw erro;
      }),
    );
    if (esta === tentativa.current) setEsperando(false);
  }
  /** A aba do navegador pode ter sido fechada: libera o botão para tentar de novo. */
  function desistir() {
    tentativa.current++;
    setEsperando(false);
  }

  if (canal) {
    return (
      <div className="linha">
        <span className="selo pronta">Conectado a {canal}</span>
        <button className="texto" onClick={() => agir(api.desconectarYoutube)}>Desconectar</button>
      </div>
    );
  }
  return (
    <>
      <Guia titulo="Como criar a credencial">
        <li>
          Com a conta Google do canal, abra o <Link para={MODO_PESSOAL}>modo pessoal do Google Cloud</Link>.
          Só essa conta poderá conectar depois.
        </li>
        <li>
          Crie o projeto, escolha "Desktop app" (app para computador), aceite os termos e clique em
          "Continue".
        </li>
        <li>Em "OAuth client created", clique em "Download JSON". Essa janela não aparece de novo.</li>
        <li>
          No mesmo projeto, ative a <Link para={API_DO_YOUTUBE}>YouTube Data API v3</Link>.
        </li>
        <li>Importe aqui embaixo o arquivo baixado e conecte o canal.</li>
      </Guia>
      <ol className="ligar">
        <li>
          <span>Importe a credencial do Google Cloud (arquivo JSON).</span>
          {temCredencial && <span className="selo pronta">Importada</span>}
          <button onClick={importar}>{temCredencial ? "Trocar" : "Importar"}</button>
        </li>
        <li>
          <span>Entre com a conta do canal no navegador.</span>
          {esperando && <button className="texto" onClick={desistir}>Cancelar</button>}
          <button className="principal" disabled={!temCredencial || esperando} onClick={conectar}>
            {esperando && <LoaderCircle className="girando" />}
            {esperando ? "Esperando o navegador…" : "Conectar canal"}
          </button>
        </li>
      </ol>
    </>
  );
}

function Caminho(props: { rotulo: string; valor: string; pasta?: boolean; escolher: (caminho: string) => unknown }) {
  const { rotulo, valor, pasta, escolher } = props;
  async function procurar() {
    const opcoes = pasta ? { directory: true } : { filters: VIDEOS };
    const caminho = await open({ ...opcoes, defaultPath: valor || undefined });
    if (caminho) await escolher(caminho);
  }
  return (
    <div className="caminho">
      <span>{rotulo}</span>
      <code title={valor}>{valor || "não encontrada"}</code>
      <button onClick={procurar}>Escolher</button>
    </div>
  );
}
