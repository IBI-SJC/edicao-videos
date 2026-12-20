import { type PointerEvent, useEffect, useRef, useState } from "react";
import type { Ponta } from "../api";
import { relogio } from "../formato";

/** Segundos visíveis em volta do corte. */
const JANELA = 24;
const BARRA = 3;

interface Props {
  volume: Uint8Array;
  centro: number;
  inicio: number | null;
  fim: number | null;
  ponta: Ponta;
  tempo: number;
  irPara: (tempo: number) => void;
  mover: (tempo: number) => Promise<unknown>;
}

/** O som em volta do corte. Arrastar o marcador muda o corte; clicar, o vídeo. */
export function Onda({ volume, centro, inicio, fim, ponta, tempo, irPara, mover }: Props) {
  const tela = useRef<HTMLCanvasElement>(null);
  const [largura, setLargura] = useState(0);
  const [arrastando, setArrastando] = useState<number | null>(null);
  const de = centro - JANELA / 2;
  const salvo = ponta === "inicio" ? inicio : fim;
  const corte = arrastando ?? salvo;
  const x = (t: number) => ((t - de) / JANELA) * largura;

  useEffect(() => {
    const observador = new ResizeObserver(([item]) => setLargura(item.contentRect.width));
    observador.observe(tela.current!);
    return () => observador.disconnect();
  }, []);

  useEffect(() => {
    const canvas = tela.current!;
    const altura = canvas.clientHeight;
    const escala = window.devicePixelRatio;
    canvas.width = largura * escala;
    canvas.height = altura * escala;
    const c = canvas.getContext("2d")!;
    c.scale(escala, escala);
    const cores = getComputedStyle(canvas);
    const [a, b] = ponta === "inicio" ? [corte, fim] : [inicio, corte];
    for (let px = 0; px < largura; px += BARRA) {
      const t = de + (px / largura) * JANELA;
      const ate = de + ((px + BARRA) / largura) * JANELA;
      const pico = Math.max(0, ...volume.subarray(Math.max(0, t * 100), Math.max(0, ate * 100)));
      // Abaixo de 25 dB é silêncio; a fala fica entre 55 e 75.
      const h = Math.max(2, Math.min(1, (pico - 25) / 50) * (altura - 8));
      const fica = (a === null || t >= a) && (b === null || t < b);
      c.fillStyle = cores.getPropertyValue(fica ? "--marca" : "--apagado");
      c.fillRect(px, (altura - h) / 2, BARRA - 1, h);
    }
  }, [volume, largura, de, inicio, fim, corte, ponta]);

  function noTempo(e: PointerEvent<HTMLDivElement>) {
    return de + ((e.clientX - e.currentTarget.getBoundingClientRect().left) / largura) * JANELA;
  }

  return (
    <div
      className="onda"
      onPointerDown={(e) => {
        const perto = corte !== null && Math.abs(x(corte) - x(noTempo(e))) < 12;
        if (!perto) return irPara(Math.max(0, noTempo(e)));
        e.currentTarget.setPointerCapture(e.pointerId);
        setArrastando(corte);
      }}
      onPointerMove={(e) => arrastando !== null && setArrastando(Math.max(0, noTempo(e)))}
      onPointerUp={async () => {
        if (arrastando !== null && arrastando !== salvo) await mover(arrastando);
        setArrastando(null);
      }}
    >
      <canvas ref={tela} />
      {tempo > de && tempo < de + JANELA && <i className="agulha" style={{ left: x(tempo) }} />}
      {corte !== null && (
        <i className="marcador" style={{ left: x(corte) }}>
          <b>{ponta === "inicio" ? "Início" : "Fim"} {relogio(corte)}</b>
        </i>
      )}
    </div>
  );
}
