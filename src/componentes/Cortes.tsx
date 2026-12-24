import { type RefObject, useRef } from "react";
import { MapPin, Play, RotateCcw, Scissors } from "lucide-react";
import type { Gravacao, Ponta } from "../api";
import { duracao, relogio } from "../formato";
import { tarefa } from "../situacao";
import { Onda } from "./Onda";

const PONTAS: [Ponta, string][] = [["inicio", "Início"], ["fim", "Fim"]];
const CONFIANCA = {
  alta: ["Confiança alta", "pronta"],
  media: ["Confiança média", "atencao"],
  baixa: ["Confiança baixa", "erro"],
} as const;
/** Quanto do vídeo tocar ao ouvir um corte, em segundos. */
const AMOSTRA = 5;

interface Props {
  g: Gravacao;
  volume: Uint8Array;
  video: RefObject<HTMLVideoElement | null>;
  tempo: number;
  ponta: Ponta;
  escolherPonta: (ponta: Ponta) => void;
  irPara: (tempo: number) => void;
  mover: (ponta: Ponta, tempo: number) => Promise<unknown>;
  aprovar: () => void;
}

export function Cortes(props: Props) {
  const { g, volume, video, tempo, ponta, escolherPonta, irPara, mover, aprovar } = props;
  const ouvindo = useRef(0);
  const corte = g[ponta];
  const pronta = g.inicio !== null && g.fim !== null;
  const ocupada = tarefa(g, "render")?.estado;

  /** Toca o que fica no vídeo junto ao corte e para sozinho. */
  async function ouvir(corte: number) {
    const v = video.current;
    if (!v) return;
    const [de, ate] = ponta === "inicio" ? [corte, corte + AMOSTRA] : [corte - AMOSTRA, corte];
    v.currentTime = Math.max(0, de);
    await v.play();
    cancelAnimationFrame(ouvindo.current);
    const vigiar = () => {
      if (v.paused) return;
      if (v.currentTime >= ate) v.pause();
      else ouvindo.current = requestAnimationFrame(vigiar);
    };
    vigiar();
  }

  return (
    <div className="cortes">
      <div className="cartoes" role="tablist" aria-label="Corte em edição">
        {PONTAS.map(([p, nome]) => (
          <Cartao
            key={p}
            g={g}
            ponta={p}
            nome={nome}
            ativo={p === ponta}
            escolher={() => {
              escolherPonta(p);
              const t = g[p];
              if (t !== null) irPara(t);
            }}
            voltar={(t) => mover(p, t)}
          />
        ))}
      </div>
      <div className="linha">
        <button disabled={corte === null} onClick={() => mover(ponta, corte! - 1)}>−1 s</button>
        <button disabled={corte === null} onClick={() => mover(ponta, corte! + 1)}>+1 s</button>
        <button disabled={corte === null} onClick={() => ouvir(corte!)}>
          <Play /> Ouvir corte
        </button>
        <button onClick={() => mover(ponta, video.current?.currentTime ?? tempo)}>
          <MapPin /> Cortar em {relogio(tempo)}
        </button>
      </div>
      {volume.length > 0 && (
        <Onda
          volume={volume}
          centro={corte ?? tempo}
          inicio={g.inicio}
          fim={g.fim}
          ponta={ponta}
          tempo={tempo}
          irPara={irPara}
          mover={(t) => mover(ponta, t)}
        />
      )}
      <div className="linha aprovar">
        <span className="dica">
          {pronta
            ? `A mensagem fica com ${duracao(Math.max(0, g.fim! - g.inicio!))}, mais as vinhetas. Com o vídeo pronto, a gravação bruta é apagada.`
            : "Escolha o início e o fim da mensagem."}
        </span>
        <button
          className="principal"
          disabled={!pronta || ocupada === "fila" || ocupada === "rodando"}
          onClick={aprovar}
        >
          <Scissors /> {g.arquivoFinal ? "Renderizar de novo" : "Aprovar cortes"}
        </button>
      </div>
    </div>
  );
}

function Cartao(props: {
  g: Gravacao;
  ponta: Ponta;
  nome: string;
  ativo: boolean;
  escolher: () => void;
  voltar: (tempo: number) => void;
}) {
  const { g, ponta, nome, ativo } = props;
  const corte = g[ponta];
  const sugestao = g.sugestao?.[ponta];
  const mudou = sugestao && corte !== null && Math.abs(corte - sugestao.tempo) > 0.05;
  const [texto, cor] = sugestao ? CONFIANCA[sugestao.confianca] : [];
  return (
    <div className={`cartao ${ativo ? "ativo" : ""}`}>
      <button role="tab" aria-selected={ativo} onClick={props.escolher}>
        <span>{nome}</span>
        <strong>{corte === null ? "--:--" : relogio(corte)}</strong>
        {sugestao && !mudou && <span className={`selo ${cor}`}>{texto}</span>}
        {mudou && <span className="selo neutra">Ajustado por você</span>}
      </button>
      {sugestao && <p title={sugestao.motivo}>{sugestao.motivo}</p>}
      {mudou && (
        <button className="texto" onClick={() => props.voltar(sugestao.tempo)}>
          <RotateCcw /> Voltar para {relogio(sugestao.tempo)}
        </button>
      )}
    </div>
  );
}
