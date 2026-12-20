import { createContext, type ReactNode, useCallback, useContext, useState } from "react";
import { X } from "lucide-react";

/**
 * Faz a ação e mostra o erro na tela se ela falhar. Devolve se deu certo.
 * O que roda de fundo não apaga o aviso que a pessoa ainda está lendo.
 */
type Tentar = (acao: () => Promise<unknown>, deFundo?: boolean) => Promise<boolean>;

const Contexto = createContext<Tentar>(async () => false);
export const useTentar = () => useContext(Contexto);

export function Avisos({ children }: { children: ReactNode }) {
  const [erro, setErro] = useState<string | null>(null);
  const tentar = useCallback<Tentar>(async (acao, deFundo) => {
    if (!deFundo) setErro(null);
    try {
      await acao();
      return true;
    } catch (e) {
      setErro(String(e));
      return false;
    }
  }, []);

  return (
    <Contexto value={tentar}>
      {children}
      {erro && (
        <div className="aviso-flutuante" role="alert">
          <span>{erro}</span>
          <button className="icone" onClick={() => setErro(null)} aria-label="Fechar aviso">
            <X />
          </button>
        </div>
      )}
    </Contexto>
  );
}
