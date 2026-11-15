"use client";

import { useState } from "react";
import { createPortal } from "react-dom";

function CcIcon({ size = 18 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 28 28" fill="none" xmlns="http://www.w3.org/2000/svg">
      <rect x="2.5" y="7.5" width="23" height="13" rx="3.5" stroke="#B88CFF" strokeWidth="1.6" />
      <path d="M8.8 18.2C8.1 18.2 7.45 18.02 6.85 17.66C6.25 17.29 5.78 16.77 5.44 16.1C5.1 15.42 4.93 14.65 4.93 13.78C4.93 12.91 5.1 12.14 5.44 11.46C5.78 10.78 6.25 10.26 6.85 9.89C7.45 9.52 8.1 9.33 8.8 9.33C9.25 9.33 9.65 9.41 10 9.57C10.35 9.72 10.65 9.94 10.9 10.23L9.95 11.18C9.62 10.78 9.2 10.58 8.7 10.58C8.15 10.58 7.7 10.79 7.35 11.21C7 11.62 6.82 12.15 6.82 12.78C6.82 13.42 7 13.95 7.35 14.36C7.7 14.77 8.15 14.98 8.7 14.98C9.2 14.98 9.62 14.78 9.95 14.38L10.9 15.33C10.65 15.62 10.35 15.84 10 15.99C9.65 16.14 9.25 16.22 8.8 16.22V18.2Z" fill="#B88CFF" />
      <path d="M17.2 18.2C16.5 18.2 15.85 18.02 15.25 17.66C14.65 17.29 14.18 16.77 13.84 16.1C13.5 15.42 13.33 14.65 13.33 13.78C13.33 12.91 13.5 12.14 13.84 11.46C14.18 10.78 14.65 10.26 15.25 9.89C15.85 9.52 16.5 9.33 17.2 9.33C17.65 9.33 18.05 9.41 18.4 9.57C18.75 9.72 19.05 9.94 19.3 10.23L18.35 11.18C18.02 10.78 17.6 10.58 17.1 10.58C16.55 10.58 16.1 10.79 15.75 11.21C15.4 11.62 15.22 12.15 15.22 12.78C15.22 13.42 15.4 13.95 15.75 14.36C16.1 14.77 16.55 14.98 17.1 14.98C17.6 14.98 18.02 14.78 18.35 14.38L19.3 15.33C19.05 15.62 18.75 15.84 18.4 15.99C18.05 16.14 17.65 16.22 17.2 16.22V18.2Z" fill="#B88CFF" />
    </svg>
  );
}
function GlobeIcon() { return <svg width={18} height={18} viewBox="0 0 28 28" fill="none"><circle cx="14" cy="14" r="10" stroke="#C7C9D4" strokeWidth="1.5" /><ellipse cx="14" cy="14" rx="5" ry="10" stroke="#C7C9D4" strokeWidth="1.4" /><path d="M4.5 14H23.5" stroke="#C7C9D4" strokeWidth="1.4" /><path d="M6.2 9H21.8M6.2 19H21.8" stroke="#C7C9D4" strokeWidth="1.2" opacity="0.7" /></svg>; }
function ListIcon() { return <svg width={18} height={18} viewBox="0 0 28 28" fill="none"><rect x="4" y="6" width="14" height="2" rx="1" fill="#C7C9D4" /><rect x="4" y="11.5" width="10" height="2" rx="1" fill="#C7C9D4" /><rect x="4" y="17" width="14" height="2" rx="1" fill="#C7C9D4" /><rect x="4" y="22.5" width="7" height="2" rx="1" fill="#C7C9D4" /><circle cx="22" cy="7" r="3" stroke="#C7C9D4" strokeWidth="1.4" /><path d="M20.5 7H23.5M22 5.5V8.5" stroke="#C7C9D4" strokeWidth="1.2" strokeLinecap="round" /></svg>; }
function BoltIcon() { return <svg width={18} height={18} viewBox="0 0 28 28" fill="none"><path d="M15.2 3.5L6.8 15.2H13.2L10.8 24.5L21.2 12.8H14.8L15.2 3.5Z" stroke="#C7C9D4" strokeWidth="1.5" strokeLinejoin="round" fill="none" /><path d="M15.2 3.5L6.8 15.2H13.2L10.8 24.5L21.2 12.8H14.8L15.2 3.5Z" fill="#C7C9D4" opacity="0.12" /></svg>; }

interface AutoCaptionModalProps { onClose: () => void; onProceed: (config: AutoCaptionConfig) => void; mediaName?: string; mediaType?: "video" | "audio"; }
export interface AutoCaptionConfig { wordsPerSentence: number; powerLevel: number; language: "hi" | "en" | "hinglish"; }

export default function AutoCaptionModal({ onClose, onProceed }: AutoCaptionModalProps) {
  const [wordsPerSentence, setWordsPerSentence] = useState(3);
  const [powerLevel, setPowerLevel] = useState(1);
  const [language, setLanguage] = useState<"hi" | "en" | "hinglish">("en");
  const handleProceed = () => { onProceed({ wordsPerSentence, powerLevel, language }); onClose(); };
  return createPortal(
    <div className="fixed inset-0 z-[10050] flex items-center justify-center" style={{ background: "rgba(0,0,0,0.58)", backdropFilter: "blur(10px)" }} onClick={onClose}>
      <div onClick={(e) => e.stopPropagation()} className="relative flex flex-col overflow-hidden" style={{ width: "min(780px, calc(100vw - 48px))", height: "480px", background: "#101014", borderRadius: 16, border: "1px solid rgba(255,255,255,0.10)", boxShadow: "0 24px 60px rgba(0,0,0,0.55), 0 10px 28px rgba(0,0,0,0.35)" }}>
        {/* HEADER */}
        <div className="flex items-center justify-between px-6 shrink-0" style={{ height: 78, borderBottom: "1px solid rgba(255,255,255,0.07)", background: "rgba(255,255,255,0.005)" }}>
          <div className="flex items-center gap-3.5">
            <div className="flex items-center justify-center shrink-0" style={{ width: 42, height: 42, borderRadius: 11, background: "rgba(155,92,255,0.12)" }}><CcIcon size={20} /></div>
            <div><div style={{ fontSize: 18, fontWeight: 640, color: "#F5F5F7", letterSpacing: "-0.02em", lineHeight: 1.1 }}>Auto Caption</div><div style={{ fontSize: 12, fontWeight: 400, color: "#92929B", marginTop: 2 }}>Turn your speech into accurate, styled captions.</div></div>
          </div>
          <button onClick={onClose} aria-label="Close" className="flex items-center justify-center shrink-0 hover:bg-white/[0.06] transition-colors" style={{ width: 32, height: 32, borderRadius: 9, border: "1px solid rgba(255,255,255,0.06)" }}><svg width={13} height={13} viewBox="0 0 22 22" fill="none"><path d="M6 6L16 16M16 6L6 16" stroke="#D6D6DC" strokeWidth="1.7" strokeLinecap="round" /></svg></button>
        </div>
        {/* BODY */}
        <div className="flex-1 flex flex-col px-6 py-1">
          {/* Language */}
          <div className="flex items-center" style={{ minHeight: 84, borderBottom: "1px solid rgba(255,255,255,0.05)" }}>
            <div className="flex items-center justify-center shrink-0" style={{ width: 38, height: 38, borderRadius: 9, background: "rgba(255,255,255,0.025)", border: "1px solid rgba(255,255,255,0.035)" }}><GlobeIcon /></div>
            <div className="ml-3.5" style={{ width: "32%" }}><div style={{ fontSize: 13.5, fontWeight: 600, color: "#F1F1F4" }}>Language</div><div style={{ fontSize: 11, color: "#94949E", marginTop: 1 }}>Select the language used in the audio.</div></div>
            <div className="ml-auto flex" style={{ width: "52%" }}>
              {(["en", "hi", "hinglish"] as const).map((val) => {
                const label = val === "en" ? "English" : val === "hi" ? "Hindi" : "Hinglish"; const active = language === val;
                return <button key={val} onClick={() => setLanguage(val)} className="flex-1 flex items-center justify-center transition-[background,border-color,color]" style={{ height: 32, fontSize: 12, fontWeight: 500, borderRadius: val === "en" ? "9px 0 0 9px" : val === "hinglish" ? "0 9px 9px 0" : "0", marginLeft: val !== "en" ? -1 : 0, background: active ? "rgba(167,112,255,0.12)" : "rgba(255,255,255,0.015)", border: active ? "1.5px solid #A970FF" : "1px solid rgba(255,255,255,0.06)", color: active ? "#DCC8FF" : "#C5C5CD", zIndex: active ? 1 : 0 }}>{label}</button>;
              })}
            </div>
          </div>
          {/* Words */}
          <div className="flex items-center" style={{ minHeight: 84, borderBottom: "1px solid rgba(255,255,255,0.05)" }}>
            <div className="flex items-center justify-center shrink-0" style={{ width: 38, height: 38, borderRadius: 9, background: "rgba(255,255,255,0.025)", border: "1px solid rgba(255,255,255,0.035)" }}><ListIcon /></div>
            <div className="ml-3.5" style={{ width: "32%" }}><div style={{ fontSize: 13.5, fontWeight: 600, color: "#F1F1F4" }}>Words per Sentence</div><div style={{ fontSize: 11, color: "#92929B", marginTop: 1 }}>Maximum words per caption line.</div></div>
            <div className="ml-auto flex items-center gap-3" style={{ width: "52%" }}>
              <div className="flex-1"><div className="relative" style={{ height: 16, display: "flex", alignItems: "center" }}><div className="absolute w-full" style={{ height: 3.5, borderRadius: 999, background: "#292A31" }} /><div className="absolute" style={{ height: 3.5, borderRadius: 999, background: "#B078FF", width: `${((wordsPerSentence - 1) / 7) * 100}%` }} /><input type="range" min={1} max={8} value={wordsPerSentence} onChange={(e) => setWordsPerSentence(Number(e.target.value))} className="absolute w-full appearance-none bg-transparent cursor-pointer" style={{ height: 16 }} /><div className="pointer-events-none absolute rounded-full" style={{ width: 14, height: 14, background: "#EDE7FF", border: "2.5px solid #B078FF", boxShadow: "0 0 0 5px rgba(176,120,255,0.15)", left: `calc(${((wordsPerSentence - 1) / 7) * 100}% - 7px)`, top: 1 }} /></div><div className="flex justify-between mt-1.5" style={{ fontSize: 10, color: "#777782" }}><span>1</span><span>8</span></div></div>
              <div className="flex items-center gap-1.5 shrink-0"><div className="flex items-center justify-center" style={{ width: 38, height: 32, borderRadius: 8, background: "rgba(255,255,255,0.025)", border: "1px solid rgba(255,255,255,0.05)", fontSize: 13, fontWeight: 600, color: "#F1F1F4" }}>{wordsPerSentence}</div><span style={{ fontSize: 11, color: "#C4C4CD" }}>words</span></div>
            </div>
          </div>
          {/* Power */}
          <div className="flex items-center" style={{ minHeight: 84 }}>
            <div className="flex items-center justify-center shrink-0" style={{ width: 38, height: 38, borderRadius: 9, background: "rgba(255,255,255,0.025)", border: "1px solid rgba(255,255,255,0.035)" }}><BoltIcon /></div>
            <div className="ml-3.5" style={{ width: "32%" }}><div style={{ fontSize: 13.5, fontWeight: 600, color: "#F1F1F4" }}>Power Level</div><div style={{ fontSize: 11, color: "#92929B", marginTop: 1 }}>How much punch the captions have.</div></div>
            <div className="ml-auto flex items-center gap-3" style={{ width: "52%" }}>
              <div className="flex-1"><div className="relative flex items-center" style={{ height: 16 }}><div className="absolute w-full" style={{ height: 3.5, borderRadius: 999, background: "#292A31" }} /><div className="absolute" style={{ height: 3.5, borderRadius: 999, background: "#B078FF", width: `${((powerLevel - 1) / 2) * 100}%` }} /><div className="absolute w-full flex justify-between items-center">{[1,2,3].map((p) => <div key={p} className="rounded-full" style={{ width: powerLevel===p?14:8, height: powerLevel===p?14:8, background: powerLevel===p?"#EDE7FF":powerLevel>p?"#B078FF":"#3A3A42", border: powerLevel===p?"2.5px solid #B078FF":"none", boxShadow: powerLevel===p?"0 0 0 5px rgba(176,120,255,0.15)":"none" }} />)}</div><input type="range" min={1} max={3} value={powerLevel} onChange={(e) => setPowerLevel(Number(e.target.value))} className="absolute w-full appearance-none bg-transparent cursor-pointer opacity-0" style={{ height: 16 }} /></div><div className="flex justify-between mt-1.5" style={{ fontSize: 9, color: "#A0A0AA" }}><span style={{ color: powerLevel===1?"#DCC8FF":undefined }}>Light</span><span style={{ color: powerLevel===2?"#DCC8FF":undefined }}>Medium</span><span style={{ color: powerLevel===3?"#DCC8FF":undefined }}>Aggressive</span></div></div>
              <div className="flex items-center justify-center shrink-0" style={{ width: 38, height: 32, borderRadius: 8, background: "rgba(255,255,255,0.025)", border: "1px solid rgba(255,255,255,0.05)", fontSize: 13, fontWeight: 600, color: "#F1F1F4" }}>{powerLevel}</div>
            </div>
          </div>
        </div>
        {/* FOOTER */}
        <div className="flex items-center justify-between px-6 shrink-0" style={{ height: 64, borderTop: "1px solid rgba(255,255,255,0.07)", background: "rgba(255,255,255,0.01)" }}>
          <button onClick={() => { setLanguage("en"); setWordsPerSentence(3); setPowerLevel(1); }} className="flex items-center justify-center gap-1.5 hover:bg-white/[0.04] transition-colors" style={{ width: 150, height: 34, borderRadius: 9, border: "1px solid rgba(255,255,255,0.06)", fontSize: 12, fontWeight: 500, color: "#C5C5CD" }}><svg width={13} height={13} viewBox="0 0 24 24" fill="none" stroke="#C5C5CD" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round"><path d="M21 12a9 9 0 1 1-9-9c2.5 0 4.7 1 6.3 2.7L21 8V3h-5l2.2 2.2A7 7 0 1 0 21 12z" /></svg>Reset to Default</button>
          <div className="flex items-center gap-2.5"><button onClick={onClose} className="hover:bg-white/[0.05] transition-colors" style={{ width: 84, height: 34, borderRadius: 9, fontSize: 12, fontWeight: 500, color: "#BFC0C9" }}>Cancel</button><button onClick={handleProceed} className="flex items-center justify-center gap-1.5 hover:brightness-[1.05] active:brightness-[0.98] transition-[filter]" style={{ width: 168, height: 34, borderRadius: 9, background: "#A78BFA", color: "#17131E", fontSize: 12, fontWeight: 600 }}><svg width={13} height={13} viewBox="0 0 24 24" fill="none"><path d="M12 2L14.2 8.8L21 11L14.2 13.2L12 20L9.8 13.2L3 11L9.8 8.8L12 2Z" fill="#17131E" stroke="#17131E" strokeWidth="1.2" strokeLinejoin="round" /><circle cx="19" cy="5" r="1.3" fill="#17131E" /></svg>Generate Captions</button></div>
        </div>
      </div>
      <style>{`input[type="range"]::-webkit-slider-thumb{ -webkit-appearance:none; width:12px; height:12px; border-radius:50%; background:transparent; }`}</style>
    </div>, document.body
  );
}
