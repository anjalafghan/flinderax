// A fetch stand-in for the reserve cards' tests: GETs answer from `answers` by path, POSTs are recorded.
const realFetch = globalThis.fetch;

export type Post = { url: string; body: unknown; key: string | null };

export function fakeApi(answers: Record<string, unknown>, postAnswer: () => Response = () => new Response("{}", { status: 200 })) {
  const posts: Post[] = [];
  globalThis.fetch = (async (input: RequestInfo | URL, init?: RequestInit) => {
    const url = String(input);
    if (init?.method === "POST") {
      posts.push({ url, body: JSON.parse(String(init.body)), key: new Headers(init.headers).get("Idempotency-Key") });
      return postAnswer();
    }
    const path = url.split("?")[0]!;
    return path in answers ? new Response(JSON.stringify(answers[path]), { status: 200 }) : new Response("{}", { status: 404 });
  }) as unknown as typeof fetch;
  return posts;
}

export function restoreFetch() {
  globalThis.fetch = realFetch;
}
