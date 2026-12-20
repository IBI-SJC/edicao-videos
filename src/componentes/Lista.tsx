import { Settings2 } from "lucide-react";
import type { Gravacao } from "../api";
import { dia, duracao, hora } from "../formato";
import { selo } from "../situacao";

interface Props {
  gravacoes: Gravacao[] | null;
  aberta: number | "ajustes" | null;
  abrir: (qual: number | "ajustes") => void;
}

export function Lista({ gravacoes, aberta, abrir }: Props) {
  return (
    <nav className="lista" aria-label="Gravações">
      <h1>Gravações</h1>
      <ul>
        {gravacoes?.map((g) => (
          <li key={g.id}>
            <Item g={g} aberta={aberta === g.id} abrir={() => abrir(g.id)} />
          </li>
        ))}
        {gravacoes?.length === 0 && (
          <li className="dica">Nenhum vídeo na pasta de gravações. Confira a pasta em Ajustes.</li>
        )}
      </ul>
      <button
        className="lista-ajustes"
        aria-current={aberta === "ajustes"}
        onClick={() => abrir("ajustes")}
      >
        <Settings2 /> Irmãos, visitantes e prompts
      </button>
    </nav>
  );
}

function Item({ g, aberta, abrir }: { g: Gravacao; aberta: boolean; abrir: () => void }) {
  const marca = selo(g);
  const detalhes = [g.culto, g.duracao && duracao(g.duracao), g.pregador].filter(Boolean);
  return (
    <button className="item" aria-current={aberta} onClick={abrir}>
      <span className="item-titulo">
        {dia(g.gravadaEm)} <small>{hora(g.gravadaEm)}</small>
      </span>
      <span className="item-detalhes">{detalhes.join(" · ") || "…"}</span>
      {marca && <span className={`selo ${marca.cor}`}>{marca.texto}</span>}
    </button>
  );
}
