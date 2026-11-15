// Catalog module entry point. Composes the parts in the original entry order.

import type { Capability } from "../../types";
import { ME_AUDIO_MASKS } from "./audio-and-masks";
import { ME_EFFECTS_KEYFRAMES } from "./effects-keyframes";
import { ME_GRADING } from "./grading";

export const MEDIA_EFFECTS_CAPABILITIES: Capability[] = [
	...ME_EFFECTS_KEYFRAMES,
	...ME_AUDIO_MASKS,
	...ME_GRADING,
];
