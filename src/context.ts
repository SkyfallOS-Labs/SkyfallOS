export type Turn = { pedido: string; resposta: string; erro?: string };

function terms(text: string) {
  return new Set(text.toLowerCase().match(/[\p{L}\p{N}_]{4,}/gu));
}

// Keep immediate follow-ups intact. Older turns compete on word overlap
// with the current request, then go back into chronological order.
export function contextFor(prompt: string, turns: Turn[]) {
  const keywords = terms(prompt);
  const older = turns
    .slice(0, -2)
    .map((turn, index) => {
      const words = terms(turn.pedido + " " + turn.resposta);
      const score = [...keywords].filter((word) => words.has(word)).length;
      return { turn, index, score };
    })
    .filter((item) => item.score > 0)
    .sort((a, b) => b.score - a.score || b.index - a.index)
    .slice(0, 3)
    .sort((a, b) => a.index - b.index)
    .map(({ turn }) =>
      JSON.stringify({
        pedido: turn.pedido.slice(0, 350),
        resposta: turn.resposta.slice(0, 400),
      }),
    );
  return older.concat(turns.slice(-2).map((turn) => JSON.stringify(turn)));
}
