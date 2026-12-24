import { memo, useEffect, useMemo, useRef } from "react";
import { Captions, LoaderCircle, MicOff, Sparkles } from "lucide-react";
import { api, type Gravacao, type Ponta, type Trecho } from "../api";
import { useTentar } from "../avisos";
import { relogio } from "../formato";
import { porcento, tarefa } from "../situacao";

/** O corte cai na pausa vizinha, e não exatamente no tempo da frase. */
const FOLGA = 0.5;

interface Props {
  g: Gravacao;
  /** `null` até chegarem do banco. */
  trechos: Trecho[] | null;
  tempo: number;
  ponta: Ponta;
  temChave: boolean;
  abrirAjustes: () => void;
  ouvir: (tempo: number) => void;
  cortar: (frase: number) => void;
}

export function Transcricao(props: Props) {
  const { g, tempo, ponta } = props;
  const trechos = props.trechos ?? [];
  const lista = useRef<HTMLOListElement>(null);
  const primeira = trechos.findIndex((t) => g.inicio === null || t.fim > g.inicio + FOLGA);
  const ultima = trechos.findLastIndex((t) => g.fim === null || t.inicio < g.fim - FOLGA);
  // Os tempos são os da gravação bruta: não servem para o vídeo final.
  const atual = g.bruto ? trechos.findLastIndex((t) => t.inicio <= tempo) : -1;
  const alvo = ponta === "inicio" ? primeira : ultima;

  useEffect(() => {
    lista.current?.children[alvo]?.scrollIntoView({ block: "center" });
  }, [alvo, trechos.length > 0]);

  // As frases só mudam quando a transcrição muda; as ações, a cada desenho.
  const acoes = useRef(props);
  acoes.current = props;
  const { ouvir, cortar } = useMemo(
    () => ({
      ouvir: (t: number) => acoes.current.ouvir(t),
      cortar: (i: number) => acoes.current.cortar(i),
    }),
    [],
  );

  if (!props.trechos) return null;
  if (trechos.length === 0) return <SemTranscricao g={g} />;
  return (
    <div className="transcricao">
      <Andamento {...props} />
      <ol ref={lista}>
        {trechos.map((t, i) => (
          <Frase
            key={`${t.inicio}-${i}`}
            i={i}
            trecho={t}
            fora={i < primeira || i > ultima || primeira < 0}
            marca={
              i === primeira && g.inicio !== null ? "inicio" : i === ultima && g.fim !== null ? "fim" : ""
            }
            atual={i === atual}
            soLeitura={!g.bruto}
            falta={!g.transcrita && i > 0 && t.inicio - trechos[i - 1].fim > 60}
            ouvir={ouvir}
            cortar={cortar}
          />
        ))}
      </ol>
    </div>
  );
}

const Frase = memo(function Frase(props: {
  i: number;
  trecho: Trecho;
  fora: boolean;
  marca: string;
  atual: boolean;
  falta: boolean;
  soLeitura: boolean;
  ouvir: (tempo: number) => void;
  cortar: (i: number) => void;
}) {
  const { i, trecho, fora, marca, atual, falta, soLeitura } = props;
  return (
    <li className={[fora && "fora", marca && `marca-${marca}`, atual && "atual"].filter(Boolean).join(" ")}>
      {falta && <p className="dica falta">O meio ainda está sendo transcrito.</p>}
      {soLeitura ? (
        <>
          <span className="hora">{relogio(trecho.inicio)}</span>
          <span className="frase">{trecho.texto}</span>
        </>
      ) : (
        <>
          <button className="hora" title="Ouvir daqui" onClick={() => props.ouvir(trecho.inicio)}>
            {relogio(trecho.inicio)}
          </button>
          <button className="frase" onClick={() => props.cortar(i)}>{trecho.texto}</button>
        </>
      )}
    </li>
  );
});

/** O que está acontecendo com a transcrição e com as sugestões, e como usar a lista. */
function Andamento({ g, ponta, temChave, abrirAjustes }: Props) {
  const tentar = useTentar();
  const t = tarefa(g, "transcricao");
  // Sem a gravação bruta não há mais o que cortar: fica só o texto, para ler.
  const pensando = g.bruto && g.pensando.includes("cortes");
  const faltaCorte = g.bruto && (g.inicio === null || g.fim === null);
  const aviso = g.bruto && (g.avisoIa ?? (g.transcrita && g.sugestao && faltaCorte
    ? "A IA não achou todos os cortes. Escolha na lista ou peça de novo."
    : null));
  const sugerir = g.bruto && temChave && !pensando && (g.transcrita || g.sugestao || aviso) && (
    <button className="texto" onClick={() => tentar(() => api.sugerir(g.id, "cortes"))}>
      <Sparkles /> {g.sugestao ? "Sugerir de novo" : "Sugerir cortes"}
    </button>
  );
  return (
    <>
      {t?.estado === "falhou" && <Falha g={g} erro={t.erro} />}
      {t && t.estado !== "falhou" && (
        <div className="nota">
          <LoaderCircle className="girando" />
          <span>
            {t.estado === "fila" ? "A transcrição continua em seguida" : "Transcrevendo o restante"} (
            {porcento(t.progresso)}).{g.bruto && " Já dá para ajustar os cortes."}
          </span>
          <button className="texto" onClick={() => tentar(() => api.cancelar(g.id, "transcricao"))}>
            Parar
          </button>
        </div>
      )}
      {!t && !g.transcrita && (
        <div className="nota">
          <span>A transcrição está incompleta.</span>
          <button className="texto" onClick={() => tentar(() => api.transcrever(g.id))}>Continuar</button>
        </div>
      )}
      {pensando && (
        <div className="nota">
          <LoaderCircle className="girando" /> O Claude está procurando o início e o fim da mensagem…
        </div>
      )}
      {!pensando && !temChave && faltaCorte && (
        <div className="nota">
          <span>Para receber sugestões de corte, cadastre a chave do Claude.</span>
          <button className="texto" onClick={abrirAjustes}>Abrir ajustes</button>
        </div>
      )}
      {aviso && sugerir && <div className="nota atencao"><span>{aviso}</span>{sugerir}</div>}
      <div className="linha">
        {g.bruto ? (
          <p className="dica">
            Clique em qualquer frase para mover o <strong>{ponta === "inicio" ? "início" : "fim"}</strong>.
            Clique no horário para ouvir.
          </p>
        ) : (
          <p className="dica">O que está riscado ficou fora do vídeo.</p>
        )}
        {!aviso && sugerir}
      </div>
    </>
  );
}

function SemTranscricao({ g }: { g: Gravacao }) {
  const tentar = useTentar();
  const t = tarefa(g, "transcricao");
  if (t?.estado === "falhou") return <div className="centro"><Falha g={g} erro={t.erro} /></div>;
  if (t) {
    return (
      <div className="centro">
        <LoaderCircle className="girando grande" />
        <h3>
          {t.estado === "fila"
            ? "Na fila para transcrever"
            : g.bruto ? "Transcrevendo o começo e o fim" : "Transcrevendo"}
        </h3>
        <p className="dica">
          {g.bruto ? "Os cortes aparecem" : "O texto aparece"} aqui em alguns minutos. Pode usar o
          computador normalmente.
        </p>
        <button onClick={() => tentar(() => api.cancelar(g.id, "transcricao"))}>Cancelar</button>
      </div>
    );
  }
  if (g.transcrita) {
    return (
      <div className="centro">
        <MicOff className="grande" />
        <h3>Nenhuma fala nesta gravação</h3>
        {g.bruto && (
          <p className="dica">
            Confira no player se o som foi gravado. Para usar o vídeo mesmo assim, leve-o até o
            ponto certo e clique em "Cortar em".
          </p>
        )}
      </div>
    );
  }
  if (!g.bruto) {
    return (
      <div className="centro">
        <Captions className="grande" />
        <h3>Esta gravação ainda não foi transcrita</h3>
        <button onClick={() => tentar(() => api.transcrever(g.id))}>Transcrever</button>
      </div>
    );
  }
  return (
    <div className="centro">
      <Captions className="grande" />
      <h3>Encontrar o início e o fim da mensagem</h3>
      <p className="dica">
        O vídeo é transcrito aqui no computador, começando pelas pontas. Com o texto, a IA sugere
        onde cortar, e você confere.
      </p>
      <button
        className="principal"
        disabled={g.gravando}
        onClick={() => tentar(() => api.transcrever(g.id))}
      >
        Transcrever e sugerir cortes
      </button>
      {g.gravando && <p className="dica">O OBS ainda está gravando este vídeo.</p>}
    </div>
  );
}

function Falha({ g, erro }: { g: Gravacao; erro: string | null }) {
  const tentar = useTentar();
  return (
    <div className="nota erro">
      <span>{erro}</span>
      <button className="texto" onClick={() => tentar(() => api.transcrever(g.id))}>Tentar de novo</button>
    </div>
  );
}
