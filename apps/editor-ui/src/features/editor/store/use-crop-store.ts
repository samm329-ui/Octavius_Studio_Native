/**
 * useCropStore - Pure React implementation
 * UI state goes to engine, element management stays local
 */

import { useState, useCallback, useEffect } from "react";
import { useCropState } from "../engine";
import {
  setCropTarget,
  setCropArea,
  setCropSrc,
  setCropState,
  clearCrop
} from "../engine/commands";
import { dispatchEditorCommand } from "../bridge/dispatch-facade";

type Area = [x: number, y: number, width: number, height: number];

interface CropStateLocal {
  area: Area;
  src: string;
  fileLoading: boolean;
  step: number;
  scale: number;
  size: { width: number; height: number };
  element: HTMLImageElement | HTMLVideoElement | undefined;
}

export function useCropStore() {
  const cropState = useCropState();

  const [area, setAreaState] = useState<Area>(cropState.cropArea);
  const [element, setElement] = useState<HTMLImageElement | HTMLVideoElement | undefined>(undefined);

  useEffect(() => {
    setAreaState(cropState.cropArea);
  }, [cropState.cropArea]);

  const setArea = useCallback((newArea: Area) => {
    setAreaState(newArea);
    void dispatchEditorCommand(setCropArea(newArea));
  }, []);

  const setStep = useCallback((newStep: number) => {
    void dispatchEditorCommand(setCropState({ step: newStep }));
  }, []);

  const loadImage = useCallback((src: string) => {
    void dispatchEditorCommand(setCropSrc(src));
    void dispatchEditorCommand(setCropState({ fileLoading: true }));

    const image = document.createElement("img");
    image.setAttribute("crossOrigin", "anonymous");
    image.setAttribute("src", src);
    image.addEventListener("load", () => {
      const imageWidth = image.naturalWidth;
      const imageHeight = image.naturalHeight;
      const maxWidth = 700;
      const maxHeight = 520;

      const widthScale = maxWidth / imageWidth;
      const heightScale = maxHeight / imageHeight;
      const scaleFactor = Math.min(widthScale, heightScale);

      const newArea: Area = [0, 0, imageWidth * scaleFactor, imageHeight * scaleFactor];

      setAreaState(newArea);
      setElement(image);

      void dispatchEditorCommand(setCropArea(newArea));
      // Mirror the video path: `step: 1` must reach the ENGINE too, or the
      // engine keeps cropStep=0 while the UI is on the crop step â€” the modal
      // and persisted project state disagree for the image path.
      void dispatchEditorCommand(setCropState({
        scale: scaleFactor,
        size: { width: imageWidth, height: imageHeight },
        fileLoading: false,
        step: 1,
      }));
    });
    image.src = src;
  }, []);

  const loadVideo = useCallback((src: string) => {
    setAreaState([0, 0, 0, 0]);
    void dispatchEditorCommand(setCropSrc(src));
    void dispatchEditorCommand(setCropArea([0, 0, 0, 0]));
    void dispatchEditorCommand(setCropState({ fileLoading: true }));

    const video = document.createElement("video");

    video.setAttribute("playsinline", "");
    video.preload = "metadata";
    video.autoplay = false;
    video.crossOrigin = "anonymous";

    video.addEventListener("loadedmetadata", () => {
      video.currentTime = 0.01;
      const videoWidth = video.videoWidth;
      const videoHeight = video.videoHeight;

      const maxWidth = 520;
      const maxHeight = 400;

      const widthScale = maxWidth / videoWidth;
      const heightScale = maxHeight / videoHeight;
      const scaleFactor = Math.min(widthScale, heightScale);

      const newArea: Area = [0, 0, videoWidth * scaleFactor, videoHeight * scaleFactor];

      setElement(video);
      setAreaState(newArea);

      void dispatchEditorCommand(setCropState({
        scale: scaleFactor,
        size: { width: videoWidth, height: videoHeight },
      }));
      void dispatchEditorCommand(setCropArea(newArea));
    });

    video.addEventListener("canplay", () => {
      void dispatchEditorCommand(setCropState({ fileLoading: false, step: 1 }));
    });

    video.addEventListener("ended", () => {
      video.currentTime = 0;
    });

    video.addEventListener("timeupdate", () => {
      const start = 0;
      const end = video.duration;

      if (video.currentTime > end) {
        video.currentTime = start;
      } else if (video.currentTime < start - 1) {
        video.currentTime = start;
      }
    });

    video.src = src;
  }, []);

  const reset = useCallback(() => {
    if (element instanceof HTMLVideoElement) {
      element.currentTime = 0;
      element.pause();
    }
    const newArea: Area = [0, 0, cropState.cropSize.width * cropState.cropScale, cropState.cropSize.height * cropState.cropScale];
    setAreaState(newArea);
    void dispatchEditorCommand(setCropArea(newArea));
  }, [element, cropState.cropSize, cropState.cropScale]);

  const clear = useCallback(() => {
    setAreaState([0, 0, 0, 0]);
    setElement(undefined);
    void dispatchEditorCommand(clearCrop());
  }, []);

  return {
    area,
    setArea,
    loadVideo,
    loadImage,
    element,
    src: cropState.cropSrc,
    fileLoading: cropState.cropFileLoading,
    step: cropState.cropStep,
    setStep,
    reset,
    scale: cropState.cropScale,
    clear,
    size: cropState.cropSize,
  };
}

export default useCropStore;
