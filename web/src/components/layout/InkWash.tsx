/**
 * The landscape behind the top of every signed-in page: ink-wash hills, a low sun and a flowering branch by day;
 * a full moon behind dark trees by night. Pure decoration: hidden from screen readers, never catches a click,
 * and it sits behind the page so cards cover it.
 */
export function InkWash() {
  return (
    <div
      aria-hidden
      className="pointer-events-none absolute right-0 top-0 -z-10 h-[220px] w-[78%] max-w-[900px] overflow-hidden [mask-image:linear-gradient(to_bottom,black_70%,transparent)] md:h-[300px] md:w-[62%]"
    >
      <svg
        viewBox="0 0 900 300"
        preserveAspectRatio="xMaxYMin slice"
        className="h-full w-full dark:hidden"
      >
        <circle cx="600" cy="110" r="70" fill="#E9C9A0" opacity=".7" />
        <path
          d="M0 230 C120 170 190 200 280 150 C360 110 420 170 500 140 C590 105 650 60 740 90 C800 110 850 80 900 70 L900 300 L0 300Z"
          fill="#C9C2AE"
          opacity=".42"
        />
        <path
          d="M60 270 C170 220 250 250 330 205 C420 160 480 220 570 190 C660 160 740 140 900 160 L900 300 L60 300Z"
          fill="#A8AC92"
          opacity=".42"
        />
        <path
          d="M300 300 C380 260 460 270 540 240 C620 212 720 236 900 214 L900 300Z"
          fill="#7D876A"
          opacity=".3"
        />
        <path
          d="M900 30 C840 40 800 58 760 92 M810 50 C800 30 780 22 752 24 M775 78 C760 66 740 62 720 66"
          stroke="#4A4436"
          strokeWidth="3"
          fill="none"
          strokeLinecap="round"
          opacity=".6"
        />
        <g fill="hsl(var(--sage))" opacity=".55">
          <circle cx="752" cy="22" r="7" />
          <circle cx="740" cy="30" r="5" />
          <circle cx="720" cy="64" r="6" />
          <circle cx="708" cy="72" r="4" />
          <circle cx="830" cy="40" r="6" />
          <circle cx="868" cy="28" r="7" />
        </g>
      </svg>
      <svg
        viewBox="0 0 900 320"
        preserveAspectRatio="xMaxYMin slice"
        className="hidden h-full w-full dark:block"
      >
        <defs>
          <radialGradient id="inkwash-glow" cx="50%" cy="50%" r="50%">
            <stop offset="0" stopColor="#E9DDBE" stopOpacity=".3" />
            <stop offset="1" stopColor="#E9DDBE" stopOpacity="0" />
          </radialGradient>
          <radialGradient id="inkwash-moon" cx="40%" cy="38%" r="62%">
            <stop offset="0" stopColor="#F3EAD2" />
            <stop offset=".7" stopColor="#D9C9A3" />
            <stop offset="1" stopColor="#B9A47A" />
          </radialGradient>
        </defs>
        <circle cx="600" cy="120" r="170" fill="url(#inkwash-glow)" />
        <circle cx="600" cy="120" r="78" fill="url(#inkwash-moon)" />
        <g fill="#A8936A" opacity=".35">
          <circle cx="575" cy="100" r="14" />
          <circle cx="625" cy="140" r="10" />
          <circle cx="610" cy="88" r="6" />
        </g>
        <path
          d="M0 270 C120 236 200 250 300 222 C400 196 470 236 560 214 C650 192 740 206 900 186 L900 320 L0 320Z"
          fill="#1E1B16"
        />
        <g fill="#0F0D0B">
          <path d="M280 320 C300 262 330 250 352 230 C364 250 380 252 396 236 C410 254 440 262 470 250 C500 270 540 266 560 254 C600 262 640 250 680 258 L900 248 L900 320Z" />
          <circle cx="360" cy="236" r="22" />
          <circle cx="398" cy="242" r="18" />
          <circle cx="470" cy="248" r="20" />
          <circle cx="690" cy="252" r="26" />
          <circle cx="760" cy="246" r="22" />
        </g>
        <path
          d="M900 26 C840 34 790 52 740 90 M800 44 C790 22 760 12 730 16 M760 74 C740 60 712 58 690 64 M840 34 C850 60 870 70 900 72"
          stroke="#0F0D0B"
          strokeWidth="5"
          fill="none"
          strokeLinecap="round"
        />
        <g fill="#0F0D0B">
          <ellipse cx="728" cy="16" rx="16" ry="9" />
          <ellipse cx="706" cy="26" rx="11" ry="7" />
          <ellipse cx="688" cy="64" rx="14" ry="8" />
          <ellipse cx="672" cy="74" rx="9" ry="6" />
          <ellipse cx="806" cy="36" rx="13" ry="8" />
          <ellipse cx="850" cy="24" rx="16" ry="9" />
          <ellipse cx="880" cy="70" rx="15" ry="8" />
          <ellipse cx="760" cy="96" rx="12" ry="7" />
        </g>
      </svg>
    </div>
  );
}
