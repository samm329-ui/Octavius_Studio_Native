// Exercise the actual scope computation on a frame with a colored bottom band.
import assert from 'node:assert/strict';
import { computeScopes } from '../../apps/editor-ui/src/features/editor/panels/video-scopes/compute-scopes.ts';

const width=320, height=144, data=new Uint8ClampedArray(width*height*4);
for (let y=0;y<height;y++) for (let x=0;x<width;x++) {
  const i=(y*width+x)*4;
  data.set(y>=128 ? [255,0,0,255] : [0,0,0,255],i);
}
const scope=computeScopes({width,height,data});
const redPixels=scope.histogram[0][255];
let redVectorSamples=0;
for (let i=0;i<scope.vectorscopeLength;i++) if (scope.vectorscopeV[i]>0.5) redVectorSamples++;
console.log({width,height,sourceRedPixels:width*16,histogramRedPixels:redPixels,
  vectorSamples:scope.vectorscopeLength,redVectorSamples,expectedRedFraction:16/144});
// Pins the demonstrated defect. Replace with a representative-sampling assertion after correction.
assert.equal(redPixels,width*16);
assert.equal(redVectorSamples,0);
