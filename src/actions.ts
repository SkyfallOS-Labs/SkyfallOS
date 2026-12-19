export type Action =
  | { kind: "open"; app: string }
  | { kind: "overlay"; text: string }
  | { kind: "full_screen" }
  | { kind: "wait_change" }
  | { kind: "drag"; x: number; y: number; to_x: number; to_y: number }
  | { kind: "click"; x: number; y: number }
  | { kind: "multi_click"; x: number; y: number; count: number }
  | { kind: "type" | "ask" | "done"; text: string }
  | { kind: "mark"; x: number; y: number; text: string }
  | { kind: "key"; key: string }
  | { kind: "scroll"; delta: number }
  | { kind: "read_text" }
  | { kind: "search_page"; query: string; offset: number; notes: string }
  | {
      kind: "draw";
      id: string;
      style: "card" | "label" | "highlight";
      x: number;
      y: number;
      w: number;
      h: number;
      text: string;
      live: string;
      follow: string;
    }
  | { kind: "erase"; id: string };

export function describe(action: Action) {
  switch (action.kind) {
    case "open":
      return "Abrir " + action.app;
    case "wait_change":
      return "Aguardando mudança na tela";
    case "full_screen":
      return "Ver a tela inteira";
    case "drag":
      return "Arrastar a partir do ponto destacado";
    case "click":
      return "Clicar no ponto destacado";
    case "search_page":
      return action.query
        ? "Buscando “" + action.query + "” na página"
        : "Lendo a página";
    case "read_text":
      return "Lendo o texto da página";
    case "draw":
      return action.live ? "Ao vivo: " + action.live : "Desenhando na tela";
    case "erase":
      return "Apagando da tela";
    case "multi_click":
      return action.count === 2 ? "Selecionar a palavra" : "Selecionar a linha";
    case "key":
      return "Pressionar " + action.key;
    case "scroll":
      return action.delta > 0 ? "Rolar para cima" : "Rolar para baixo";
    case "type":
      return "Digitar “" + action.text + "”";
    default:
      return action.text;
  }
}

export function intent(prompt: string) {
  const command = prompt
    .trim()
    .replace(/^(?:please|por favor)[, ]+/i, "")
    .replace(/[.!?]+$/, "");
  if (
    /^(?:(?:please )?(?:make (?:me )?a list of|list|show)(?: my)? notes|(?:liste|mostre|faça uma lista (?:de|das)) (?:as )?(?:minhas )?notas)$/i.test(
      command,
    )
  )
    return { kind: "notes" } as const;
  const greeting = command
    .toLowerCase()
    .replace(/[,.!?]/g, "")
    .trim();
  if (
    /^(?:(?:hey|hi|hello)(?: skyfall)? ?)?(?:can you hear me|are you hearing me|do you hear me|are you hear me|are you there|you hear me)$/.test(
      greeting,
    ) ||
    /^(hi|hello|hey)( skyfall)?$/.test(greeting)
  )
    return {
      kind: "overlay",
      text: "Yes, I can hear you. How can I help?",
    } as const;
  if (
    /^(?:(?:oi|olá|ola|alô)(?: skyfall)? ?)?(?:(?:você |voce |cê )?(?:tá |está |ta |esta |consegue )?(?:me ouvir|me ouvindo|me escutar|me escutando|me ouve))$/.test(
      greeting,
    ) ||
    /^(oi|olá|ola|alô)( skyfall)?$/.test(greeting)
  )
    return {
      kind: "overlay",
      text: "Sim, estou ouvindo. Como posso ajudar?",
    } as const;
  const card = command.match(
    /^(?:type|show|write|display|put|digite|digita|escreva|escreve|mostre|mostra|exiba|coloque)\s+(.+?)\s+(?:on (?:the |my )?(?:screen|overlay)|na (?:minha )?tela|no overlay)(?: (?:com fundo preto|with (?:a )?black background))?$/i,
  );
  if (card)
    return {
      kind: "overlay",
      text: card[1].replace(/^["“']|["”']$/g, ""),
    } as const;
  if (
    /^(?:limpar tela|limpe a tela|clear screen|clear overlay|limpar overlay)$/i.test(
      command,
    )
  )
    return { kind: "clear" } as const;
  if (
    /^(?:parar? (?:o )?ditado|encerrar? (?:o )?ditado|fim do ditado|stop dictation|stop taking notes|pare de anotar)$/i.test(
      command,
    )
  )
    return { kind: "end" } as const;
  if (
    /^(?:abr[aei]|abra|open|iniciar?|come[cç][ae]).*(?:bloco de notas?|editor de texto|textedit|notepad|ditado|dictation|taking notes)/i.test(
      command,
    ) &&
    !/(?:escreva|digite|write|type)\s+.+/i.test(command)
  )
    return { kind: "note" } as const;
  const app = command
    .replace(/^(?:hey |oi )?skyfall[, ]+/i, "")
    .replace(
      /^(?:(?:can|could|would) you|(?:você |voce )?(?:pode|consegue))\s+/i,
      "",
    )
    .replace(
      /(?:[, ]+(?:pra mim|para mim|por favor|for me|please|então|entao|agora|aí|ai|now|then))+$/i,
      "",
    )
    .match(
      /^(?:please )?(?:launch|start|open|abra|abre|abrir|inicie)\s+(?:(?:o|a|the) )?(?:(?:aplicativo|app|programa) )?([\p{L}\d .-]{1,60})$/iu,
    );
  if (app && !/\s(?:e|and|para|to)\s/i.test(app[1])) {
    const aliases: Record<string, string> = {
      calculadora: "Calculator",
      notas: "Notes",
      calendário: "Calendar",
      "ajustes do sistema": "System Settings",
      fotos: "Photos",
      chrome: "Google Chrome",
      brave: "Brave Browser",
    };
    return {
      kind: "open",
      app: aliases[app[1].toLowerCase()] ?? app[1],
    } as const;
  }
  return { kind: "agent" } as const;
}

/** Polite acknowledgements that need no action or answer. */
export function filler(text: string) {
  const words = text
    .toLowerCase()
    .replace(/[^\p{L}\s]/gu, " ")
    .trim()
    .split(/\s+/)
    .join(" ");
  return /^(?:(?:muito )?obrigad[oa]|valeu|beleza|ok(?:ay)?|tá bom|ta bom|certo|entendi|show|legal|perfeito|thanks?|thank you(?: so much)?|got it|cool|great|nice|all right|alright)(?: (?:(?:muito )?obrigad[oa]|valeu|beleza|ok(?:ay)?|thanks?|thank you|skyfall))*$/.test(
    words,
  );
}

/** Starts by contradicting or stopping what Skyfall is doing. */
export function correction(text: string) {
  return /^(?:não|nao|no|nope|espera|peraí|pera|wait|para|pare|stop|cancela|cancel)\b/i.test(
    text.trim(),
  );
}
