// A date picked up out of the scrapbook: its photo, its keepsake to play with, and what we wrote.
import { useEffect, useRef } from "react";
import { Link } from "react-router-dom";
import { useQuery } from "@tanstack/react-query";
import { X } from "lucide-react";

import { Keepsake } from "../../keepsakes/Keepsake";
import { SceneButton } from "../../keepsakes/Scene";
import { keepsakeOf } from "../../keepsakes/made";
import { printOf, thumbOf } from "../../photo";
import { getMonth, yearKeys } from "../api";
import { under } from "../warm";
import { NAMES, type Kept } from "./scrap";

export function Held({ kept, year, onPhotos, onClose }: { kept: Kept | null; year: number; onPhotos: (k: Kept, at: number) => void; onClose: () => void }) {
  const dlg = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const d = dlg.current;
    if (!d) return;
    if (kept && !d.open) {
      if (typeof d.showModal === "function") d.showModal();
      else d.setAttribute("open", "");
    } else if (!kept && d.open) d.close();
  }, [kept]);
  return (
    <dialog ref={dlg} className="bh" aria-label={kept ? `${kept.d.title}, ${kept.d.day}` : "A date"} onClose={onClose} onClick={(e) => e.target === e.currentTarget && e.currentTarget.close()}>
      {kept && <InHand kept={kept} year={year} onPhotos={onPhotos} onClose={() => dlg.current?.close()} />}
    </dialog>
  );
}

function InHand({ kept, year, onPhotos, onClose }: { kept: Kept; year: number; onPhotos: (k: Kept, at: number) => void; onClose: () => void }) {
  const { d, photos } = kept;
  const month = d.href.slice(d.href.lastIndexOf("/") + 1);
  // The note is on the month's own page; the rest is already here.
  const q = useQuery({ queryKey: yearKeys.month(String(year), month), queryFn: () => getMonth(String(year), month), retry: false });
  const entry = q.data?.entries.find((e) => e.slip_key === d.slip_key && e.day === d.day && e.visit === d.visit);
  const scene = keepsakeOf(d.made, d.slip_key, d.visit);
  const cover = photos[0];
  return (
    <div className="bh-in">
      <button type="button" className="bh-close" aria-label="Put it back" onClick={onClose}>
        <X aria-hidden className="h-5 w-5" />
      </button>
      <div className={`bh-table${cover ? " has-photo" : ""}`}>
        {cover && (
          <button type="button" className="bh-photo" aria-label={photos.length > 1 ? `See all ${photos.length} photos from ${d.title}` : `Open the photo from ${d.title}`} onClick={() => onPhotos(kept, 0)}>
            <span className="y-tape y-tape-dot" aria-hidden="true" />
            <img src={printOf(cover.url)} alt={`Photo from ${d.title}, ${d.day}`} width={480} height={600} style={under(cover.url)} />
            {photos.length > 1 && <span className="bh-count">{photos.length} photos</span>}
          </button>
        )}
        <div className="bh-thing" style={{ "--arn": scene ? scene.vb[2] / scene.vb[3] : 1.6 } as React.CSSProperties}>
          {scene ? <SceneButton scene={scene} what={`${d.title}, ${d.day}`} /> : <Keepsake d={d} no={1} />}
        </div>
      </div>
      {photos.length > 1 && (
        <ul className="bh-more" aria-label={`The other photos from ${d.title}`}>
          {photos.slice(1).map((p, i) => (
            <li key={p.id}>
              <button type="button" aria-label={`Open photo ${i + 2} of ${photos.length}`} onClick={() => onPhotos(kept, i + 1)}>
                <img src={thumbOf(p.url)} alt="" loading="lazy" decoding="async" width={150} height={150} />
              </button>
            </li>
          ))}
        </ul>
      )}
      <div className="bh-words">
        <h2>{d.title}</h2>
        <p className="bh-when">
          {d.day} {year}
          {d.place && d.place !== d.title && `, ${d.place}`}
        </p>
        {d.rating > 0 && (
          <p className="bh-stars" role="img" aria-label={`${d.rating} out of 5 stars`}>
            {"★".repeat(d.rating)}
          </p>
        )}
        {entry?.note && <p className="bh-note">“{entry.note}”</p>}
        {scene && <p className="bh-hint">{scene.made ? "Tap the keepsake to play it, then drag to turn it" : "Tap the keepsake to play it"}</p>}
        <Link className="bh-link" to={d.href}>
          Everything from {NAMES[Number(month) - 1]}
        </Link>
      </div>
    </div>
  );
}
