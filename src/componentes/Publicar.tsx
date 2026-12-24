import { useState } from "react";
import { CalendarClock, CircleCheck, ExternalLink, LoaderCircle, Lock, Sparkles, Upload } from "lucide-react";
import { api, type Campo, type DadosDeAjustes, type Gravacao } from "../api";
import { useTentar } from "../avisos";
import { camposDeData, dia, hora, tituloCompleto } from "../formato";
import { porcento, tarefa } from "../situacao";
import { gerar } from "../thumbnail/desenho";
import { conteudo, EditarThumbnail } from "./Thumbnail";

const LIMITE = 100;

interface Props {
  g: Gravacao;
  ajustes: DadosDeAjustes;
  sequencias: string[];
  preencher: (campo: Campo, valor: string) => Promise<boolean>;
  abrirAjustes: () => void;
}

export function Publicar({ g, ajustes, sequencias, preencher, abrirAjustes }: Props) {
  const tentar = useTentar();
  const [agendar, setAgendar] = useState(g.publicarEm !== null);
  const [quando, setQuando] = useState(() => camposDeData(g.publicarEm ? new Date(g.publicarEm) : amanha()));
  const envio = tarefa(g, "envio");
  const enviando = envio !== undefined && envio.estado !== "falhou";

  if (g.youtubeId) return <Enviado g={g} ajustes={ajustes} preencher={preencher} />;

  const tamanho = [...tituloCompleto(g)].length;
  const sufixo = tituloCompleto({ ...g, titulo: "", pregador: g.pregador || "pregador" });
  const data = new Date(`${quando.data}T${quando.hora}`);
  const falta = oQueFalta();

  function oQueFalta(): string | null {
    if (!ajustes.config.canal) return "Conecte o canal do YouTube em Ajustes.";
    if (!g.arquivoFinal && !g.bruto) return "O vídeo final não está mais no computador.";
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
          <span>- {sufixo}</span>
        </div>
        <p className={`dica ${tamanho > LIMITE ? "erro" : ""}`}>{tamanho} de {LIMITE} caracteres</p>
        <Sugestoes g={g} temChave={ajustes.temChaveClaude} escolher={(t) => preencher("titulo", t)} />

        <label htmlFor="sequencia">Sequência</label>
        <input
          id="sequencia"
          list="sequencias"
          value={g.sequencia}
          placeholder="Só se a mensagem for parte de uma"
          onChange={(e) => preencher("sequencia", e.target.value)}
        />
        <datalist id="sequencias">
          {sequencias.map((s) => <option key={s} value={s} />)}
        </datalist>

        <EditarThumbnail g={g} ajustes={ajustes} preencher={preencher} />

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
            {falta ??
              `Sobe privado em ${ajustes.config.canal}${agendar ? ` e fica público ${dia(data)}, às ${hora(data)}` : ""}. Depois do envio, o vídeo final é apagado do computador.`}
            {!ajustes.config.canal && (
              <> <button className="texto" onClick={abrirAjustes}>Abrir ajustes</button></>
            )}
          </span>
          <button
            className="principal"
            disabled={falta !== null}
            onClick={() =>
              tentar(async () => {
                const imagem = await gerar(conteudo(g, ajustes));
                await api.enviar(g.id, agendar ? data.toISOString() : null, imagem);
              })
            }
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

function Enviado({ g, ajustes, preencher }: Pick<Props, "g" | "ajustes" | "preencher">) {
  const tentar = useTentar();
  const data = g.publicarEm && new Date(g.publicarEm);
  // O vídeo já subiu: o envio que ainda existir é só o da thumbnail.
  const envio = tarefa(g, "envio");
  const enviando = envio !== undefined && envio.estado !== "falhou";
  const render = tarefa(g, "render");
  const renderizando = render !== undefined && render.estado !== "falhou";
  return (
    <div className="publicar">
      <div className="enviado">
        <CircleCheck className="grande pronta" />
        <h3>{tituloCompleto(g)}</h3>
        <p className="dica">
          {!data && "O vídeo está no YouTube como privado. Para publicar, mude a visibilidade no YouTube Studio."}
          {data && data > new Date() && `O vídeo está privado e fica público ${dia(data)}, às ${hora(data)}.`}
          {data && data <= new Date() && `O vídeo ficou público ${dia(data)}, às ${hora(data)}.`}
        </p>
        <button className="principal" onClick={() => tentar(() => api.abrirNoStudio(g.id))}>
          <ExternalLink /> Abrir no YouTube Studio
        </button>
      </div>
      <fieldset disabled={enviando}>
        <EditarThumbnail g={g} ajustes={ajustes} preencher={preencher} />
      </fieldset>
      {envio?.estado === "falhou" && <div className="nota erro"><span>{envio.erro}</span></div>}
      <div className="linha enviar">
        {g.thumbEnviada && !envio && (
          <span className="dica">O vídeo já tem uma thumbnail enviada por aqui.</span>
        )}
        {envio && (
          <button className="texto" onClick={() => tentar(() => api.cancelar(g.id, "envio"))}>
            {enviando ? "Cancelar" : "Dispensar aviso"}
          </button>
        )}
        <button
          disabled={enviando || renderizando}
          onClick={() =>
            tentar(async () => api.enviarThumbnail(g.id, await gerar(conteudo(g, ajustes))))
          }
        >
          {enviando ? <LoaderCircle className="girando" /> : <Upload />}
          {enviando ? "Enviando a thumbnail" : g.thumbEnviada ? "Trocar thumbnail" : "Enviar thumbnail"}
        </button>
      </div>
    </div>
  );
}
