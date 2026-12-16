/** "How life is going, in one line": the server's sentence, shown as it is. */
export function LifeLine({ text }: { text: string }) {
  return <p className="m-0 text-body-lg text-foreground">{text}</p>;
}
