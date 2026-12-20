import { useState } from "react";
import { CalendarClock, CircleCheck, ExternalLink, LoaderCircle, Lock, Sparkles, Upload } from "lucide-react";
import { api, type Campo, type DadosDeAjustes, type Gravacao } from "../api";
import { useTentar } from "../avisos";
import { camposDeData, dia, hora } from "../formato";
import { porcento, tarefa } from "../situacao";

const LIMITE = 100;

interface Props {
  g: Gravacao;
  ajustes: DadosDeAjustes;
  preencher: (campo: Campo, valor: string) => Promise<boolean>;
  abrirAjustes: () => void;
}

export function Publicar({ g, ajustes, preencher, abrirAjustes }: Props) {
  const tentar = useTentar();
  const [agendar, setAgendar] = useState(g.publicarEm !== null);
  const [quando, setQuando] = useState(() => camposDeData(g.publicarEm ? new Date(g.publicarEm) : amanha()));
  const envio = tarefa(g, "envio");
  const enviando = envio !== undefined && envio.estado !== "falhou";

  if (g.youtubeId) return <Enviado g={g} />;

  const tamanho = [...`${g.titulo.trim()} - ${g.pregador}`].length;
  const data = new Date(`${quando.data}T${quando.hora}`);
  const falta = oQueFalta();

  function oQueFalta(): string | null {
    if (!ajustes.config.canal) return "Conecte o canal do YouTube em Ajustes.";
    if (!g.arquivoFinal || tarefa(g, "render")) return "O envio libera quando o vídeo final ficar pronto.";
    if (!g.pregador) return "Escolha o pregador, no alto da tela.";
    if (!g.titulo.trim()) return "Escreva o título.";
    if (tamanho > LIMITE) return "O título passou do limite do YouTube.";
    if (agendar && !(data > new Date())) return "Escolha um horário no futuro.";
    return null;
  }

  // Sem <form>: apertar Enter num campo não pode enviar o vídeo.
  return (
    <div className="publicar">
      <h3>Publicar no YouTube</h3>
      <fieldset disabled={enviando}>
        <label htmlFor="titulo">Título</label>
        <div className="titulo">
          <textarea
            id="titulo"
            rows={1}
            value={g.titulo}
            placeholder="Ideia central da mensagem"
            onChange={(e) => preencher("titulo", e.target.value.replace(/\s*\n\s*/g, " "))}
          />
          <span>{` - ${g.pregador || "pregador"}`}</span>
        </div>
        <p className={`dica ${tamanho > LIMITE ? "erro" : ""}`}>{tamanho} de {LIMITE} caracteres</p>
        <Sugestoes g={g} temChave={ajustes.temChaveClaude} escolher={(t) => preencher("titulo", t)} />

        <label htmlFor="descricao">Descrição</label>
        <textarea
          id="descricao"
          rows={4}
          value={g.descricao}
          onChange={(e) => preencher("descricao", e.target.value)}
        />

        <span className="rotulo">Visibilidade</span>
        <label className="opcao">
          <input type="radio" name="visibilidade" checked={!agendar} onChange={() => setAgendar(false)} />
          <Lock /> Manter privado
        </label>
        <label className="opcao">
          <input type="radio" name="visibilidade" checked={agendar} onChange={() => setAgendar(true)} />
          <CalendarClock /> Agendar publicação
        </label>
        {agendar && (
          <div className="linha agenda">
            <input
              type="date"
              aria-label="Dia"
              value={quando.data}
              onChange={(e) => setQuando({ ...quando, data: e.target.value })}
            />
            <input
              type="time"
              aria-label="Hora"
              value={quando.hora}
              onChange={(e) => setQuando({ ...quando, hora: e.target.value })}
            />
          </div>
        )}
      </fieldset>

      {envio?.estado === "falhou" && <div className="nota erro"><span>{envio.erro}</span></div>}
      {enviando ? (
        <div className="nota coluna">
          <div className="linha">
            <LoaderCircle className="girando" />
            <span>{envio.estado === "fila" ? "Na fila para enviar" : `Enviando ${porcento(envio.progresso)}`}</span>
            <button className="texto" onClick={() => tentar(() => api.cancelar(g.id, "envio"))}>
              Cancelar
            </button>
          </div>
          <progress value={envio.progresso} />
        </div>
      ) : (
        <div className="linha enviar">
          <span className="dica">
            {falta ?? (agendar
              ? `Sobe privado em ${ajustes.config.canal} e fica público ${dia(data)}, às ${hora(data)}.`
              : `Sobe privado em ${ajustes.config.canal}.`)}
            {!ajustes.config.canal && (
              <> <button className="texto" onClick={abrirAjustes}>Abrir ajustes</button></>
            )}
          </span>
          <button
            className="principal"
            disabled={falta !== null}
            onClick={() => tentar(() => api.enviar(g.id, agendar ? data.toISOString() : null))}
          >
            <Upload /> {envio ? "Tentar de novo" : "Enviar vídeo"}
          </button>
        </div>
      )}
    </div>
  );
}

function amanha() {
  const data = new Date();
  data.setDate(data.getDate() + 1);
  data.setHours(19, 0, 0, 0);
  return data;
}

function Sugestoes(props: { g: Gravacao; temChave: boolean; escolher: (titulo: string) => void }) {
  const { g, temChave, escolher } = props;
  const tentar = useTentar();
  const pensando = g.pensando.includes("titulo");
  if (!temChave) return null;
  return (
    <div className="sugestoes">
      {g.opcoes.slice(0, 6).map((titulo) => (
        <button
          key={titulo}
          aria-pressed={titulo === g.titulo}
          onClick={() => escolher(titulo)}
        >
          {titulo}
        </button>
      ))}
      {pensando ? (
        <span className="dica"><LoaderCircle className="girando" /> O Claude está lendo a mensagem…</span>
      ) : (
        <button
          className="texto"
          disabled={!g.transcrita}
          title={g.transcrita ? undefined : "Disponível quando a transcrição terminar"}
          onClick={() => tentar(() => api.sugerir(g.id, "titulo"))}
        >
          <Sparkles /> {g.opcoes.length ? "Sugerir outros" : "Sugerir títulos"}
        </button>
      )}
      {!pensando && g.avisoIa && <p className="dica erro">{g.avisoIa}</p>}
    </div>
  );
}

function Enviado({ g }: { g: Gravacao }) {
  const tentar = useTentar();
  const data = g.publicarEm && new Date(g.publicarEm);
  return (
    <div className="centro">
      <CircleCheck className="grande pronta" />
      <h3>{g.titulo} - {g.pregador}</h3>
      <p className="dica">
        {!data && "O vídeo está no YouTube como privado. Para publicar, mude a visibilidade no YouTube Studio."}
        {data && data > new Date() && `O vídeo está privado e fica público ${dia(data)}, às ${hora(data)}.`}
        {data && data <= new Date() && `O vídeo ficou público ${dia(data)}, às ${hora(data)}.`}
      </p>
      <button className="principal" onClick={() => tentar(() => api.abrirNoStudio(g.id))}>
        <ExternalLink /> Abrir no YouTube Studio
      </button>
    </div>
  );
}
