"use client";
// Part 1 of the split module (mechanical; logic unchanged).
import { ColorChip, HexInput } from "@/components/ui/studio-color";
import PanelSwitch from "../panel-switch";
import {
	ChevronDown,
	ChevronRight,
} from "lucide-react";
import React from "react";
export { ColorChip, HexInput };

export interface EffectsSectionProps {
	details: Record<string, any>;
	onPropertyChange: (property: string, value: any) => void;
}

export interface EffectLayerRowProps {
	title: string;
	enabled: boolean;
	onToggle: (v: boolean) => void;
	open: boolean;
	onOpenChange: (v: boolean) => void;
	children: React.ReactNode;
	layers: number;
	onAddLayer?: () => void;
}

/**
 * EffectLayerRow
 *
 * One effect in the Effects list view. The user toggles the effect
 * on/off and clicks the row to expand the layer controls. Layers are
 * added via the "+ Layer" button. Each effect type renders its own
 * layer controls in the children block (called once per layer).
 */
export const EffectLayerRow: React.FC<EffectLayerRowProps> = ({
	title,
	enabled,
	onToggle,
	open,
	onOpenChange,
	children,
	layers,
	onAddLayer,
}) => {
	return (
		<div className="border-b border-border/30 last:border-b-0">
			<div className="flex items-center justify-between px-1.5 py-0.5">
				<button
					type="button"
					onClick={() => onOpenChange(!open)}
					className="flex items-center gap-1 text-[10px] font-medium text-muted-foreground hover:text-white transition-colors flex-1 text-left"
				>
					{open ? (
						<ChevronDown className="w-2 h-2 shrink-0" />
					) : (
						<ChevronRight className="w-2 h-2 shrink-0" />
					)}
					<span>{title}</span>
					{layers > 1 && (
						<span className="text-[9px] text-muted-foreground">
							({layers} layers)
						</span>
					)}
				</button>
				<PanelSwitch
					checked={enabled}
					onCheckedChange={onToggle}
				/>
			</div>
			{open && enabled && (
				<div className="pb-1 px-1.5 flex flex-col gap-0.5">
					{children}
					{onAddLayer && (
						<button
							type="button"
							onClick={onAddLayer}
							className="mt-1 h-6 w-full text-[10px] rounded border border-dashed border-white/20 text-muted-foreground hover:text-white hover:border-white/40 transition-colors"
						>
							+ Add Layer
						</button>
					)}
				</div>
			)}
		</div>
	);
};
