import { useEffect, useRef, useState } from "react";

import { SceneArt } from "../keepsakes/Scene";
import type { SceneDef } from "../keepsakes/scene-types";

/** When it appears (the stamp has landed), plays its moment, and leaves. */
const IN = 900;
const PLAY = 1700;
const OUT = 4000;

/** What the date just kept will bring home: shown big, plays its own moment, then flies to Museum. A tap sends it on. */
export function Prize({ scene, onDone }: { scene: SceneDef; onDone: () => void }) {
  const art = useRef<HTMLDivElement>(null);
  const [step, setStep] = useState<"wait" | "in" | "play" | "leave">("wait");
  const done = useRef(onDone);
  useEffect(() => {
    done.current = onDone;
  }, [onDone]);

  useEffect(() => {
    const leave = () => setStep("leave");
    const timers = [setTimeout(() => setStep("in"), IN), setTimeout(() => setStep("play"), PLAY), setTimeout(leave, OUT)];
    // The tap that sends it off is not also a tap on the page under it; nor is the first one, on "It's a date".
    const listen = setTimeout(() => window.addEventListener("pointerdown", leave, { once: true }), IN);
    return () => {
      timers.forEach(clearTimeout);
      clearTimeout(listen);
      window.removeEventListener("pointerdown", leave);
    };
  }, []);

  useEffect(() => {
    if (step !== "leave") return;
    const el = art.current;
    if (!el) return done.current();
    const from = el.getBoundingClientRect();
    // The Museum link on screen: a pill on a phone, a sidebar row on a wide screen.
    const to = [...document.querySelectorAll<HTMLElement>('a[href="/joy/museum"]')].map((a) => a.getBoundingClientRect()).find((r) => r.width > 0);
    const x = Math.min(innerWidth - 20, to ? to.left + to.width / 2 : innerWidth / 2) - (from.left + from.width / 2);
    const y = (to ? to.top + to.height / 2 : 0) - (from.top + from.height / 2);
    const away = el.animate(
      [{ transform: "none" }, { transform: "translateY(16px) scale(1.06)", offset: 0.22 }, { transform: `translate(${x}px, ${y}px) scale(.06) rotate(28deg)`, opacity: 0.4 }],
      { duration: 620, easing: "cubic-bezier(.5,0,.6,1)", fill: "forwards" },
    );
    away.onfinish = () => done.current();
    return () => away.cancel();
  }, [step]);

  if (step === "wait") return null;
  return (
    <div className={`prize${step === "leave" ? " is-leaving" : ""}`} aria-hidden="true">
      <span className="prize-rays" />
      <div className="prize-art" ref={art} style={{ "--arn": scene.vb[2] / scene.vb[3] } as React.CSSProperties}>
        <SceneArt scene={scene} eager turning open={step !== "in"} />
      </div>
      <p className="prize-words">You’ll bring this home</p>
    </div>
  );
}
