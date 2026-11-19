"use client";

import React, { useSyncExternalStore } from "react";
import {
  exitHistoricalPreview,
  getHistoricalPreviewSnapshot,
  subscribeHistoricalPreview,
} from "./historical-preview";

const SERVER_SNAPSHOT = null;

export default function HistoricalPreviewBanner() {
  const preview = useSyncExternalStore(
    subscribeHistoricalPreview,
    getHistoricalPreviewSnapshot,
    () => SERVER_SNAPSHOT,
  );
  if (!preview) return null;
  const short = (id: string) => (id.length > 8 ? id.slice(0, 8) : id);
  return (
    <div
      data-historical-preview-banner=""
      style={{
        position: "fixed",
        top: 0,
        left: 0,
        right: 0,
        zIndex: 10000,
        display: "flex",
        alignItems: "center",
        gap: 12,
        padding: "8px 16px",
        background: "#2B1B4A",
        color: "#F5F0FF",
        borderBottom: "1px solid #A78BFA",
        fontFamily: "sans-serif",
        fontSize: 13,
        boxShadow: "0 2px 12px rgba(0,0,0,0.4)",
      }}
    >
      <strong>Octavius Studio</strong>
      <span style={{ opacity: 0.75 }}>Historical preview</span>
      <strong data-historical-preview-version="">Version {short(preview.commitId)}</strong>
      <span style={{ opacity: 0.85 }}>
        Read-only historical version. Your current working project remains unchanged.
      </span>
      <span style={{ opacity: 0.7 }}>Working version: {short(preview.workingCommitId)}</span>
      <button
        type="button"
        data-historical-preview-exit=""
        onClick={() => void exitHistoricalPreview()}
        style={{
          marginLeft: "auto",
          padding: "4px 12px",
          borderRadius: 6,
          border: "1px solid #A78BFA",
          background: "#A78BFA",
          color: "#1B1430",
          fontWeight: 600,
          cursor: "pointer",
        }}
      >
        Exit Preview
      </button>
    </div>
  );
}
