import { ask } from "@tauri-apps/plugin-dialog";
import { FolderOpen, LoaderCircle, Scissors, Trash2 } from "lucide-react";
import { api, type Gravacao } from "../api";
import { useTentar } from "../avisos";
import { porcento, tarefa } from "../situacao";

interface Props {
  g: Gravacao;
  refazer: () => void;
  tentarDeNovo: () => void;
}

/** O vídeo renderizado, ou o andamento dele, embaixo do player. */
export function VideoFinal({ g, refazer, tentarDeNovo }: Props) {
  const tentar = useTentar();
  const render = tarefa(g, "render");

  async function apagar() {
    const certeza = await ask(
      "O vídeo final será apagado do computador, sem passar pela lixeira. A gravação bruta continua guardada.",
      { title: "Apagar o vídeo final?", kind: "warning", okLabel: "Apagar", cancelLabel: "Cancelar" },
    );
    if (certeza) await tentar(() => api.apagarFinal(g.id));
  }

  if (render?.estado === "falhou") {
    return (
      <div className="nota erro">
        <span>{render.erro}</span>
        <button className="texto" onClick={tentarDeNovo}>Tentar de novo</button>
      </div>
    );
  }
  if (render) {
    return (
      <div className="nota coluna">
        <div className="linha">
          <LoaderCircle className="girando" />
          <span>
            {render.estado === "fila"
              ? "O vídeo entra em renderização assim que a tarefa atual der a vez."
              : `Renderizando ${porcento(render.progresso)}. Enquanto isso, prepare o título.`}
          </span>
          <button className="texto" onClick={() => tentar(() => api.cancelar(g.id, "render"))}>
            Cancelar
          </button>
        </div>
        <progress value={render.progresso} />
      </div>
    );
  }
  if (!g.arquivoFinal) {
    return (
      <div className="nota">
        <span>
          {g.youtubeId ? "O vídeo final já foi apagado do computador." : "Aprove os cortes para gerar o vídeo final."}
        </span>
        {!g.youtubeId && <button className="texto" onClick={refazer}>Ir para os cortes</button>}
      </div>
    );
  }
  return (
    <div className="video-final">
      <p className="dica">{g.arquivoFinal.split("\\").pop()}</p>
      <div className="linha">
        <button onClick={() => tentar(() => api.mostrarFinal(g.id))}><FolderOpen /> Mostrar na pasta</button>
        <button onClick={refazer}><Scissors /> Mudar os cortes</button>
        {g.youtubeId && <button onClick={apagar}><Trash2 /> Apagar vídeo final</button>}
      </div>
    </div>
  );
}
