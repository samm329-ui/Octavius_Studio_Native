import { prewarmNativeAudioSession } from "../player/native-audio-driver";
import { getProjectSwitchGeneration } from "./project-switch";

/** Run only after a native project has been restored or explicitly opened. */
export async function initializeProjectMedia() {
  const generation = getProjectSwitchGeneration();
  let assetsDir: string | null = null;
  try {
    const { nativeMediaClient } = await import("./native-media-client");
    assetsDir = await nativeMediaClient.assetsInit();
  } catch (error) { console.error("[editor] native asset storage init failed", error); }
  if (generation !== getProjectSwitchGeneration()) return;
  try {
    const { migrateLegacyMediaToNativeStorage } = await import("./native-migration");
    await migrateLegacyMediaToNativeStorage();
  } catch (error) { console.error("[editor] native media migration failed", error); }
  if (generation !== getProjectSwitchGeneration()) return;
  try {
    if (assetsDir) {
      const { reconcileProjectMedia } = await import("./media-reconciliation");
      await reconcileProjectMedia(assetsDir);
    }
  } catch (error) {
    console.error("[editor] project media initialization failed", error);
  } finally {
    if (generation === getProjectSwitchGeneration()) prewarmNativeAudioSession();
  }
}
