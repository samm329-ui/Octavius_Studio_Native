"use client";

/**
 * scene/preview-quality-control.tsx — compact Perf / Balanced / Quality /
 * Full selector for the Program Monitor (transport strip VIEW zone).
 *
 * Caps the DELIVERED frame only — sequence dimensions, timeline frame rate
 * and export quality are never touched. Compact and expanded monitors ride
 * the same canvas and frame stream in every mode.
 */

import React, { useSyncExternalStore } from "react";
import {
	PREVIEW_QUALITY_MODES,
	getPreviewQuality,
	setPreviewQuality,
	subscribePreviewQuality,
	type PreviewQualityMode,
} from "../player/preview-quality";

const PreviewQualityControl: React.FC = () => {
	const mode = useSyncExternalStore(
		subscribePreviewQuality,
		getPreviewQuality,
		getPreviewQuality,
	);
	return (
		<div
			role="group"
			aria-label="Preview quality"
			title="Preview quality — caps the delivered frame; export is unaffected"
			style={{
				display: "flex",
				alignItems: "center",
				height: 30,
				borderRadius: 7,
				overflow: "hidden",
				background: "#15171D",
				border: "1px solid rgba(255,255,255,0.065)",
			}}
		>
			{PREVIEW_QUALITY_MODES.map(({ id, label, title }) => {
				const active = mode === id;
				return (
					<button
						key={id}
						type="button"
						aria-pressed={active}
						title={title}
						onClick={() => setPreviewQuality(id as PreviewQualityMode)}
						style={{
							height: 28,
							minWidth: 34,
							padding: "0 8px",
							fontSize: 11,
							fontWeight: 600,
							fontVariantNumeric: "tabular-nums",
							cursor: "pointer",
							border: "none",
							borderLeft:
								id === "performance" ? "none" : "1px solid rgba(255,255,255,0.06)",
							background: active ? "rgba(167,139,250,0.16)" : "transparent",
							color: active
								? "rgba(233,213,255,0.95)"
								: "rgba(255,255,255,0.55)",
							transition: "background 120ms ease, color 120ms ease",
						}}
					>
						{label}
					</button>
				);
			})}
		</div>
	);
};

export default PreviewQualityControl;
