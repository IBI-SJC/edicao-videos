import { type ReactNode, useEffect, useRef, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import { ask } from "@tauri-apps/plugin-dialog";
import { Check, ChevronRight, LoaderCircle } from "lucide-react";
import { api, type Campo, type DadosDeAjustes, type Gravacao, type Ponta, type Trecho } from "../api";
import { useTentar } from "../avisos";
import { Cortes } from "../componentes/Cortes";
import { Pregador } from "../componentes/Pregador";
import { Publicar } from "../componentes/Publicar";
import { Transcricao } from "../componentes/Transcricao";
import { VideoFinal } from "../componentes/VideoFinal";
import { dia, duracao, hora } from "../formato";
import { type Passo, passos, tarefa } from "../situacao";

const PASSOS: [Passo, string][] = [
  ["transcricao", "Transcrição"],
  ["cortes", "Cortes"],
  ["titulo", "Título"],
  ["envio", "Envio"],
];
const CULTOS = ["Matutino", "Evangelístico", "Oração"];

interface Props {
  g: Gravacao;
  ajustes: DadosDeAjustes;
  recarregarAjustes: () => Promise<unknown>;
  preencher: (campo: Campo, valor: string) => Promise<boolean>;
  trocar: (campos: Partial<Gravacao>) => void;
  abrirAjustes: () => void;
}

export function TelaGravacao(props: Props) {
  const { g, ajustes, recarregarAjustes, preencher, trocar, abrirAjustes } = props;
  const tentar = useTentar();
  const video = useRef<HTMLVideoElement>(null);
  const [tempo, setTempo] = useState(0);
  const [semPlayer, setSemPlayer] = useState("");
  const [ponta, setPonta] = useState<Ponta>("inicio");
  const [publicando, setPublicando] = useState(
    Boolean(g.arquivoFinal || g.youtubeId || tarefa(g, "render")),
  );
  const { trechos, volume } = useTranscricao(g);

  // Renderizar de novo troca o arquivo sem trocar o nome. A versão muda quando
  // a renderização termina, para o player não mostrar o vídeo antigo.
  const renderizando = tarefa(g, "render") !== undefined;
  const [final, setFinal] = useState({ renderizando, versao: Date.now() });
  if (final.renderizando !== renderizando) setFinal({ renderizando, versao: Date.now() });

  // Na hora de publicar, o que interessa conferir é o vídeo pronto.
  const pronto = publicando && !renderizando ? g.arquivoFinal : null;
  const endereco = pronto ? `${convertFileSrc(pronto)}?${final.versao}` : convertFileSrc(g.arquivo);
  const estados = passos(g);

  function irPara(t: number) {
    if (video.current) video.current.currentTime = t;
    setTempo(t);
  }

  /** Guarda o corte e leva o vídeo até ele. */
  const cortar = (ponta: Ponta, guardar: () => Promise<number>) =>
    tentar(async () => {
      const corte = await guardar();
      trocar({ [ponta]: corte });
      irPara(corte);
    });

  async function aprovar() {
    if (g.youtubeId) {
      const certeza = await ask(
        "Este vídeo já foi enviado. A nova versão precisará de outro envio, e a antiga continua no YouTube até você apagá-la por lá.",
        { title: "Renderizar de novo?", okLabel: "Renderizar", cancelLabel: "Cancelar" },
      );
      if (!certeza) return;
    }
    if (await tentar(() => api.renderizar(g.id))) setPublicando(true);
  }

  return (
    <main className="gravacao">
      <header>
        <div className="cabecalho">
          <h2>
            {dia(g.gravadaEm)} <small>{hora(g.gravadaEm)}{g.duracao && ` · ${duracao(g.duracao)}`}</small>
          </h2>
          <label>
            Culto
            <input
              list="cultos"
              value={g.culto}
              placeholder="Nome do culto"
              onChange={(e) => preencher("culto", e.target.value)}
            />
            <datalist id="cultos">
              {CULTOS.map((c) => <option key={c} value={c} />)}
            </datalist>
          </label>
          <Pregador
            valor={g.pregador}
            ajustes={ajustes}
            recarregarAjustes={recarregarAjustes}
            escolher={(nome) => preencher("pregador", nome)}
          />
        </div>
        <nav className="trilha" aria-label="Etapas">
          {PASSOS.map(([passo, nome], i) => {
            const daPublicacao = passo === "titulo" || passo === "envio";
            return (
              <Etapa
                key={passo}
                estado={estados[passo]}
                atual={daPublicacao === publicando}
                primeira={i === 0}
                abrir={() => setPublicando(daPublicacao)}
              >
                {nome}
              </Etapa>
            );
          })}
        </nav>
      </header>
      <div className="colunas">
        <section>
          <video
            key={endereco}
            ref={video}
            src={endereco}
            controls
            preload="metadata"
            onTimeUpdate={(e) => setTempo(e.currentTarget.currentTime)}
            onError={() => setSemPlayer(endereco)}
          />
          {semPlayer === endereco && (
            <div className="nota atencao">
              O player não abre este formato de vídeo. A transcrição, os cortes e a renderização
              funcionam assim mesmo.
            </div>
          )}
          {publicando ? (
            <VideoFinal g={g} refazer={() => setPublicando(false)} tentarDeNovo={aprovar} />
          ) : (
            <Cortes
              g={g}
              volume={volume}
              video={video}
              tempo={tempo}
              ponta={ponta}
              escolherPonta={setPonta}
              irPara={irPara}
              mover={(ponta, t) => cortar(ponta, () => api.moverCorte(g.id, ponta, t))}
              aprovar={aprovar}
            />
          )}
        </section>
        <section>
          {publicando ? (
            <Publicar g={g} ajustes={ajustes} preencher={preencher} abrirAjustes={abrirAjustes} />
          ) : (
            <Transcricao
              g={g}
              trechos={trechos}
              tempo={tempo}
              ponta={ponta}
              temChave={ajustes.temChaveClaude}
              abrirAjustes={abrirAjustes}
              ouvir={(t) => {
                irPara(t);
                video.current?.play();
              }}
              cortar={(frase) => cortar(ponta, () => api.cortarNaFrase(g.id, ponta, frase))}
            />
          )}
        </section>
      </div>
    </main>
  );
}

function Etapa(props: {
  estado: "feito" | "andando" | "aberto";
  atual: boolean;
  primeira: boolean;
  abrir: () => void;
  children: ReactNode;
}) {
  return (
    <>
      {!props.primeira && <ChevronRight className="seta" />}
      <button className={props.estado} aria-current={props.atual ? "step" : undefined} onClick={props.abrir}>
        {props.estado === "feito" && <Check />}
        {props.estado === "andando" && <LoaderCircle className="girando" />}
        {props.children}
      </button>
    </>
  );
}

/** Frases e volume da gravação, buscados de novo conforme as partes ficam prontas. */
function useTranscricao(g: Gravacao) {
  const [trechos, setTrechos] = useState<Trecho[] | null>(null);
  const [volume, setVolume] = useState<Uint8Array>(new Uint8Array());
  const andamento = tarefa(g, "transcricao");
  const temVolume = volume.length > 0;

  useEffect(() => {
    let valido = true;
    api.trechos(g.id).then((t) => valido && setTrechos(t));
    if (!temVolume) api.volume(g.id).then((v) => valido && setVolume(v));
    return () => {
      valido = false;
    };
  }, [g.id, g.transcrita, g.sugestao, andamento?.progresso, andamento?.estado, temVolume]);

  return { trechos, volume };
}
