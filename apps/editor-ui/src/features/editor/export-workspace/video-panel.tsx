/**
 * export-workspace/video-panel.tsx — format, output and bitrate controls.
 *
 * Each control patches `config.video`. Codecs are restricted to the chosen
 * container AND the shell's encoder report; there is no option that produces
 * an illegal pairing.
 */

"use client";

import { useState } from "react";
import { Lock, Unlock } from "lucide-react";
import {
  CODEC_LABELS,
  CONTAINER_LABELS,
  isSequence,
  type ExportContainer,
} from "../render/export/export-formats";
import {
  FRAME_RATES,
  legalCodecs,
  legalAudioCodecs,
  qualityScale,
  RESOLUTION_PRESETS,
  type ExportConfiguration,
  type RateControl,
} from "../render/export/export-config";
import { containersFor, hasCapabilities } from "../render/export/export-capabilities";
import { Field, NumberInput, Section, Segmented, Select, TextInput, UnsupportedRow } from "./ui";
import type { WorkspaceController } from "./use-export-workspace";

function patchVideo(controller: WorkspaceController, patch: Partial<ExportConfiguration["video"]>) {
  controller.update((current) => ({ ...current, video: { ...current.video, ...patch } }));
}

function BitrateInput({
  label,
  value,
  onChange,
}: {
  label: string;
  value: number;
  onChange: (kbps: number) => void;
}) {
  return (
    <NumberInput
      ariaLabel={label}
      value={Math.round((value ?? 0) / 1000)}
      min={1}
      max={1000}
      suffix="Mbps"
      onChange={(mbps) => onChange(Math.round(mbps * 1000))}
    />
  );
}

export function VideoPanel({ controller }: { controller: WorkspaceController }) {
  const [lockAspect, setLockAspect] = useState(false);
  const { config, capabilities: caps, source } = controller;
  const v = config.video;
  const containerOptions = containersFor(caps).map((c) => ({
    value: c,
    label: CONTAINER_LABELS[c],
    reason: hasCapabilities(caps) && !caps?.containers.includes(c) ? "Container not supported by this shell." : undefined,
  }));
  const codecs = legalCodecs(config.container, caps);
  const scale = qualityScale(caps, v.codec);
  const scaleLabel = caps?.qualityScales?.[v.codec]?.label ?? "Quality";
  const resolutionValue = RESOLUTION_PRESETS.find(
    (p) => p.width === v.width && p.height === v.height,
  );
  const [customSize, setCustomSize] = useState(!resolutionValue);
  const qualityDescription =
    v.rateControl === "cbr"
      ? "Constant bitrate: predictable file size and smooth streaming, at the cost of detail in complex frames."
      : v.rateControl === "vbr"
        ? "Variable bitrate: targets an average while allowing peaks, balancing quality and file size."
        : `Constant quality on this codec's real scale (${scale.min}–${scale.max}). Lower values keep more detail and produce larger files.`;

  const setResolution = (value: string) => {
    if (value === "custom") { setCustomSize(true); return; }
    const preset = RESOLUTION_PRESETS.find((p) => `${p.width}x${p.height}` === value);
    if (preset) {
      setCustomSize(false);
      patchVideo(controller, { width: preset.width, height: preset.height });
    }
  };
  const setWidth = (width: number) => {
    const next = Math.round(width / 2) * 2;
    patchVideo(controller, {
      width: next,
      ...(lockAspect && v.width > 0 ? { height: Math.round((next * v.height) / v.width / 2) * 2 } : {}),
    });
  };
  const setHeight = (height: number) => {
    const next = Math.round(height / 2) * 2;
    patchVideo(controller, {
      height: next,
      ...(lockAspect && v.height > 0 ? { width: Math.round((next * v.width) / v.height / 2) * 2 } : {}),
    });
  };
  const setContainer = (value: string) => {
    const container = value as ExportContainer;
    const nextCodecs = legalCodecs(container, caps);
    const nextAudios = legalAudioCodecs(container, caps);
    controller.update((current) => {
      const codec = nextCodecs.includes(current.video.codec as never) ? current.video.codec : nextCodecs[0] ?? "h264";
      return {
        ...current,
        container,
        video: { ...current.video, codec, ...(codec !== current.video.codec ? { profile: undefined, level: undefined } : {}) },
        audio: {
          ...current.audio,
          codec: nextAudios.includes(current.audio.codec as never)
            ? current.audio.codec
            : (nextAudios.find((a) => a !== "none") ?? "none"),
          enabled: nextAudios.some((a) => a !== "none") && current.audio.enabled,
        },
      };
    });
  };

  return (
    <div>
      <Section title="Format">
        <Field label="Format">
          <Select
            ariaLabel="Container format"
            value={config.container}
            options={containerOptions}
            onChange={setContainer}
          />
        </Field>
        <Field label="Codec">
          <Select
            ariaLabel="Video codec"
            value={v.codec}
            options={codecs.map((codec) => ({
              value: codec,
              label: CODEC_LABELS[codec],
              reason: isSequence(config.container) ? "This container accepts one codec only." : undefined,
            }))}
            onChange={(codec) => patchVideo(controller, codec === v.codec
              ? { codec } : { codec, profile: undefined, level: undefined })}
            reason={codecs.length === 0 ? "No compatible encoder reported by this shell." : undefined}
          />
        </Field>
        <Field label="Profile">
          <TextInput
            ariaLabel="Codec profile"
            value={v.profile ?? ""}
            placeholder={v.profile ?? "Auto"}
            onChange={(profile) => patchVideo(controller, { profile })}
          />
        </Field>
        <Field label="Level">
          <TextInput
            ariaLabel="Codec level"
            value={v.level ?? ""}
            placeholder={v.level ?? "Auto"}
            onChange={(level) => patchVideo(controller, { level })}
          />
        </Field>
      </Section>

      <Section title="Output">
        <Field label="Resolution">
          <div className="flex items-center gap-1.5">
            <Select
              ariaLabel="Resolution preset"
              value={!customSize && resolutionValue ? `${resolutionValue.width}x${resolutionValue.height}` : "custom"}
              options={[
                ...RESOLUTION_PRESETS.map((p) => ({
                  value: `${p.width}x${p.height}`,
                  label: p.label,
                })),
                { value: "custom", label: "Custom" },
              ]}
              onChange={setResolution}
            />
            <button
              type="button"
              aria-label={lockAspect ? "Unlock aspect ratio" : "Lock aspect ratio"}
              aria-pressed={lockAspect}
              title={lockAspect ? "Aspect ratio locked" : "Lock aspect ratio while editing dimensions"}
              className={`flex h-8 w-8 shrink-0 items-center justify-center rounded-[4px] border border-[#303039] ${
                lockAspect ? "bg-[#2F2F3B] text-[#8B78D6]" : "bg-[#22222A] text-[#A1A6B0]"
              }`}
              onClick={() => setLockAspect(!lockAspect)}
            >
              {lockAspect ? <Lock className="h-3.5 w-3.5" /> : <Unlock className="h-3.5 w-3.5" />}
            </button>
          </div>
        </Field>
        {customSize || !resolutionValue ? (
          <Field label="Custom size" hint="even pixel values only">
            <div className="flex items-center gap-1.5">
              <NumberInput ariaLabel="Width" value={v.width} min={16} max={8192} step={2} onChange={setWidth} />
              <span className="text-[11px] text-[#77757F]">×</span>
              <NumberInput ariaLabel="Height" value={v.height} min={16} max={8192} step={2} onChange={setHeight} />
            </div>
          </Field>
        ) : null}
        <Field label="Frame Rate">
          <Select
            ariaLabel="Frame rate"
            value={String(v.frameRate)}
            options={[
              ...FRAME_RATES.map((rate) => ({ value: String(rate), label: `${rate.toFixed(rate % 1 ? 3 : 0)} fps` })),
              ...(source.fps && !FRAME_RATES.includes(source.fps as never)
                ? [{ value: String(source.fps), label: `Source · ${source.fps} fps` }]
                : []),
            ]}
            onChange={(rate) => patchVideo(controller, { frameRate: Number(rate) })}
          />
        </Field>
      </Section>

      <Section title="Bitrate">
        <Field label="Rate Control">
          <Segmented<RateControl>
            value={v.rateControl}
            options={[
              { value: "cbr", label: "CBR" },
              { value: "vbr", label: "VBR" },
              { value: "cq", label: "CQ" },
            ]}
            onChange={(rateControl) =>
              patchVideo(controller, {
                rateControl,
                ...(rateControl === "cq" ? { quality: qualityScale(caps, v.codec).default } : {}),
              })
            }
          />
        </Field>
        {v.rateControl !== "cq" ? (
          <Field label="Target Bitrate">
            <BitrateInput
              label="Target bitrate"
              value={v.targetBitrateKbps ?? 16000}
              onChange={(targetBitrateKbps) => patchVideo(controller, { targetBitrateKbps })}
            />
          </Field>
        ) : null}
        {v.rateControl === "vbr" ? (
          <>
            <Field label="Max Bitrate">
              <BitrateInput
                label="Max bitrate"
                value={v.maxBitrateKbps ?? 24000}
                onChange={(maxBitrateKbps) => patchVideo(controller, { maxBitrateKbps })}
              />
            </Field>
            {v.backend === "native-h264" ? (
              <UnsupportedRow label="Buffer Size" reason="Not supported by the native H.264 encoder." />
            ) : (
              <Field label="Buffer Size">
                <NumberInput
                  ariaLabel="Buffer size"
                  value={v.bufferSizeKb ?? 32000}
                  min={0}
                  max={1_000_000}
                  suffix="Kb"
                  onChange={(bufferSizeKb) => patchVideo(controller, { bufferSizeKb })}
                />
              </Field>
            )}
          </>
        ) : null}
        {v.rateControl === "cq" ? (
          <Field label="Quality" hint={`${scaleLabel} · ${scale.min}–${scale.max}`}>
            <div className="flex items-center gap-2.5">
              <input
                aria-label={`Quality (${scaleLabel})`}
                className="h-1 flex-1 cursor-pointer accent-[#8B78D6]"
                type="range"
                min={scale.min}
                max={scale.max}
                step={1}
                value={v.quality ?? scale.default}
                onChange={(event) => patchVideo(controller, { quality: Number(event.target.value) })}
              />
              <span className="w-9 text-right font-mono text-[11px] text-[#DAD9E1]">
                {v.quality ?? scale.default}
              </span>
            </div>
          </Field>
        ) : null}
        <p className="pl-[128px] text-[11px] leading-4 text-[#77757F]">{qualityDescription}</p>
      </Section>
    </div>
  );
}
