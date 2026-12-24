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
    const quais = [g.bruto && "a gravação bruta", g.arquivoFinal && "o vídeo final"].filter(Boolean);
    const certeza = await ask(
      `Vou apagar ${quais.join(" e ")}, sem passar pela lixeira. O vídeo continua no YouTube, e a transcrição, neste aplicativo.`,
      { title: "Apagar do computador?", kind: "warning", okLabel: "Apagar", cancelLabel: "Cancelar" },
    );
    if (certeza) await tentar(() => api.apagarVideos(g.id));
  }

  if (render?.estado === "falhou") {
    return (
      <div className="nota erro">
        <span>{render.erro}</span>
        {g.bruto ? (
          <button className="texto" onClick={tentarDeNovo}>Tentar de novo</button>
        ) : (
          <button className="texto" onClick={() => tentar(() => api.cancelar(g.id, "render"))}>
            Dispensar aviso
          </button>
        )}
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
  if (!g.arquivoFinal && !g.bruto) return null;
  return (
    <div className="video-final">
      <p className="dica">
        {g.arquivoFinal?.split("\\").pop() ??
          (g.youtubeId
            ? "O vídeo final já foi apagado do computador."
            : "Aprove os cortes para gerar o vídeo final.")}
      </p>
      <div className="linha">
        {g.arquivoFinal && (
          <button onClick={() => tentar(() => api.mostrarFinal(g.id))}><FolderOpen /> Mostrar na pasta</button>
        )}
        {g.bruto && (
          <button onClick={refazer}><Scissors /> {g.arquivoFinal ? "Mudar os cortes" : "Ir para os cortes"}</button>
        )}
        {g.youtubeId && <button onClick={apagar}><Trash2 /> Apagar do computador</button>}
      </div>
    </div>
  );
}
