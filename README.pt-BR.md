# Skyfall

[English](README.md) · **Português**

Uma barra de voz móvel para macOS. O Skyfall pode abrir aplicativos, interagir com o monitor selecionado, criar notas por ditado e desenhar uma camada transparente que deixa os cliques passarem.

**macOS 14+ · Tauri 2 · Rust · TypeScript · MIT**

[Baixe a prévia para macOS e consulte as instruções de instalação](https://github.com/SkyfallOS-Labs/SkyfallOS/releases/tag/v0.1.0-preview.2)

## Primeiros comandos

Abra os ajustes, cole sua chave e escolha **Salvar e ouvir**. Permita o acesso ao microfone. As barras da ilha acompanham sua voz. Diga **“Oi, você está me ouvindo?”**. Após a transcrição, o Skyfall responde na tela. Essa saudação dispensa captura de tela.

A barra reconhece uma pausa de cerca de 0,54 segundo, transcreve a fala, executa o pedido e volta a escutar. Aguarde as barras pararem antes da próxima frase. Diga **“parar”** ou pressione **⌘ ⇧ K** para interromper. Clique no microfone para retomar. Clique na estrela da barra de menus ou pressione **⌘ ⇧ Espaço** para mostrar ou ocultar a ilha. Ao ocultar, o Skyfall interrompe a escuta e cancela a tarefa atual. Clique com o botão direito na estrela para encerrar o app.

Arraste a onda sonora com a ilha recolhida. Em **Ajustes → Ilha e atalhos**, centralize a ilha, altere os atalhos ou desative a abertura ao iniciar o Mac. A versão de distribuição em Aplicativos habilita essa opção no primeiro uso. No login, o Skyfall abre oculto e com o microfone desligado. Os atalhos e o início automático são salvos na hora.

Em **Provedor**, escolha GPT, Claude, Gemini ou **Outro** para uma conexão personalizada. Em **Modelo de IA**, escolha uma opção como GPT-6 Luna, Codex ou Claude Opus. Codex usa a API Responses da OpenAI. Claude e Gemini usam suas interfaces compatíveis com Chat Completions. Você precisa de acesso ao modelo pela API. A voz continua na OpenAI por padrão. Confira a chave e o endereço de transcrição em **Voz e conexões avançadas**.

| Pedido | Resultado esperado |
| --- | --- |
| Abra a calculadora | Abre o aplicativo localmente, sem captura de tela. |
| Liste minhas notas | Exibe até 12 títulos do app Notas. |
| Confira o erro no código que está na tela | Envia uma imagem do monitor para análise e mostra a resposta. |
| Abra o bloco de notas e anote o que eu falar | Cria um documento no Editor de Texto. Cada frase seguinte vira um parágrafo. |
| Fim do ditado | Mantém o documento aberto e volta ao modo de comandos. |
| Digite hello no Slack | Ativa o Slack e usa visão para localizar o campo de mensagem. Confira a conversa aberta antes de começar. |
| Mostre onde fica a busca | O modelo pode indicar um ponto com um círculo e uma legenda. |

A ilha pede confirmação para cada clique, arraste, rolagem, digitação, atalho ou abertura de app propostos pelo modelo, mesmo no modo **Automático**. Confira a prévia e o ponto destacado. O botão branco com ✓ permite uma ação. O × cancela a tarefa. O pedido expira em 60 segundos. O Skyfall confere novamente a janela em primeiro plano antes de controlar o Mac, mas o conteúdo dela ainda pode mudar.

O modo **Automático** vem ativado para leitura, espera e desenhos. Desative-o para revisar essas etapas também. Comandos locais diretos, como abrir um app pelo nome e ditar no Editor de Texto, continuam separados das ações do modelo. Cada tarefa visual pausa após 12 passos. O agente recebe até dez pedidos anteriores e seus resultados para interpretar referências na conversa. Abra **Atividade** nos ajustes para consultar o histórico.

## Configuração

| Serviço | Endpoint padrão | Modelo inicial |
| --- | --- | --- |
| Visão | https://api.openai.com/v1/chat/completions | gpt-6-luna |
| Voz | https://api.openai.com/v1/audio/transcriptions | gpt-transcribe |

Escolha um provedor compatível com Chat Completions multimodal e respostas JSON. A transcrição aceita um endpoint multipart que receba WAV e retorne um campo de texto chamado `text`. Cada serviço aceita sua própria chave. Se os dois endereços têm a mesma origem, a voz pode reutilizar a chave de visão. HTTP é aceito apenas em loopback.

Peça “resuma os comentários carregados” ou “destaque o primeiro comentário sobre áudio”. O Skyfall lê o documento via Acessibilidade sem selecionar nem copiar o conteúdo. Pode usar descrições de imagens e a captura da tela. Alguns apps expõem apenas parte do texto. A busca local é literal e ignora maiúsculas. Cada leitura envia ao provedor até 6.000 caracteres ou oito trechos com contexto. Os passos seguintes mantêm a última leitura e anotações. Comentários ainda não carregados e respostas recolhidas exigem navegação. O Skyfall pode arrastar controles em linha reta e observar mudanças por até quatro segundos por espera. Dos últimos dez turnos, envia os dois mais recentes e até três trechos com palavras em comum com o pedido.

Destaques com detalhes visuais suficientes acompanham movimentos horizontais ou verticais. Enquanto houver rastreamento, o Skyfall captura a tela localmente a cada 350 ms aproximadamente, inclusive após a tarefa. Essas amostras não são registradas nem enviadas ao provedor. Se perder o alvo, o destaque some até reencontrá-lo. Alvos sem detalhes ficam fixos. Limpe a tela ou pare a escuta para encerrar o rastreamento.

O app roda localmente. O provedor de transcrição recebe o áudio após cada pausa detectada ou ao completar 45 segundos de fala. O provedor de visão recebe o comando, o contexto recente, as ações da tarefa e um JPEG do monitor selecionado ou de um recorte por passo visual. As janelas do Skyfall são excluídas da captura. As chamadas saem diretamente do Rust. O Skyfall guarda as chaves, os modelos e os endereços nas Chaves do macOS. O painel mostra se existe uma chave salva. Para apagá-la, use **Remover chaves salvas**. As capturas e o histórico podem aparecer nos registros locais. O Skyfall não impõe cota semanal. Cada serviço aplica seus preços, limites e políticas de retenção. Interromper uma tarefa pode deixar chamadas já enviadas na fatura.

### Permissões do Mac

Em **Ajustes do Sistema → Privacidade e Segurança**, permita Microfone para falar, Gravação de Tela para compartilhar o monitor, Acessibilidade para executar cliques e teclas e Automação para controlar o Editor de Texto e o Notas. Confira o estado em **Ajustes do Skyfall → Gravação de Tela**. Você também pode clicar em **Compartilhar monitor pelo macOS** e selecionar uma tela no seletor do sistema. O app testa uma captura local, descarta a imagem e usa a seleção durante a sessão. Na primeira abertura o Skyfall pede Gravação de Tela e Acessibilidade. Reinicie o app se o sistema solicitar. Sem Gravação de Tela, o agente continua funcionando sem ver o monitor: abre apps, digita e usa atalhos no app em primeiro plano, mas não clica. Se uma versão anterior continuar autorizada e o app indicar acesso pendente, remova a entrada antiga em Privacidade e Segurança e adicione a cópia instalada de Skyfall.app.

Em **Monitor para visão e respostas**, escolha uma tela por vez. Arrastar a ilha não altera essa escolha. A barra e a camada de desenhos podem acompanhar os Spaces em tela cheia do macOS. O agente interrompe a tarefa se a tela selecionada mudar de posição ou for desconectada. Se o mesmo app tiver janelas em vários monitores, clique primeiro na janela desejada. O Skyfall bloqueia a digitação quando a Acessibilidade indica que a janela em foco está em outro monitor. Jogos em modo exclusivo e vídeos protegidos podem restringir a exibição ou a captura. Cada tarefa visual usa imagens sucessivas. O app mantém até quatro trechos de áudio pendentes e oito comandos transcritos na fila. Parar cancela as solicitações pendentes e limpa a fila.

## Desenvolvimento

A compilação padrão usa assinatura ad hoc. Para manter uma identidade estável entre instalações locais, assine cada pacote com o mesmo certificado Apple Development.

```sh
codesign --force --sign "Apple Development" --options runtime --timestamp=none --entitlements src-tauri/Entitlements.plist src-tauri/target/debug/bundle/macos/Skyfall.app
```

Use Node 22, pnpm 10, Rust estável e Xcode com as ferramentas de linha de comando.

```sh
pnpm install --frozen-lockfile
pnpm tauri dev
```

Para gerar o aplicativo local, execute `pnpm tauri build --debug --bundles app`. Abra `src-tauri/target/debug/bundle/macos/Skyfall.app`.

```sh
pnpm typecheck
pnpm test
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
```

Contribuições seguem Git Flow. Abra uma branch `feature/*` a partir de `develop`. A branch `main` recebe as versões publicadas.

[Licença MIT](LICENSE)

## Diagnóstico

O Skyfall guarda um registro local para entender o que o agente fez. Nada sai do Mac e as chaves nunca são gravadas.

- `~/Library/Logs/Skyfall/agent.log` é o índice legível: tarefas, passos, ações, voz ouvida e ruído descartado.
- `~/Library/Logs/Skyfall/tasks/<data>-<pedido>/` guarda uma pasta por tarefa, mantendo as 40 mais recentes:
  - `step-NN.jpg` mostra exatamente a imagem enviada ao modelo em cada passo.
  - `final.jpg` mostra a tela depois da tarefa.
  - `events.jsonl` traz um evento por linha: o pedido e o contexto enviados, a resposta bruta do modelo, os tokens usados, cada ação com o ponto real na tela e na imagem, o resultado e o tempo, e o foco depois da ação (app, janela, papel do elemento e início do texto).

O registro pode conter trechos do que estava na tela. Apague a pasta quando quiser.

