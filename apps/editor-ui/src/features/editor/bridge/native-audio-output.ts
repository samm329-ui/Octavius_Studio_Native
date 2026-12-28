import { invokeNative } from "./native-invoke";

export interface AudioOutputDeviceView {
	name: string;
	isDefault: boolean;
	selected: boolean;
}

export async function listAudioOutputDevices(): Promise<AudioOutputDeviceView[]> {
	const pending = invokeNative<AudioOutputDeviceView[]>("octavius_audio_output_devices");
	if (!pending) return [];
	try {
		return await pending;
	} catch (error) {
		console.warn("Audio output enumeration unavailable", error);
		return [];
	}
}

export async function selectAudioOutputDevice(
	name: string | null,
): Promise<AudioOutputDeviceView[]> {
	const pending = invokeNative<AudioOutputDeviceView[]>("octavius_audio_output_set", { name });
	if (!pending) throw new Error("Audio output selection requires the native shell");
	return pending;
}
