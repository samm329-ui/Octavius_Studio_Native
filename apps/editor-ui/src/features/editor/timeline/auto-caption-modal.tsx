"use client";

import { useMemo, useState } from "react";
import { createPortal } from "react-dom";
import {
  AUTO_LANGUAGE,
  CAPTION_LANGUAGES,
  languageName,
  searchLanguages,
} from "../captions/caption-languages";

export type CaptionGenerationScope =
  | "selected"
  | "timeline"
  | "region"
  | "source"
  | "custom";

export interface AutoCaptionConfig {
  wordsPerSentence: number;
  /** 0 none, 1 light, 2 medium, 3 aggressive. */
  powerLevel: 0 | 1 | 2 | 3;
  /** Auto-detect (`auto`) or a Whisper language code. */
  language: string;
  scope: CaptionGenerationScope;
  customStartS?: number;
  customEndS?: number;
  /** Run local speaker diarization and label words/captions per speaker. */
  detectSpeakers?: boolean;
}

interface AutoCaptionModalProps {
  onClose: () => void;
  onProceed: (config: AutoCaptionConfig) => void;
  mediaName?: string;
  mediaType?: "video" | "audio";
  hasRegion?: boolean;
}

const POWER_LEVELS = [
  { value: 0, label: "None" },
  { value: 1, label: "Light" },
  { value: 2, label: "Medium" },
  { value: 3, label: "Aggressive" },
] as const;

const SCOPES: Array<{ value: CaptionGenerationScope; label: string; hint: string }> = [
  { value: "selected", label: "Selected clips", hint: "One or more selected video/audio clips" },
  { value: "timeline", label: "Entire timeline", hint: "Every audio-bearing clip on the timeline" },
  { value: "region", label: "Timeline region", hint: "Between the timeline mark in and mark out" },
  { value: "source", label: "Entire source", hint: "The complete source file behind the selected clip" },
  { value: "custom", label: "Custom source range", hint: "Explicit start and end in source seconds" },
];

export default function AutoCaptionModal({
  onClose,
  onProceed,
  hasRegion,
}: AutoCaptionModalProps) {
  const [wordsPerSentence, setWordsPerSentence] = useState(3);
  const [powerLevel, setPowerLevel] = useState<0 | 1 | 2 | 3>(1);
  const [language, setLanguage] = useState(AUTO_LANGUAGE);
  const [languageQuery, setLanguageQuery] = useState("");
  const [languageOpen, setLanguageOpen] = useState(false);
  const [scope, setScope] = useState<CaptionGenerationScope>("selected");
  const [customStart, setCustomStart] = useState("0");
  const [customEnd, setCustomEnd] = useState("");
  const [detectSpeakers, setDetectSpeakers] = useState(false);
  const [error, setError] = useState("");

  const filteredLanguages = useMemo(
    () => searchLanguages(languageQuery),
    [languageQuery],
  );

  const handleProceed = () => {
    const start = Number(customStart);
    const end = Number(customEnd);
    if (scope === "custom") {
      if (!Number.isFinite(start) || !Number.isFinite(end) || start < 0 || end <= start) {
        setError("Enter a valid start and end time (end must be greater than start).");
        return;
      }
    }
    if (scope === "region" && !hasRegion) {
      setError("Set a timeline in and out point before generating a region.");
      return;
    }
    onProceed({
      wordsPerSentence,
      powerLevel,
      language,
      scope,
      customStartS: scope === "custom" ? start : undefined,
      customEndS: scope === "custom" ? end : undefined,
      detectSpeakers,
    });
    onClose();
  };

  return createPortal(
    <div
      className="fixed inset-0 z-[10050] flex items-center justify-center"
      style={{ background: "rgba(0,0,0,0.58)", backdropFilter: "blur(10px)" }}
      onClick={onClose}
    >
      <div
        onClick={(event) => event.stopPropagation()}
        role="dialog"
        aria-modal="true"
        aria-label="Auto Caption"
        className="relative flex flex-col overflow-hidden"
        style={{
          width: "min(780px, calc(100vw - 48px))",
          maxHeight: "min(680px, calc(100vh - 48px))",
          background: "#101114",
          borderRadius: 16,
          border: "1px solid rgba(255,255,255,0.10)",
          boxShadow: "0 24px 60px rgba(0,0,0,0.55), 0 10px 28px rgba(0,0,0,0.35)",
        }}
      >
        <div
          className="flex items-center justify-between px-6 shrink-0"
          style={{
            height: 78,
            borderBottom: "1px solid rgba(255,255,255,0.07)",
            background: "rgba(255,255,255,0.005)",
          }}
        >
          <div>
            <div style={{ fontSize: 18, fontWeight: 640, color: "#F5F5F7", letterSpacing: "-0.02em" }}>
              Auto Caption
            </div>
            <div style={{ fontSize: 12, color: "#A1A6B0", marginTop: 2 }}>
              Local Whisper transcription and timed word captions.
            </div>
          </div>
          <button
            onClick={onClose}
            aria-label="Close"
            className="flex items-center justify-center hover:bg-white/[0.06] transition-colors"
            style={{ width: 32, height: 32, borderRadius: 9, border: "1px solid rgba(255,255,255,0.06)" }}
          >
            <svg width={13} height={13} viewBox="0 0 22 22" fill="none">
              <path d="M6 6L16 16M16 6L6 16" stroke="#D6D6DC" strokeWidth="1.7" strokeLinecap="round" />
            </svg>
          </button>
        </div>

        <div className="flex-1 overflow-y-auto px-6 py-5" style={{ display: "grid", gap: 18 }}>
          <section>
            <label style={{ fontSize: 13, fontWeight: 600, color: "#F1F1F4" }}>
              Language
            </label>
            <div style={{ fontSize: 11, color: "#94949E", marginTop: 2, marginBottom: 8 }}>
              Auto-detect is recommended for mixed-language audio. You can also search all {CAPTION_LANGUAGES.length} Whisper languages.
            </div>
            <button
              type="button"
              aria-haspopup="listbox"
              aria-expanded={languageOpen}
              onClick={() => setLanguageOpen((open) => !open)}
              className="flex w-full items-center justify-between hover:bg-white/[0.04]"
              style={{
                height: 38,
                borderRadius: 9,
                padding: "0 12px",
                background: "rgba(255,255,255,0.025)",
                border: "1px solid rgba(255,255,255,0.08)",
                color: "#E8E8EE",
                fontSize: 13,
              }}
            >
              <span>{language === AUTO_LANGUAGE ? "Auto-detect" : languageName(language)}</span>
              <span aria-hidden="true">⌄</span>
            </button>
            {languageOpen && (
              <div
                className="mt-2 overflow-hidden"
                style={{
                  borderRadius: 9,
                  border: "1px solid rgba(255,255,255,0.08)",
                  background: "#15161b",
                }}
              >
                <input
                  autoFocus
                  value={languageQuery}
                  onChange={(event) => setLanguageQuery(event.target.value)}
                  placeholder="Search languages or codes…"
                  aria-label="Search languages"
                  style={{
                    width: "100%",
                    height: 36,
                    padding: "0 12px",
                    background: "transparent",
                    borderBottom: "1px solid rgba(255,255,255,0.07)",
                    color: "#F0F0F4",
                    fontSize: 12,
                    outline: "none",
                  }}
                />
                <div role="listbox" style={{ maxHeight: 220, overflowY: "auto" }}>
                  <button
                    type="button"
                    role="option"
                    aria-selected={language === AUTO_LANGUAGE}
                    onClick={() => {
                      setLanguage(AUTO_LANGUAGE);
                      setLanguageOpen(false);
                      setError("");
                    }}
                    className="flex w-full items-center justify-between px-3 py-2 text-left hover:bg-white/[0.05]"
                    style={{ fontSize: 12, color: "#E7DFFF" }}
                  >
                    <span>Auto-detect</span>
                    <span style={{ color: "#8C8F9A" }}>mixed-language</span>
                  </button>
                  {filteredLanguages.map((item) => (
                    <button
                      key={item.code}
                      type="button"
                      role="option"
                      aria-selected={language === item.code}
                      onClick={() => {
                        setLanguage(item.code);
                        setLanguageOpen(false);
                        setError("");
                      }}
                      className="flex w-full items-center justify-between px-3 py-2 text-left hover:bg-white/[0.05]"
                      style={{ fontSize: 12, color: "#D5D6DE" }}
                    >
                      <span>{item.name}</span>
                      <span style={{ color: "#8C8F9A" }}>{item.code}</span>
                    </button>
                  ))}
                  {filteredLanguages.length === 0 && (
                    <div style={{ padding: 12, fontSize: 12, color: "#8C8F9A" }}>
                      No language matches “{languageQuery}”.
                    </div>
                  )}
                </div>
              </div>
            )}
          </section>

          <section>
            <label style={{ fontSize: 13, fontWeight: 600, color: "#F1F1F4" }}>
              Generate from
            </label>
            <div style={{ fontSize: 11, color: "#94949E", marginTop: 2, marginBottom: 8 }}>
              Captions are always staged for review before they touch the timeline.
            </div>
            <div style={{ display: "grid", gridTemplateColumns: "repeat(2, minmax(0, 1fr))", gap: 8 }}>
              {SCOPES.map((item) => {
                const active = scope === item.value;
                const unavailable = item.value === "region" && !hasRegion;
                return (
                  <button
                    key={item.value}
                    type="button"
                    onClick={() => {
                      setScope(item.value);
                      setError("");
                    }}
                    aria-pressed={active}
                    disabled={unavailable}
                    title={unavailable ? "Set mark in and mark out first" : item.hint}
                    className="text-left hover:bg-white/[0.04]"
                    style={{
                      padding: "9px 10px",
                      borderRadius: 9,
                      border: active ? "1.5px solid #A970FF" : "1px solid rgba(255,255,255,0.07)",
                      background: active ? "rgba(167,112,255,0.10)" : "rgba(255,255,255,0.015)",
                      opacity: unavailable ? 0.45 : 1,
                    }}
                  >
                    <div style={{ fontSize: 12, fontWeight: 600, color: active ? "#DCC8FF" : "#D9D9E0" }}>
                      {item.label}
                    </div>
                    <div style={{ fontSize: 10, color: "#8F929D", marginTop: 2 }}>{item.hint}</div>
                  </button>
                );
              })}
            </div>
            {scope === "custom" && (
              <div style={{ display: "flex", gap: 8, marginTop: 10 }}>
                <label style={{ flex: 1, fontSize: 11, color: "#A8AAB4" }}>
                  Start (seconds)
                  <input
                    type="number"
                    min={0}
                    step={0.1}
                    value={customStart}
                    onChange={(event) => setCustomStart(event.target.value)}
                    style={{ display: "block", width: "100%", height: 34, marginTop: 4, padding: "0 10px", borderRadius: 8, background: "#191A20", border: "1px solid rgba(255,255,255,0.08)", color: "#F0F0F4" }}
                  />
                </label>
                <label style={{ flex: 1, fontSize: 11, color: "#A8AAB4" }}>
                  End (seconds)
                  <input
                    type="number"
                    min={0}
                    step={0.1}
                    value={customEnd}
                    onChange={(event) => setCustomEnd(event.target.value)}
                    style={{ display: "block", width: "100%", height: 34, marginTop: 4, padding: "0 10px", borderRadius: 8, background: "#191A20", border: "1px solid rgba(255,255,255,0.08)", color: "#F0F0F4" }}
                  />
                </label>
              </div>
            )}
            {error && <div role="alert" style={{ marginTop: 8, fontSize: 11, color: "#FF8A8A" }}>{error}</div>}
          </section>

          <section>
            <div style={{ fontSize: 13, fontWeight: 600, color: "#F1F1F4" }}>Caption length</div>
            <div style={{ fontSize: 11, color: "#94949E", marginTop: 2 }}>
              {wordsPerSentence} word{wordsPerSentence === 1 ? "" : "s"} per caption line
            </div>
            <input
              type="range"
              min={1}
              max={8}
              step={1}
              value={wordsPerSentence}
              onChange={(event) => setWordsPerSentence(Number(event.target.value))}
              aria-label="Words per caption line"
              style={{ width: "100%", accentColor: "#B078FF", marginTop: 10 }}
            />
          </section>

          <section>
            <div style={{ fontSize: 13, fontWeight: 600, color: "#F1F1F4" }}>Power words</div>
            <div style={{ fontSize: 11, color: "#94949E", marginTop: 2, marginBottom: 8 }}>
              At most three words per caption, and never more than the selected level allows.
            </div>
            <div style={{ display: "flex", gap: 6 }}>
              {POWER_LEVELS.map((item) => {
                const active = powerLevel === item.value;
                return (
                  <button
                    key={item.value}
                    type="button"
                    onClick={() => setPowerLevel(item.value)}
                    aria-pressed={active}
                    style={{
                      flex: 1,
                      height: 34,
                      borderRadius: 9,
                      fontSize: 12,
                      fontWeight: 500,
                      background: active ? "rgba(167,112,255,0.12)" : "rgba(255,255,255,0.015)",
                      border: active ? "1.5px solid #A970FF" : "1px solid rgba(255,255,255,0.06)",
                      color: active ? "#DCC8FF" : "#C5C5CD",
                    }}
                  >
                    {item.label}
                  </button>
                );
              })}
            </div>
          </section>

          <section>
            <label style={{ display: "flex", alignItems: "flex-start", gap: 10, cursor: "pointer" }}>
              <input
                type="checkbox"
                checked={detectSpeakers}
                onChange={(event) => setDetectSpeakers(event.target.checked)}
                aria-label="Detect speakers"
                style={{ marginTop: 3, accentColor: "#B078FF" }}
              />
              <span>
                <span style={{ display: "block", fontSize: 13, fontWeight: 600, color: "#F1F1F4" }}>Detect speakers</span>
                <span style={{ display: "block", fontSize: 11, color: "#94949E", marginTop: 2 }}>
                  Label each caption with who is speaking, using the on-device diarization model when installed.
                  Slower, and only runs when you ask for it.
                </span>
              </span>
            </label>
          </section>
        </div>

        <div
          className="flex items-center justify-end gap-2 px-6 shrink-0"
          style={{ height: 62, borderTop: "1px solid rgba(255,255,255,0.07)" }}
        >
          <button
            onClick={onClose}
            className="hover:bg-white/[0.05] transition-colors"
            style={{ width: 84, height: 34, borderRadius: 9, fontSize: 12, color: "#BFC0C9" }}
          >
            Cancel
          </button>
          <button
            onClick={handleProceed}
            style={{
              width: 168,
              height: 34,
              borderRadius: 9,
              background: "#8B78D6",
              color: "#17131E",
              fontSize: 12,
              fontWeight: 600,
            }}
          >
            Generate Captions
          </button>
        </div>
      </div>
    </div>,
    document.body,
  );
}
