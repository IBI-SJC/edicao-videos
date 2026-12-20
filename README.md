# Editor de Pregações

Aplicativo para Windows que leva uma pregação gravada no OBS até o YouTube:

1. lista as gravações da pasta de vídeos;
2. transcreve a gravação no próprio computador;
3. sugere onde começa e onde termina a mensagem, e o título;
4. junta as vinhetas com crossfade e renderiza;
5. envia ao YouTube como privado, com data para ficar público se você quiser.

Nada é renderizado nem enviado sem você confirmar, e as gravações brutas nunca são apagadas.

## Instalar

Abra o instalador `Editor de Pregações_0.1.0_x64-setup.exe`. O FFmpeg, o Whisper e o modelo de voz
já vão dentro dele: não é preciso instalar mais nada.

- Windows 10 ou 11, de 64 bits.
- Uns 2 GB livres para instalar, mais o espaço dos vídeos.
- O instalador não tem assinatura digital. Se o Windows disser que protegeu o computador, clique em
  "Mais informações" e depois em "Executar assim mesmo".

## Configurar

Tudo fica em **Irmãos, visitantes e prompts**, no rodapé da lista de gravações. Sem o Claude, os
cortes e o título são manuais; sem o YouTube, o vídeo pronto fica só na pasta.

### Claude

A chave é da API do Claude, que é cobrada à parte, por uso: alguns centavos de dólar por pregação.

1. Abra a [página de chaves](https://platform.claude.com/keys/api-keys) e entre, ou crie a conta.
2. Clique em **Create key**. Em **Linked account**, escolha o seu nome; em **Scope**, um workspace, e
   não **Organization**.
3. Copie a chave, que só aparece uma vez, e cole no aplicativo.
4. Coloque créditos em [Billing](https://platform.claude.com/spending/billing). Quem assina o Claude
   Max, Ultra ou Team pode usar os
   [créditos mensais do plano](https://platform.claude.com/docs/en/about-claude/api-credits-for-subscribers).

Só o texto da transcrição vai para o Claude, nunca o áudio nem o vídeo.

### YouTube

O envio usa um projeto seu no Google Cloud, sem custo. Entre com a conta Google do canal.

1. Abra o [modo pessoal do Google Cloud](https://console.cloud.google.com/auth/overview/personal),
   crie o projeto, escolha **Desktop app** (app para computador), aceite os termos e clique em
   **Continue**.
2. Em **OAuth client created**, clique em **Download JSON**. Essa janela não aparece de novo.
3. No mesmo projeto, ative a
   [YouTube Data API v3](https://console.cloud.google.com/apis/library/youtube.googleapis.com).
4. No aplicativo, importe o arquivo baixado e clique em **Conectar canal**.

No modo pessoal, só a conta que criou o projeto consegue conectar. Se o canal for de uma conta de
marca e o Google responder `client_user_mismatch`, crie outro projeto no modo externo:

1. Na [Google Auth Platform](https://console.cloud.google.com/auth/overview), clique em
   **Get started**, dê um nome e escolha o público **External**.
2. Em **Audience**, clique em **Publish app**. Em modo de teste, o Google desconecta o canal a cada
   7 dias.
3. Em **Clients**, crie um cliente do tipo **Desktop app** e baixe o JSON. Ative a YouTube Data API v3
   e conecte como acima. O Google vai avisar que não verificou o aplicativo: como ele é seu, siga
   pelas opções avançadas do aviso.

### Prompts

Os textos que orientam a IA nos cortes e no título são editáveis, e **Restaurar padrão** traz o
original de volta. Para ver o efeito de uma mudança, abra uma gravação já transcrita e clique em
**Sugerir de novo**, nos cortes, ou em **Sugerir outros**, no título. Os cortes em que você já mexeu
não mudam.

### Vinhetas e pastas

O aplicativo procura as gravações em `Vídeos` e as vinhetas em `Vídeos\Edição`, com os nomes
`VINHETA ABERTURA` e `VINHETA FECHAMENTO`. Se estiverem em outro lugar, escolha em
**Pastas e vinhetas**.

## Usar

1. Escolha a gravação e clique em **Transcrever e sugerir cortes**. O começo e o fim são transcritos
   primeiro, em uns 3 minutos: dá para escolher os cortes sem esperar o resto, que leva uns 12
   minutos numa pregação de 40.
2. Confira o início e o fim. Para mudar, clique em uma frase da transcrição, arraste o marcador na
   onda ou use os botões de um segundo. **Ouvir corte** toca só aquele ponto.
3. Escolha o culto e o pregador, no alto da tela, e clique em **Aprovar cortes**. O vídeo com as
   vinhetas fica em `Vídeos\Youtube`, com nome como `2026-09-27 - Matutino - Ir. Victor Ferro.mp4`.
4. Assista ao resultado, ajuste o título e a descrição, escolha entre manter privado e agendar, e
   clique em **Enviar vídeo**. O nome do pregador entra sozinho no fim do título.

O início é o instante em que a vinheta de abertura termina de sumir, e o fim, aquele em que a de
fechamento começa a aparecer.

Dá para fechar o aplicativo no meio: ao abrir de novo, ele continua de onde parou.

## Levar para outro computador

1. Instale o aplicativo.
2. Copie as duas vinhetas para `Vídeos\Edição`.
3. Cadastre a chave do Claude, importe o mesmo arquivo JSON do Google e conecte o canal. Esses acessos
   ficam no Gerenciador de Credenciais de cada computador.

Irmãos, visitantes, prompts, cortes e transcrições ficam em
`%LOCALAPPDATA%\br.ibisjc.editorpregacoes\banco.sqlite`. Para levá-los também, feche o aplicativo
nos dois computadores e copie esse arquivo para a mesma pasta do outro. Depois, abra o aplicativo e
escolha de novo as pastas e as vinhetas em **Pastas e vinhetas**.

## Desenvolver

Precisa de [Node.js](https://nodejs.org) 22 ou mais novo e do [Rust](https://rustup.rs) com as
ferramentas de C++ do Visual Studio.

```powershell
npm install
npm run dependencias   # baixa o FFmpeg e o modelo de voz (uns 700 MB)
npm run tauri dev
```

| Comando | O que faz |
| --- | --- |
| `npm test` | testes da tela |
| `cargo test --lib`, em `src-tauri` | testes do resto, com FFmpeg de verdade |
| `npm run instalador` | gera o instalador em `src-tauri\target\release\bundle\nsis` |

A variável `EDITOR_PREGACOES_DADOS` aponta para outra pasta de dados, para testar sem mexer nos
verdadeiros.

## Licenças

O código é [MIT](LICENSE). O instalador leva também o FFmpeg (GPL v3) e o Whisper (MIT): veja
[src-tauri/licencas/terceiros.txt](src-tauri/licencas/terceiros.txt).
